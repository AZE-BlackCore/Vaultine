//! Vaultine Tauri 后端：IPC 命令层。
//!
//! 边界约定：前端只发操作意图，主密钥、明文主密码、Argon2 派生都在 Rust 侧完成；
//! 列表接口只返回不含密码的 `EntryPreview`，密码明文仅在用户主动打开单条时返回。

use serde::Serialize;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{Emitter, Manager, State};
use vault_core::{BackupInfo, Entry, EntryPreview, HealthReport, Vault, VaultMeta};

mod single_instance;
mod boot_trace;
mod bridge;
mod clipboard;
mod dpapi;
mod hello;
// 公开出去是为了让 examples/ 下的探针能直接调 register/status 做真机验证
pub mod native_host;
mod git_sync;
mod sync;
mod tray;
// 全局热键 + 锁屏 / 休眠即锁；只有 Windows 有这套 API
#[cfg(windows)]
mod system_events;

/// 主密码错误节流：连续失败 3 次后开始指数退避，挡住脚本化的在线猜测。
pub struct Throttle {
    failures: u32,
    blocked_until: Option<Instant>,
}

impl Throttle {
    fn new() -> Self {
        Self { failures: 0, blocked_until: None }
    }

    /// 需要等待多久才能再试。
    fn remaining(&self) -> Duration {
        match self.blocked_until {
            Some(t) => t.saturating_duration_since(Instant::now()),
            None => Duration::ZERO,
        }
    }

    fn record_failure(&mut self) {
        self.failures = self.failures.saturating_add(1);
        if self.failures >= 3 {
            // 3 次失败 1s，4 次 2s，5 次 4s …… 上限 30s
            let exp = self.failures - 3;
            let secs = 1u64 << exp.min(5);
            self.blocked_until = Some(Instant::now() + Duration::from_secs(secs.min(30)));
        }
    }

    pub(crate) fn reset(&mut self) {
        self.failures = 0;
        self.blocked_until = None;
    }
}

pub struct AppState {
    pub vault: Mutex<Option<Vault>>,
    pub vault_path: PathBuf,
    /// 应用数据目录：同步配置（sync/sync.json）与 DPAPI 加密的凭据都在这里
    pub data_dir: PathBuf,
    pub throttle: Mutex<Throttle>,
    /// 最后一次「用户有动作」的时刻。
    ///
    /// 空闲锁定由 Rust 侧的看门狗判定，而不是前端 `setTimeout`：窗口收进托盘后
    /// WebView2 会节流后台定时器，前端计时可能被推迟到几十分钟之后，那等于没有锁。
    pub last_activity: Mutex<Instant>,
}

/// 空闲多久自动锁定。
pub const IDLE_LOCK: Duration = Duration::from_secs(10 * 60);

#[derive(Serialize)]
pub struct VaultStatus {
    pub exists: bool,
    pub path: String,
    pub meta: Option<VaultMeta>,
}

#[derive(Serialize)]
pub struct TotpCode {
    pub code: String,
    pub remaining: u64,
}

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

/// 若尚未加载则打开头部（锁定态），不触发 Argon2。
fn ensure_open(state: &AppState) -> Result<(), String> {
    let mut guard = state.vault.lock().map_err(err)?;
    if guard.is_none() {
        if Vault::exists(&state.vault_path) {
            *guard = Some(Vault::open(&state.vault_path).map_err(err)?);
        }
    }
    Ok(())
}

/// 前端启动打点。只在 `VAULTINE_BOOT_TRACE` 打开时真的写日志，见 boot_trace.rs。
#[tauri::command]
fn boot_mark(stage: String) {
    boot_trace::mark(&stage);
}

#[tauri::command]
fn app_status(state: State<'_, AppState>) -> Result<VaultStatus, String> {
    ensure_open(&state)?;
    let guard = state.vault.lock().map_err(err)?;
    Ok(VaultStatus {
        exists: Vault::exists(&state.vault_path),
        path: state.vault_path.display().to_string(),
        meta: guard.as_ref().map(|v| v.meta()),
    })
}

#[tauri::command]
fn create_vault(state: State<'_, AppState>, password: String) -> Result<VaultMeta, String> {
    if password.chars().count() < 8 {
        return Err("主密码至少 8 个字符".into());
    }
    let mut guard = state.vault.lock().map_err(err)?;
    // Vault::create 内部已落盘一次，这里不再额外 save（之前会白写一次，revision 直接跳到 2）
    let vault = Vault::create(&state.vault_path, &password).map_err(err)?;
    let meta = vault.meta();
    *guard = Some(vault);
    Ok(meta)
}

#[tauri::command]
fn unlock_vault(state: State<'_, AppState>, password: String) -> Result<VaultMeta, String> {
    ensure_open(&state)?;

    // 先在节流窗口内拦截：既不跑 Argon2，也不去碰保险库
    {
        let throttle = state.throttle.lock().map_err(err)?;
        let wait = throttle.remaining();
        if wait > Duration::ZERO {
            return Err(format!(
                "尝试过于频繁，请等待 {} 秒后再试",
                wait.as_secs().max(1)
            ));
        }
    }

    let result = {
        let mut guard = state.vault.lock().map_err(err)?;
        let vault = guard.as_mut().ok_or("保险库尚未初始化")?;
        vault.unlock(&password).map(|_| vault.meta())
    };

    let mut throttle = state.throttle.lock().map_err(err)?;
    match result {
        Ok(meta) => {
            throttle.reset();
            Ok(meta)
        }
        Err(e) => {
            let msg = e.to_string();
            throttle.record_failure();
            let wait = throttle.remaining();
            if wait > Duration::ZERO {
                Err(format!("{msg}（连续失败，请等待 {} 秒后再试）", wait.as_secs().max(1)))
            } else {
                Err(msg)
            }
        }
    }
}

#[tauri::command]
fn lock_vault(state: State<'_, AppState>) -> Result<(), String> {
    let mut guard = state.vault.lock().map_err(err)?;
    if let Some(v) = guard.as_mut() {
        v.lock();
    }
    Ok(())
}

#[tauri::command]
fn list_entries(state: State<'_, AppState>) -> Result<Vec<EntryPreview>, String> {
    let guard = state.vault.lock().map_err(err)?;
    let vault = guard.as_ref().ok_or("保险库未加载")?;
    vault.previews().map_err(err)
}

#[tauri::command]
fn get_entry(state: State<'_, AppState>, id: String) -> Result<Entry, String> {
    let guard = state.vault.lock().map_err(err)?;
    let vault = guard.as_ref().ok_or("保险库未加载")?;
    vault.get(&id).cloned().map_err(err)
}

#[tauri::command]
fn save_entry(state: State<'_, AppState>, entry: Entry) -> Result<String, String> {
    let mut guard = state.vault.lock().map_err(err)?;
    let vault = guard.as_mut().ok_or("保险库未解锁")?;
    vault.upsert(entry).map_err(err)
}

#[tauri::command]
fn delete_entry(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let mut guard = state.vault.lock().map_err(err)?;
    let vault = guard.as_mut().ok_or("保险库未解锁")?;
    vault.remove(&id).map_err(err)
}

#[tauri::command]
fn toggle_favorite(state: State<'_, AppState>, id: String) -> Result<bool, String> {
    let mut guard = state.vault.lock().map_err(err)?;
    let vault = guard.as_mut().ok_or("保险库未解锁")?;
    vault.toggle_favorite(&id).map_err(err)
}

#[tauri::command]
fn totp_code(state: State<'_, AppState>, id: String) -> Result<Option<TotpCode>, String> {
    let guard = state.vault.lock().map_err(err)?;
    let vault = guard.as_ref().ok_or("保险库未加载")?;
    Ok(vault
        .totp(&id)
        .map_err(err)?
        .map(|(code, remaining)| TotpCode { code, remaining }))
}

#[tauri::command]
fn vault_health(state: State<'_, AppState>) -> Result<HealthReport, String> {
    let guard = state.vault.lock().map_err(err)?;
    let vault = guard.as_ref().ok_or("保险库未加载")?;
    vault.health().map_err(err)
}

#[derive(Serialize)]
struct BreachHit {
    entry_id: String,
    title: String,
    count: u32,
}

#[derive(Serialize)]
struct BreachReport {
    /// 实际发出比对请求的条目数
    checked: u32,
    /// 没有密码、跳过的条目数
    skipped: u32,
    hits: Vec<BreachHit>,
}

/// 检查密码是否出现在公开泄露库里（HIBP Pwned Passwords）。
///
/// 只发 SHA-1 前 5 位，完整密码与完整摘要都不出本机；这是本产品里**唯一**
/// 会主动联网的检查，且必须由用户点按钮触发，不做后台定时任务。
#[tauri::command]
async fn breach_check(state: State<'_, AppState>) -> Result<BreachReport, String> {
    // 锁内只做拷贝：网络往返可能几秒，不能让整个保险库被一把锁摁住
    let rows: Vec<(String, String, String)> = {
        let guard = state.vault.lock().map_err(err)?;
        let vault = guard.as_ref().ok_or("保险库未加载")?;
        vault
            .entries()
            .map_err(err)?
            .iter()
            .map(|e| (e.id.clone(), e.title.clone(), e.password.clone()))
            .collect()
    };

    let skipped = rows.iter().filter(|(_, _, p)| p.is_empty()).count() as u32;
    let titles: std::collections::HashMap<String, String> =
        rows.iter().map(|(id, t, _)| (id.clone(), t.clone())).collect();
    let input: Vec<(String, String)> = rows
        .into_iter()
        .filter(|(_, _, p)| !p.is_empty())
        .map(|(id, _, p)| (id, p))
        .collect();
    let checked = input.len() as u32;

    let hits = tauri::async_runtime::spawn_blocking(move || vault_sync::check_breaches(&input))
        .await
        .map_err(|e| format!("检查线程失败：{e}"))??;

    Ok(BreachReport {
        checked,
        skipped,
        hits: hits
            .into_iter()
            .map(|(id, count)| BreachHit {
                title: titles.get(&id).cloned().unwrap_or_default(),
                entry_id: id,
                count,
            })
            .collect(),
    })
}

#[tauri::command(rename_all = "snake_case")]
fn change_password(state: State<'_, AppState>, old_password: String, new_password: String) -> Result<(), String> {
    if new_password.chars().count() < 8 {
        return Err("新主密码至少 8 个字符".into());
    }
    let mut guard = state.vault.lock().map_err(err)?;
    let vault = guard.as_mut().ok_or("保险库未解锁")?;
    vault.change_password(&old_password, &new_password).map_err(err)?;
    // 主库已经换盐，history/ 里那些还挂在旧盐上的备份就地重加密一遍，
    // 否则改完密码它们全部变成「打不开」。单份失败只跳过，不回滚已经成功的改密。
    let path = state.vault_path.clone();
    drop(guard);
    match vault_core::backup::rekey_all(&path, &old_password, &new_password) {
        Ok(n) => {
            if n > 0 {
                eprintln!("改密后重加密历史备份：{n} 份");
            }
            Ok(())
        }
        Err(e) => {
            // 改密本身已经成功、已落盘，这里只报「备份没跟上」，不谎报改密失败
            eprintln!("改密成功，但历史备份重加密出错：{e}");
            Ok(())
        }
    }
}

/// 历史版本列表（读明文头，不需要解锁）。
#[tauri::command(rename_all = "snake_case")]
fn list_backups(state: State<'_, AppState>) -> Result<Vec<BackupInfo>, String> {
    vault_core::backup::list(&state.vault_path).map_err(err)
}

/// 回滚到某个历史版本。恢复后强制重新解锁：内存里的密钥与回滚后的文件可能不匹配。
#[tauri::command(rename_all = "snake_case")]
fn restore_backup(state: State<'_, AppState>, name: String) -> Result<(), String> {
    let mut guard = state.vault.lock().map_err(err)?;
    // 先把当前密钥擦掉，恢复完成后让前端回到锁屏
    if let Some(v) = guard.as_mut() {
        v.lock();
    }
    vault_core::backup::restore(&state.vault_path, &name).map_err(err)?;
    *guard = None;
    Ok(())
}

/// 只读预览某个历史版本里的条目（标题 / 账号 / 标签，不含密码）。
///
/// 用当前会话的文件密钥去解：备份是同 salt 就一直能解开；换过主密码的旧备份属于旧盐，
/// 这里会明确报「用旧主密码加密」，而不是让用户去猜。
#[tauri::command(rename_all = "snake_case")]
fn backup_preview(state: State<'_, AppState>, name: String) -> Result<Vec<EntryPreview>, String> {
    let guard = state.vault.lock().map_err(err)?;
    let vault = guard.as_ref().ok_or("保险库未加载")?;
    let key = vault
        .key_copy()
        .map_err(|_| "保险库已锁定，解锁后才能预览历史版本".to_string())?;
    vault_core::backup::preview(&state.vault_path, &name, &key).map_err(|e| match e {
        vault_core::VaultError::WrongPassword => {
            "这一版是用旧主密码加密的，当前密钥解不开——需要恢复后用它当时的主密码解锁".to_string()
        }
        other => other.to_string(),
    })
}

/// 前端每次有用户动作时上报一次（自己节流）。看门狗据此判断是否空闲。
///
/// 不做「前端到期就锁」的单点依赖：渲染进程被节流时，只有 Rust 这边的时钟还在走。
#[tauri::command]
fn touch_activity(state: State<'_, AppState>) {
    if let Ok(mut t) = state.last_activity.lock() {
        *t = Instant::now();
    }
}

/// 密码生成。实现放在 `vault_core::generator`，浏览器扩展走桥时用的是同一份——
/// 两处各写一套会让「同一个生成器」在两边产出不同口径的密码。
#[tauri::command(rename_all = "snake_case")]
fn generate_password(length: usize, upper: bool, lower: bool, digits: bool, symbols: bool) -> Result<String, String> {
    let spec = vault_core::GenSpec { length, upper, lower, digits, symbols };
    vault_core::generate(&spec).map_err(err)
}

/// 导出为 CSV / JSON 文件。`include_secrets=false` 时密码与 TOTP 密钥不落盘。
///
/// 路径由前端文件对话框给出（用户在系统对话框里自己选），后端不猜路径。
#[tauri::command(rename_all = "snake_case")]
fn export_entries(
    state: State<'_, AppState>,
    format: String,
    include_secrets: bool,
    path: String,
) -> Result<usize, String> {
    let guard = state.vault.lock().map_err(err)?;
    let vault = guard.as_ref().ok_or("保险库未解锁")?;
    let entries = vault.entries().map_err(err)?;
    let text = match format.as_str() {
        "csv" => vault_core::portable::to_csv(entries, include_secrets),
        "json" => vault_core::portable::to_json(entries, include_secrets).map_err(err)?,
        other => return Err(format!("不支持的导出格式：{other}")),
    };
    // 导出文件含明文，写完立刻收紧权限：Windows 上等价于「仅当前用户可读写」
    std::fs::write(&path, text).map_err(err)?;
    restrict_file_acl(&path);
    Ok(entries.len())
}

/// 把导出文件权限收紧到只有当前用户。
///
/// Windows 用 icacls 去掉继承并只授当前用户；失败不影响导出结果（只打日志），
/// 因为导出本身已经是用户显式选择的行为。
fn restrict_file_acl(path: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let user = std::env::var("USERNAME").unwrap_or_default();
        if user.is_empty() {
            return;
        }
        let status = std::process::Command::new("icacls")
            .arg(path)
            .arg("/inheritance:r")
            .arg("/grant:r")
            .arg(format!("{user}:F"))
            .creation_flags(0x0800_0000) // CREATE_NO_WINDOW：别闪黑框
            .status();
        if let Err(e) = status {
            eprintln!("收紧导出文件权限失败（不影响导出）：{e}");
        }
    }
}

/// 导入结果：界面按 `source` 告诉用户「这份文件被当成什么处理了」。
#[derive(Serialize)]
struct ImportReport {
    added: usize,
    skipped: usize,
    /// "Bitwarden JSON" / "Bitwarden CSV" / "Vaultine JSON" / "CSV"
    source: String,
    /// 认出来但没落成条目的行数（空行、只有标题的占位）
    dropped: usize,
}

/// 从文件导入条目，格式靠内容判断（Bitwarden JSON/CSV、本程序导出、通用 CSV）。
///
/// 不信任文件本身：先判存在、限 16MB、强制 UTF-8；识别不出格式整体拒绝，不做「猜着导入」。
#[tauri::command(rename_all = "snake_case")]
fn import_file(state: State<'_, AppState>, path: String) -> Result<ImportReport, String> {
    if !std::path::Path::new(&path).exists() {
        return Err(format!("找不到文件：{path}"));
    }
    let meta = std::fs::metadata(&path).map_err(err)?;
    if meta.len() > 16 * 1024 * 1024 {
        return Err("文件超过 16 MB，先确认它确实是密码表导出".into());
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("读取失败（导出文件需要 UTF-8 编码）：{e}"))?;
    let parsed = vault_core::parse_import(&text).map_err(err)?;
    let mut guard = state.vault.lock().map_err(err)?;
    let vault = guard.as_mut().ok_or("保险库未解锁")?;
    let (added, skipped) = vault.import_entries(parsed.entries).map_err(err)?;
    Ok(ImportReport {
        added,
        skipped,
        source: parsed.source.label().to_string(),
        dropped: parsed.dropped,
    })
}

/// 「关闭窗口时最小化到托盘」开关。偏好存在前端 localStorage，启动时重新推给 Rust，
/// 所以这里只维护一个进程内标记，不需要额外配置文件。
#[tauri::command]
fn set_close_to_tray(enabled: bool) {
    tray::set_close_to_tray(enabled);
}

/// 设置全局热键。返回的是「真注册上了没有」——被别的软件占用是常见情况，
/// 不能报成功然后按下去没反应。
#[cfg(windows)]
#[tauri::command(rename_all = "snake_case")]
fn set_hotkey(spec: String) -> Result<system_events::HotkeyStatus, String> {
    system_events::set_hotkey(&spec)
}

#[cfg(windows)]
#[tauri::command]
fn hotkey_status() -> system_events::HotkeyStatus {
    system_events::status()
}

/// 口令短语生成（`correct horse battery staple` 式）。与随机密码共用 generator 模块，
/// 桌面端、扩展、演示模式三处口径一致。
#[tauri::command(rename_all = "snake_case")]
fn generate_passphrase(words: usize, separator: String) -> Result<String, String> {
    let sep = separator.chars().next().unwrap_or('-');
    vault_core::generate_passphrase(&vault_core::PhraseSpec { words, separator: sep }).map_err(err)
}

/// 浏览器插件请求保存新凭据时，用户在确认框里的答复。
///
/// 这是唯一的落库开关：bridge 线程在等到 `true` 之前不会写库，
/// 所以网页脚本拿不到「静默往库里塞一条」的能力。
#[tauri::command(rename_all = "snake_case")]
fn confirm_bridge_save(
    bridge: State<'_, bridge::BridgeState>,
    rid: String,
    accept: bool,
) -> bool {
    bridge.confirm(&rid, accept)
}

/// 空闲看门狗：睡到「空闲刚好满 [`IDLE_LOCK]」那一刻，解锁中就自己把密钥擦掉并发事件。
///
/// 放在 Rust 侧的理由见 `AppState::last_activity`：窗口收进托盘后渲染进程的定时器
/// 会被 WebView2 节流，只有这里的时钟还是准的。
///
/// 以前是「每 20 秒醒一次再看」，所以实际锁定会比 10 分钟晚十几秒，而且空闲时也在白耗唤醒。
/// 现在按截止时间睡：醒来若还是空闲不足（说明中途有人操作、deadline 被推后了）就重算再睡，
/// 一次操作只会让它重算，不会产生额外唤醒。
fn spawn_idle_watchdog(app: tauri::AppHandle) {
    std::thread::spawn(move || loop {
        let state = app.state::<AppState>();
        let idle = match state.last_activity.lock() {
            Ok(t) => t.elapsed(),
            // 锁中毒（别的线程 panic 过）时继续跑：宁可晚锁，也不能让线程直接退出
            Err(_) => {
                std::thread::sleep(Duration::from_secs(1));
                continue;
            }
        };
        if idle < IDLE_LOCK {
            // 睡到 deadline；期间的活动只会让下次醒来重算一次
            std::thread::sleep(IDLE_LOCK - idle);
            continue;
        }
        let mut locked = false;
        if let Ok(mut guard) = state.vault.lock() {
            if let Some(v) = guard.as_mut() {
                if v.is_unlocked() {
                    v.lock();
                    locked = true;
                }
            }
        }
        if locked {
            let _ = app.emit("vault-locked", "idle");
        }
        // 已经超时但库本来就是锁着的：别空转（解锁会重置 last_activity，回来会重算）
        std::thread::sleep(Duration::from_secs(5));
    });
}

/// Win11 的 DWM 圆角。Win10 上这个属性不存在，调用会失败——忽略即可，窗口照旧是直角。
#[cfg(windows)]
fn apply_rounded_corners(window: &tauri::WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWM_WINDOW_CORNER_PREFERENCE,
    };
    let Ok(hwnd) = window.hwnd() else { return };
    // DWMWCP_ROUND：不传 DWMWCP_DEFAULT，那个值让系统自己决定（无边框窗口上等于不圆）
    let pref = DWM_WINDOW_CORNER_PREFERENCE(2);
    unsafe {
        let _ = DwmSetWindowAttribute(
            HWND(hwnd.0 as _),
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &pref as *const _ as *const std::ffi::c_void,
            std::mem::size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        );
    }
}

/// 首帧之后才需要的一次性初始化：亮出窗口、托盘图标、浏览器桥。
///
/// 为什么不在 `setup` 里做：实测托盘创建 ~160ms、浏览器桥 ~620ms（`icacls` 子进程），
/// 而 `setup` 是同步跑的，这两笔全压在首帧之前。
///
/// 窗口为什么 `visible: false`：实测窗口 HWND 400~500ms 就建好了并显示，但 WebView2
/// 要 2.5~3s 才画出第一帧——中间两秒多就是用户看到的「黑屏」。现在改成等前端报告
/// 「已绘制」再 show，窗口第一次出现就是完整界面。
/// 两个兜底：前端异常时 4s 强制显示窗口；托盘则由 2.5s 定时器补建。
static LATE_INIT_DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static REVEAL_DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn reveal_window(app: &tauri::AppHandle) {
    if REVEAL_DONE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.set_focus();
        boot_trace::mark("窗口已显示");
    }
}

fn late_init(app: &tauri::AppHandle) {
    if LATE_INIT_DONE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let handle = app.clone();
    // 托盘图标挂在主线程的消息循环上；桥内部自己再起线程，放这里只为串行化。
    let dispatcher = app.clone();
    let _ = dispatcher.run_on_main_thread(move || {
        if let Err(e) = tray::build(&handle) {
            eprintln!("托盘创建失败：{e}");
        }
        bridge::start(handle.clone());
        boot_trace::mark("托盘与浏览器桥就绪（首帧后）");
    });
}

fn schedule_late_init(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(2500));
        late_init(&app);
    });
}

/// 前端的首帧兜底：正常情况下前端会主动调 `boot_ready`，这个定时器只防「页面挂了
/// 也不该让用户以为程序没启动」——4 秒后无论绘制到哪一步，至少把窗口亮出来。
fn schedule_force_reveal(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(4000));
        if !REVEAL_DONE.load(std::sync::atomic::Ordering::SeqCst) {
            boot_trace::mark("等待首帧超时，强制显示窗口");
            reveal_window(&app);
        }
    });
}

/// 启动画面（index.html 里的 #boot）已经画出来就调用：把窗口亮出来。
///
/// 与 `boot_ready` 分开的原因：亮窗口要尽早（否则用户点完图标几秒没反应），
/// 而托盘/浏览器桥会占主线程 ~780ms，放到 React 首帧之后再做，免得卡住启动动画。
#[tauri::command]
fn boot_reveal(app: tauri::AppHandle) {
    reveal_window(&app);
}

/// 前端首帧绘制完成后调用：触发 late_init。重复调用无副作用。
#[tauri::command]
fn boot_ready(app: tauri::AppHandle) {
    reveal_window(&app);
    late_init(&app);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    boot_trace::start();
    boot_trace::mark("run() 进入");
    // 必须最先做：第二个实例直接退出，避免两份内存状态互相覆盖
    single_instance::ensure_single_instance();
    boot_trace::mark("单实例检查完成");

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            // setup 回调是在 tauri 按配置建完窗口之后才跑的（见 tauri::app::setup），
            // 所以这一行的时间点≈窗口与 WebView 已创建完毕。
            boot_trace::mark("setup 开始（窗口已创建）");
            if let Some(w) = app.get_webview_window("main") {
                boot_trace::mark(&format!(
                    "主窗口可见={:?} 尺寸={:?}",
                    w.is_visible().unwrap_or(false),
                    w.inner_size().map(|s| (s.width, s.height)).unwrap_or((0, 0))
                ));
            }
            let data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            // 调试/测试可以指到别的文件，避免拿真实保险库做实验（界面上不暴露这个开关）
            let vault_path = match std::env::var("VAULTINE_VAULT_PATH") {
                Ok(p) if !p.trim().is_empty() => PathBuf::from(p),
                _ => data_dir.join("vaults").join(vault_core::DEFAULT_VAULT_FILE),
            };
            if let Some(parent) = vault_path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            app.manage(AppState {
                vault: Mutex::new(None),
                vault_path,
                data_dir: data_dir.clone(),
                throttle: Mutex::new(Throttle::new()),
                // 启动即当作「刚有动作」：否则程序开着但从没上报过动作时，一看门狗就会立刻锁
                last_activity: Mutex::new(Instant::now()),
            });
            spawn_idle_watchdog(app.handle().clone());

            // 窗口尺寸交给 tauri.conf.json（逻辑像素）；启动早期调用 set_size/center
            // 在高 DPI 下会把窗口压成 3×3，因此这里不做运行时调整。

            // 每次窗口拿到焦点就放开前台切换限制，让第二个实例能把本窗口顶上来
            // （前台锁策略会静默拒绝后台进程的 SetForegroundWindow）。
            if let Some(win) = app.get_webview_window("main") {
                single_instance::allow_being_raised();
                #[cfg(windows)]
                apply_rounded_corners(&win);
                let target = win.clone();
                let _ = win.on_window_event(move |event| match event {
                    // 每次窗口拿到焦点就放开前台切换限制，让第二个实例能把本窗口顶上来
                    // （前台锁策略会静默拒绝后台进程的 SetForegroundWindow）。
                    tauri::WindowEvent::Focused(true) => single_instance::allow_being_raised(),
                    // 关闭按钮默认只是收进托盘；真退出走托盘菜单（可在安全设置里改回直接退出）
                    tauri::WindowEvent::CloseRequested { api, .. } => {
                        if tray::close_to_tray() {
                            api.prevent_close();
                            let _ = target.hide();
                        }
                    }
                    _ => {}
                });
            }

            // 托盘与浏览器桥都挪到首帧之后（见 late_init）：启动阶段这两件事要 700ms 以上，
            // 而它们对「看得见的第一屏」没有任何贡献。
            schedule_late_init(app.handle().clone());
            schedule_force_reveal(app.handle().clone());
            // 热键与「锁屏即锁」：起一个自己的消息线程，成本几毫秒，且要在窗口刚建好就注册，
            // 否则用户在启动那几秒里按热键会没反应
            #[cfg(windows)]
            system_events::start(app.handle().clone(), None);
            // 自动同步：默认关闭（auto_minutes = 0），开了才按间隔搬密文
            sync::start_auto_sync(app.handle().clone());
            boot_trace::mark("自动同步启动 · setup 结束");
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            boot_mark,
            boot_reveal,
            boot_ready,
            app_status,
            create_vault,
            unlock_vault,
            lock_vault,
            list_entries,
            get_entry,
            save_entry,
            delete_entry,
            toggle_favorite,
            totp_code,
            vault_health,
            breach_check,
            change_password,
            list_backups,
            backup_preview,
            restore_backup,
            touch_activity,
            export_entries,
            import_file,
            set_close_to_tray,
            confirm_bridge_save,
            generate_password,
            generate_passphrase,
            #[cfg(windows)]
            set_hotkey,
            #[cfg(windows)]
            hotkey_status,
            sync::sync_status,
            sync::sync_save_config,
            sync::sync_test,
            sync::sync_now,
            sync::sync_disconnect,
            sync::sync_set_auto,
            git_sync::git_sync_status,
            git_sync::git_sync_save_config,
            git_sync::git_sync_test,
            git_sync::git_sync_now,
            git_sync::git_sync_disconnect,
            git_sync::git_sync_history,
            git_sync::git_sync_restore,
            clipboard::copy_secret,
            hello::hello_status,
            hello::hello_enable,
            hello::hello_disable,
            hello::hello_unlock,
            native_host::native_host_status,
            native_host::native_host_register,
            native_host::native_host_unregister
        ])
        .run(tauri::generate_context!())
        .expect("Vaultine 启动失败");
}
