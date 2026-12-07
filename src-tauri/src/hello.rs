//! Windows Hello 快速解锁。
//!
//! 分两件事，别混在一起看：
//! 1. **身份确认**：`UserConsentVerifier`。桌面进程不能直接调 `RequestVerificationAsync`
//!    ——Win32 窗口下它会直接失败，必须走 interop 接口
//!    `IUserConsentVerifierInterop::RequestVerificationForWindowAsync(hwnd, message)`，
//!    由系统弹一个绑定本窗口的 Hello 对话框（指纹 / 人脸 / PIN）。
//! 2. **密钥保管**：把文件密钥用 DPAPI 加密存 `hello.secret`，绑定当前 Windows 用户。
//!    解锁时先 Hello 验证，再解 DPAPI，再校验材料确实属于当前这份库。
//!
//! 为什么不重新跑 Argon2：Hello 已经做过身份确认，密钥直接由 DPAPI 交回，
//! 省掉几秒派生；密钥不对时 AEAD 解密自然失败，不会打开一份「看起来正常」的空库。
//!
//! **安全边界（要写进 UI 与文档）**：DPAPI 绑定的是 Windows 账户，不是这次登录会话。
//! 所以 Hello 挡的是「别人坐到这台电脑前」，挡不住「本账户里的恶意软件」——
//! 后者本来就能调 `CryptUnprotectData`。设备丢失 + Windows 账户弱口令时风险显著上升。

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tauri::State;
use vault_core::{Vault, VaultMeta};

use crate::dpapi::{dpapi_protect, dpapi_unprotect};
use crate::AppState;

/// 材料格式版本。改结构就升版本，读到不认识的版本一律当「没开启」处理，
/// 宁可让用户用主密码解锁，也不要拿不确定的字段去解库。
const MATERIAL_VERSION: u32 = 1;

fn material_path(data_dir: &Path) -> PathBuf {
    data_dir.join("hello.secret")
}

/// 落到 `hello.secret` 里（DPAPI 加密前）的明文结构。
#[derive(Serialize, Deserialize)]
struct Material {
    v: u32,
    /// 建立材料时文件头的 salt，用来判断「这份材料还属于当前这份库」
    salt: String,
    /// 文件密钥，hex（32 字节 → 64 字符）。不用 base64 是为了主进程少一个依赖。
    key: String,
    /// 建立材料时的库文件绝对路径
    vault: String,
    created_at: u64,
}

#[derive(Serialize)]
pub struct HelloStatus {
    /// 这台机器 / 这个账户能不能用 Hello（有 PIN 或已录入生物识别）
    pub available: bool,
    /// 是否已经为本库开启过 Hello 解锁
    pub configured: bool,
    /// 给人看的说明，直接显示在设置项下面
    pub detail: String,
}

/// 前端要按 code 分支处理，所以错误不能只是一段给人看的文字。
#[derive(Serialize)]
pub struct HelloError {
    pub code: &'static str,
    pub message: String,
}

impl HelloError {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self { code, message: message.into() }
    }
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

fn hex_decode(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 {
        return None;
    }
    let raw = s.as_bytes();
    let mut out = Vec::with_capacity(s.len() / 2);
    for chunk in raw.chunks(2) {
        let hi = (chunk[0] as char).to_digit(16)?;
        let lo = (chunk[1] as char).to_digit(16)?;
        out.push((hi * 16 + lo) as u8);
    }
    Some(out)
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// 判断两个路径是否指向同一个文件。Windows 路径大小写不敏感，
/// 用户也可能从快捷方式 / 不同盘符映射进来，所以只比规范化后的字符串不够稳，
/// 这里退一步：先比 canonicalize，失败再比小写字符串。
fn same_path(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(x), Ok(y)) => x == y,
        _ => a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase(),
    }
}

fn read_material(data_dir: &Path) -> Option<Material> {
    let path = material_path(data_dir);
    let cipher = std::fs::read(path).ok()?;
    let plain = dpapi_unprotect(&cipher).ok()?;
    let m: Material = serde_json::from_slice(&plain).ok()?;
    if m.v != MATERIAL_VERSION {
        return None;
    }
    Some(m)
}

fn write_material(data_dir: &Path, m: &Material) -> Result<(), String> {
    let path = material_path(data_dir);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let plain = serde_json::to_vec(m).map_err(|e| e.to_string())?;
    let cipher = dpapi_protect(&plain)?;
    std::fs::write(&path, &cipher).map_err(|e| e.to_string())?;
    // 与 sync.secret 同样的处理：DPAPI 已绑定用户，这里再去掉继承权限，
    // 挡住同机其他账户误读密文。用 spawn 不在前台等，避免界面卡顿。
    #[cfg(windows)]
    {
        let user = std::env::var("USERNAME").unwrap_or_else(|_| "*S-1-1-0".into());
        let _ = std::process::Command::new("icacls")
            .arg(&path)
            .args(["/inheritance:r", "/grant:r"])
            .arg(format!("{user}:F"))
            .spawn();
    }
    Ok(())
}

// ---------------------------------------------------------------- WinRT 部分

#[cfg(windows)]
mod win {
    use core::ffi::c_void;
    use windows::core::{factory, Interface, GUID, HSTRING, IUnknown, Type};
    use windows::Security::Credentials::UI::{
        UserConsentVerificationResult, UserConsentVerifier, UserConsentVerifierAvailability,
    };
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};
    use windows_future::IAsyncOperation;

    /// `IUserConsentVerifierInterop` 是 interop 接口，windows crate 不生成它，
    /// `interface!` 宏也不支持返回 `IAsyncOperation` 的方法（它只处理同步返回），
    /// 所以这里直接按 COM vtable 手工调。
    ///
    /// 关键点：它是 **WinRT 接口**，vtable 前 6 个槽是 IUnknown(3) + IInspectable(3)，
    /// 自己的方法是第 7 个槽。少写 IInspectable 那三槽会直接跳到错的函数指针上——
    /// 表现出来就是「点一下进程没了」，没有任何 panic 输出。
    /// GUID 来自 Windows SDK 的 UserConsentVerifierInterop.idl。
    const IID_INTEROP: GUID = GUID::from_u128(0x39E050C3_4E74_441A_8DC0_B81104DF949C);

    #[repr(C)]
    struct InteropVtbl {
        query_interface:
            unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32,
        add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        // IInspectable：仅为对齐偏移，不会调用
        get_iids: unsafe extern "system" fn(*mut c_void, *mut u32, *mut *mut GUID) -> i32,
        get_runtime_class_name: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32,
        get_trust_level: unsafe extern "system" fn(*mut c_void, *mut i32) -> i32,
        // HSTRING 在 ABI 上就是一个指针，用裸指针避免为传值所有权纠结。
        // 这个 interop 方法的签名是「HWND, HSTRING, REFIID, void**」——async 接口按 riid 输出，
        // 少了 riid 那个参数会错位，调用直接返回 E_NOINTERFACE（0x80004002）。
        request_verification_for_window_async: unsafe extern "system" fn(
            *mut c_void,
            HWND,
            *mut c_void,
            *const GUID,
            *mut *mut c_void,
        ) -> i32,
    }

    /// WinRT 要求调用前初始化线程。spawn_blocking 出来的线程是干净的，
    /// 不初始化会拿到 CO_E_NOTINITIALIZED（0x800401F0），表现成「Hello 不可用」。
    fn with_winrt<T>(f: impl FnOnce() -> T) -> T {
        let hr = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
        let out = f();
        if hr.is_ok() {
            unsafe { RoUninitialize() };
        }
        out
    }

    /// 能不能用：有 PIN / 指纹 / 人脸。
    /// 0.62 只暴露了异步版，所以这里也要 join 一次（通常几毫秒）。
    pub fn availability() -> (bool, String) {
        with_winrt(|| {
            let result = UserConsentVerifier::CheckAvailabilityAsync().and_then(|op| op.join());
            match result {
                Ok(UserConsentVerifierAvailability::Available) => {
                    (true, "已配置 Windows Hello（PIN 或生物识别）".into())
                }
                Ok(UserConsentVerifierAvailability::NotConfiguredForUser) => (
                    false,
                    "这台电脑还没配置 Windows Hello，请先在「设置 → 账户 → 登录选项」里设置 PIN"
                        .into(),
                ),
                Ok(UserConsentVerifierAvailability::DeviceNotPresent) => {
                    (false, "未检测到可用的 Hello 设备".into())
                }
                Ok(UserConsentVerifierAvailability::DisabledByPolicy) => {
                    (false, "系统策略已禁用 Windows Hello".into())
                }
                Ok(UserConsentVerifierAvailability::DeviceBusy) => {
                    (false, "Hello 设备正忙，稍后再试".into())
                }
                Ok(_) => (false, "Windows Hello 当前不可用".into()),
                Err(e) => (false, format!("无法查询 Windows Hello 状态：{e}")),
            }
        })
    }

    /// 弹 Hello 对话框并等结果。hwnd 必须是应用自己的窗口，否则系统会拒绝。
    pub fn verify(hwnd: isize, message: &'static str) -> Result<(), &'static str> {
        with_winrt(|| {
            let factory_unk: IUnknown =
                factory::<UserConsentVerifier, IUnknown>().map_err(|_| "unavailable")?;

            // 1) QueryInterface 到 interop 接口（引用计数 +1，后面手动 release）
            let mut interop_raw: *mut c_void = core::ptr::null_mut();
            let hr = unsafe {
                let vt = &**(factory_unk.as_raw() as *mut *const InteropVtbl);
                (vt.query_interface)(factory_unk.as_raw(), &IID_INTEROP, &mut interop_raw)
            };
            if hr < 0 || interop_raw.is_null() {
                return Err("unavailable");
            }

            // 2) 调方法；HSTRING 借用传入，不转移所有权
            let msg = HSTRING::from(message);
            let mut op_raw: *mut c_void = core::ptr::null_mut();
            let iid = IAsyncOperation::<UserConsentVerificationResult>::IID;
            let hr = unsafe {
                let vt = &**(interop_raw as *mut *const InteropVtbl);
                let r = (vt.request_verification_for_window_async)(
                    interop_raw,
                    HWND(hwnd as *mut c_void),
                    core::mem::transmute_copy::<HSTRING, *mut c_void>(&msg),
                    &iid,
                    &mut op_raw,
                );
                (vt.release)(interop_raw);
                r
            };
            if hr < 0 || op_raw.is_null() {
                return Err("unavailable");
            }

            // 3) 等用户按指纹 / 输 PIN。join 是阻塞等待，必须在后台线程上跑。
            let op: IAsyncOperation<UserConsentVerificationResult> =
                unsafe { Type::from_abi(op_raw) }.map_err(|_| "unavailable")?;
            let result = op.join().map_err(|_| "unavailable")?;
            match result {
                UserConsentVerificationResult::Verified => Ok(()),
                UserConsentVerificationResult::Canceled => Err("cancelled"),
                UserConsentVerificationResult::RetriesExhausted => Err("denied"),
                UserConsentVerificationResult::DeviceBusy => Err("busy"),
                UserConsentVerificationResult::DeviceNotPresent => Err("unavailable"),
                UserConsentVerificationResult::NotConfiguredForUser => Err("unavailable"),
                UserConsentVerificationResult::DisabledByPolicy => Err("unavailable"),
                _ => Err("denied"),
            }
        })
    }
}

#[cfg(not(windows))]
mod win {
    pub fn availability() -> (bool, String) {
        (false, "当前平台不支持 Windows Hello".into())
    }

    pub fn verify(_hwnd: isize, _message: &str) -> Result<(), &'static str> {
        Err("unavailable")
    }
}

fn verify_error(e: &'static str) -> HelloError {
    match e {
        "cancelled" => HelloError::new("cancelled", "已取消 Windows Hello 验证"),
        "denied" => HelloError::new("denied", "Windows Hello 验证未通过"),
        "busy" => HelloError::new("busy", "Hello 设备正忙，请稍后再试"),
        _ => HelloError::new("unavailable", "Windows Hello 当前不可用"),
    }
}

// ---------------------------------------------------------------- 命令层

/// 取窗口句柄。Win32 窗口下 Hello 对话框必须绑到这个 HWND 上。
fn hwnd_of(window: &tauri::WebviewWindow) -> Result<isize, HelloError> {
    #[cfg(windows)]
    {
        window
            .hwnd()
            .map(|h| h.0 as isize)
            .map_err(|e| HelloError::new("unavailable", format!("拿不到窗口句柄：{e}")))
    }
    #[cfg(not(windows))]
    {
        let _ = window;
        Err(HelloError::new("unavailable", "当前平台不支持 Windows Hello"))
    }
}

/// 在后台线程等 Hello 结果：`join()` 会一直阻塞到用户按完指纹，
/// 放在主线程上会把整个界面冻住（系统对话框背后白屏），所以必须 spawn_blocking。
async fn ask_hello(hwnd: isize, message: &'static str) -> Result<(), HelloError> {
    let joined = tauri::async_runtime::spawn_blocking(move || win::verify(hwnd, message)).await;
    match joined {
        Ok(Ok(())) => Ok(()),
        Ok(Err(code)) => Err(verify_error(code)),
        Err(e) => Err(HelloError::new("failed", format!("等待 Hello 结果失败：{e}"))),
    }
}

/// 是否真的「已为这份库开启」：库存在 + 材料属于这份库 + salt 与当前文件头一致。
///
/// 抽成纯函数是为了能被单测直接盯住——这三条任意一条不满足都必须报「未开启」，
/// 尤其第一条：Hello 只辅助登录，库不存在时不能有任何可点的路径。
fn is_configured(data_dir: &Path, vault_path: &Path) -> bool {
    if !Vault::exists(vault_path) {
        return false;
    }
    match (read_material(data_dir), Vault::open(vault_path)) {
        (Some(m), Ok(v)) => same_path(Path::new(&m.vault), vault_path) && m.salt == v.salt_b64(),
        _ => false,
    }
}

#[tauri::command]
pub fn hello_status(state: State<'_, AppState>) -> HelloStatus {
    let (available, detail) = win::availability();
    // 三个条件同时成立才算「已开启」：
    // 1) 库文件存在——Hello 只是主密码的辅助登录方式，没有库就没有可登录的对象，
    //    这时候露出按钮只会诱导用户以为能「用 Hello 建库」；
    // 2) 材料属于这份库；
    // 3) 材料的 salt 与当前文件头一致——改主密码或回滚到旧版本都会让它失效，
    //    与其等用户点了再报 stale，不如直接把按钮收掉。
    let configured = is_configured(&state.data_dir, &state.vault_path);
    HelloStatus { available, configured, detail }
}

/// 开启：先校验主密码（证明「你就是库主人」），再验证 Hello，最后把文件密钥封存。
#[tauri::command]
pub async fn hello_enable(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    password: String,
) -> Result<(), HelloError> {
    let hwnd = hwnd_of(&window)?;

    // Hello 只能「辅助登录」，不能「创建」：没有库文件时直接拒绝，
    // 不给任何「先用 Hello 建一个空库」的路径。
    if !Vault::exists(&state.vault_path) {
        return Err(HelloError::new("no_vault", "还没有保险库，请先用主密码创建"));
    }

    let (available, detail) = win::availability();
    if !available {
        return Err(HelloError::new("unavailable", detail));
    }

    // 主密码校验 + 取密钥，在同一把锁里完成，避免中间被别的命令换掉库
    let (key_hex, salt) = {
        let mut guard = state.vault.lock().map_err(|e| HelloError::new("failed", e.to_string()))?;
        if guard.is_none() && Vault::exists(&state.vault_path) {
            *guard = Some(
                Vault::open(&state.vault_path)
                    .map_err(|e| HelloError::new("failed", e.to_string()))?,
            );
        }
        let vault = guard.as_mut().ok_or_else(|| HelloError::new("no_vault", "保险库尚未初始化"))?;
        if !vault.is_unlocked() {
            vault
                .unlock(&password)
                .map_err(|_| HelloError::new("wrong_password", "主密码不正确"))?;
        }
        let key = vault
            .key_copy()
            .map_err(|e| HelloError::new("failed", e.to_string()))?;
        (hex_encode(&key), vault.salt_b64())
    };

    ask_hello(hwnd, "开启 Windows Hello 解锁").await?;

    let material = Material {
        v: MATERIAL_VERSION,
        salt,
        key: key_hex,
        vault: state.vault_path.display().to_string(),
        created_at: now_ms(),
    };
    write_material(&state.data_dir, &material)
        .map_err(|e| HelloError::new("failed", format!("保存 Hello 材料失败：{e}")))?;
    Ok(())
}

#[tauri::command]
pub fn hello_disable(state: State<'_, AppState>) -> Result<(), String> {
    let path = material_path(&state.data_dir);
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("删除 Hello 材料失败：{e}")),
    }
}

/// 解锁：Hello 验证 → 解 DPAPI → 校验材料对得上这份库 → 用文件密钥打开。
///
/// **只解锁已存在的库，绝不创建。** 没有库文件时直接回 `no_vault`，
/// 不弹 Hello 对话框——否则用户会以为「按一下手指就能建个新库」，
/// 而新库的密钥必须由主密码通过 Argon2 派生，这件事没有捷径。
#[tauri::command]
pub async fn hello_unlock(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> Result<VaultMeta, HelloError> {
    let hwnd = hwnd_of(&window)?;

    if !Vault::exists(&state.vault_path) {
        return Err(HelloError::new(
            "no_vault",
            "还没有保险库：请先用主密码创建，Windows Hello 只用于辅助登录",
        ));
    }

    if !material_path(&state.data_dir).is_file() {
        return Err(HelloError::new("not_enabled", "尚未开启 Windows Hello 解锁"));
    }

    // 先验人，再解密材料：不要在没确认身份前就把密钥解出来放进内存
    ask_hello(hwnd, "解锁 Vaultine").await?;

    let material = read_material(&state.data_dir).ok_or_else(|| {
        HelloError::new("stale", "Hello 材料已损坏或属于其他 Windows 账户，请用主密码解锁后重新开启")
    })?;

    if !same_path(Path::new(&material.vault), &state.vault_path) {
        return Err(HelloError::new("stale", "Hello 材料属于另一份保险库，请用主密码解锁后重新开启"));
    }

    let key_bytes = hex_decode(&material.key)
        .filter(|b| b.len() == 32)
        .ok_or_else(|| HelloError::new("stale", "Hello 材料格式异常，请重新开启"))?;
    let mut key = [0u8; 32];
    key.copy_from_slice(&key_bytes);

    let mut guard = state.vault.lock().map_err(|e| HelloError::new("failed", e.to_string()))?;

    // 改过主密码会换 salt 与密钥：旧材料必须失效，而不是「解不开就报密码错」
    let current_salt = match guard.as_ref() {
        Some(v) => Some(v.salt_b64()),
        None => Vault::open(&state.vault_path).ok().map(|v| v.salt_b64()),
    }
    .ok_or_else(|| HelloError::new("no_vault", "保险库尚未初始化"))?;

    if current_salt != material.salt {
        return Err(HelloError::new(
            "stale",
            "主密码已修改，Windows Hello 需要重新开启才能真正解锁",
        ));
    }

    let vault = Vault::open_with_key(&state.vault_path, &key).map_err(|_| {
        HelloError::new("stale", "Hello 保存的密钥已失效，请用主密码解锁后重新开启")
    })?;
    let meta = vault.meta();
    *guard = Some(vault);

    // 解锁成功就把主密码节流清零：Hello 成功说明是本人
    if let Ok(mut throttle) = state.throttle.lock() {
        throttle.reset();
    }
    Ok(meta)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    fn tmp_dir() -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("vaultine-hello-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn material_roundtrip_through_dpapi() {
        let dir = tmp_dir();
        let m = Material {
            v: MATERIAL_VERSION,
            salt: "c2FsdA==".into(),
            key: hex_encode(&[7u8; 32]),
            vault: "C:\\Users\\x\\AppData\\Roaming\\io.vaultine.desktop\\vaults\\personal.vault".into(),
            created_at: 1_700_000_000_000,
        };
        write_material(&dir, &m).unwrap();

        // 落盘的是密文：直接在文件里搜不到 salt
        let raw = std::fs::read(material_path(&dir)).unwrap();
        assert!(!raw.windows(8).any(|w| w == b"c2FsdA=="));

        let back = read_material(&dir).unwrap();
        assert_eq!(back.v, MATERIAL_VERSION);
        assert_eq!(back.salt, m.salt);
        assert_eq!(back.key, m.key);
        assert_eq!(back.vault, m.vault);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn corrupted_material_is_none_not_panic() {
        let dir = tmp_dir();
        std::fs::write(material_path(&dir), b"not-a-dpapi-blob").unwrap();
        assert!(read_material(&dir).is_none());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn hex_roundtrip_preserves_bytes() {
        let key = [0u8, 1, 2, 3, 254, 255, 42, 128];
        assert_eq!(hex_decode(&hex_encode(&key)).unwrap(), key.to_vec());
        assert!(hex_decode("abc").is_none(), "奇数长度必须拒绝");
        assert!(hex_decode("zz").is_none(), "非十六进制必须拒绝");
    }

    #[test]
    fn same_path_is_case_insensitive_on_windows() {
        let a = PathBuf::from("C:\\Users\\X\\vaults\\personal.vault");
        let b = PathBuf::from("c:\\users\\x\\vaults\\PERSONAL.VAULT");
        assert!(same_path(&a, &b));
        assert!(!same_path(&a, &PathBuf::from("C:\\Users\\Y\\vaults\\personal.vault")));
    }

    /// 核心约束：Hello 只辅助登录，不能成为「建库」的入口。
    /// 库文件不存在时，哪怕材料还在，也必须报「未开启」。
    #[test]
    fn configured_is_false_without_vault_even_if_material_survives() {
        let dir = tmp_dir();
        let vault_path = dir.join("gone.vault");
        Vault::create(&vault_path, "TestMaster#2026").unwrap();
        let salt = Vault::open(&vault_path).unwrap().salt_b64();

        write_material(
            &dir,
            &Material {
                v: MATERIAL_VERSION,
                salt,
                key: hex_encode(&[9u8; 32]),
                vault: vault_path.display().to_string(),
                created_at: 0,
            },
        )
        .unwrap();
        assert!(is_configured(&dir, &vault_path));

        std::fs::remove_file(&vault_path).unwrap();
        assert!(
            !is_configured(&dir, &vault_path),
            "库删了还报已开启，等于给了「用 Hello 建库」的错觉"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn configured_requires_matching_salt_and_path() {
        let dir = tmp_dir();
        let vault_path = dir.join("t.vault");
        Vault::create(&vault_path, "TestMaster#2026").unwrap();
        let salt = Vault::open(&vault_path).unwrap().salt_b64();

        // salt 对不上（改过主密码 / 回滚到旧版本）
        write_material(
            &dir,
            &Material {
                v: MATERIAL_VERSION,
                salt: "AAAAAAAAAAAAAAAAAAAAAA==".into(),
                key: hex_encode(&[9u8; 32]),
                vault: vault_path.display().to_string(),
                created_at: 0,
            },
        )
        .unwrap();
        assert!(!is_configured(&dir, &vault_path));

        // 路径对不上（材料属于另一份库）
        write_material(
            &dir,
            &Material {
                v: MATERIAL_VERSION,
                salt: salt.clone(),
                key: hex_encode(&[9u8; 32]),
                vault: dir.join("other.vault").display().to_string(),
                created_at: 0,
            },
        )
        .unwrap();
        assert!(!is_configured(&dir, &vault_path));

        // 都对得上
        write_material(
            &dir,
            &Material {
                v: MATERIAL_VERSION,
                salt,
                key: hex_encode(&[9u8; 32]),
                vault: vault_path.display().to_string(),
                created_at: 0,
            },
        )
        .unwrap();
        assert!(is_configured(&dir, &vault_path));
        std::fs::remove_dir_all(&dir).ok();
    }
}
