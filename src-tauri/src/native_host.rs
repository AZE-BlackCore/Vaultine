//! Browser extension ↔ desktop bridge registration.
//!
//! Chrome / Edge 只认注册表里登记的 Native Messaging host，而 manifest 里的
//! `allowed_origins` 必须写出扩展的完整 ID——这是这道机制唯一的鉴权手段。
//! 以前这一步靠 `scripts/install-native-host.ps1` 手动跑，用户得先在浏览器里找到
//! 32 位 ID、再开终端、再传参；把注册搬进设置页后，只剩「填 ID → 点一下」。
//!
//! 写的是 HKCU，不需要管理员权限。放行的只是用户在界面上填的那一个 ID，
//! 每次重填都整份覆盖 manifest，不会累积成「谁都能调」。

use serde::Serialize;
use std::path::{Path, PathBuf};

pub const HOST_NAME: &str = "io.vaultine.bridge";

/// 三个 Chromium 内核浏览器的注册表根键。用 HKCU，避免要管理员。
const BROWSERS: [(&str, &str); 3] = [
    ("Chrome", r"Software\Google\Chrome\NativeMessagingHosts"),
    ("Edge", r"Software\Microsoft\Edge\NativeMessagingHosts"),
    ("Chromium", r"Software\Chromium\NativeMessagingHosts"),
];

#[derive(Serialize, Clone)]
pub struct BrowserBinding {
    pub name: String,
    pub registered: bool,
}

#[derive(Serialize, Clone)]
pub struct NativeHostStatus {
    /// 当前 manifest 里放行的扩展 ID；没写过 manifest 时为 None
    pub extension_id: Option<String>,
    pub manifest_path: String,
    pub bridge_path: String,
    /// bridge 是否真的在预期位置；不在位时注册出去也是坏的，界面要能提示
    pub bridge_found: bool,
    pub browsers: Vec<BrowserBinding>,
}

/// 扩展 ID 是 32 个 a–p 的字母（公钥哈希的十六进制映射）。大小写不敏感，统一转小写。
pub fn normalize_extension_id(raw: &str) -> Result<String, String> {
    let id = raw.trim().to_ascii_lowercase();
    if id.is_empty() {
        return Err("请先填入扩展 ID".to_string());
    }
    if id.len() != 32 || !id.bytes().all(|b| (b'a'..=b'p').contains(&b)) {
        return Err(
            "扩展 ID 是 32 个 a–p 的字母，可在 chrome://extensions 的扩展卡片上看到".to_string(),
        );
    }
    Ok(id)
}

/// `%LOCALAPPDATA%\Vaultine`。安装包也装在这里，bridge 与 manifest 因此同属一个目录，
/// 用户搬动安装目录时两者不会走散。
fn data_dir() -> Result<PathBuf, String> {
    match std::env::var("LOCALAPPDATA") {
        Ok(v) if !v.trim().is_empty() => Ok(PathBuf::from(v).join("Vaultine")),
        _ => Err("读不到 %LOCALAPPDATA%，无法确定 native host 放哪".to_string()),
    }
}

pub fn manifest_path() -> Result<PathBuf, String> {
    Ok(data_dir()?.join("native-host").join(format!("{HOST_NAME}.json")))
}

/// bridge 位置：优先找与主程序同目录的那个（绿色版就是这样摆的），
/// 其次退回安装目录——安装包里 bridge 是 bundle resource，和 exe 同目录，
/// 所以两条路径在两种分发形态下都能命中。
pub fn bridge_path() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let p = dir.join("vaultine-bridge.exe");
            if p.is_file() {
                return p;
            }
        }
    }
    match data_dir() {
        Ok(d) => d.join("vaultine-bridge.exe"),
        Err(_) => PathBuf::from("vaultine-bridge.exe"),
    }
}

pub fn manifest_json(bridge: &Path, id: &str) -> String {
    // 手拼 JSON 而不是用 json! 宏：path 里带反斜杠，必须走字符串转义，
    // 交给 serde 处理才不会在 Windows 路径上翻车。
    let path = serde_json::to_string(&bridge.to_string_lossy().to_string())
        .unwrap_or_else(|_| "\"\"".to_string());
    let origin = serde_json::to_string(&format!("chrome-extension://{id}/"))
        .unwrap_or_else(|_| "\"\"".to_string());
    format!(
        "{{\n  \"name\": {name},\n  \"description\": {desc},\n  \"path\": {path},\n  \"type\": \"stdio\",\n  \"allowed_origins\": [\n    {origin}\n  ]\n}}\n",
        name = serde_json::to_string(HOST_NAME).unwrap(),
        desc = serde_json::to_string("Vaultine 浏览器桥：把扩展的请求转给桌面端").unwrap(),
    )
}

/// 从已写好的 manifest 里取回放行的扩展 ID，供界面回显。
pub fn read_registered_id(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    let first = v.get("allowed_origins")?.as_array()?.first()?.as_str()?;
    let id = first
        .strip_prefix("chrome-extension://")
        .unwrap_or(first)
        .trim_end_matches('/')
        .to_string();
    if id.is_empty() {
        None
    } else {
        Some(id)
    }
}

pub fn status() -> NativeHostStatus {
    let manifest = manifest_path().unwrap_or_else(|_| PathBuf::from(""));
    let bridge = bridge_path();
    NativeHostStatus {
        extension_id: read_registered_id(&manifest),
        manifest_path: manifest.to_string_lossy().to_string(),
        bridge_path: bridge.to_string_lossy().to_string(),
        bridge_found: bridge.is_file(),
        browsers: BROWSERS
            .iter()
            .map(|(name, root)| BrowserBinding {
                name: (*name).to_string(),
                registered: reg::is_registered(root),
            })
            .collect(),
    }
}

pub fn register(raw_id: &str) -> Result<NativeHostStatus, String> {
    let id = normalize_extension_id(raw_id)?;
    let bridge = bridge_path();
    if !bridge.is_file() {
        return Err(format!(
            "找不到 vaultine-bridge.exe（{}）。安装包会把它装在主程序旁边，绿色版请连同它一起解压。",
            bridge.display()
        ));
    }

    let manifest = manifest_path()?;
    if let Some(dir) = manifest.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("建目录 {} 失败：{e}", dir.display()))?;
    }
    // 必须是 UTF-8 无 BOM：带 BOM 时 Chrome 解析失败，且只报「清单文件无效」，
    // 排查会绕很远。所以这里用 WriteAllBytes 的等价物，不用带 BOM 的写入方式。
    std::fs::write(&manifest, manifest_json(&bridge, &id))
        .map_err(|e| format!("写 manifest 失败：{e}"))?;

    let path_str = manifest.to_string_lossy().to_string();
    let mut failures = Vec::new();
    for (name, root) in BROWSERS {
        if let Err(e) = reg::write_default(root, HOST_NAME, &path_str) {
            failures.push(format!("{name}: {e}"));
        }
    }
    if failures.len() == BROWSERS.len() {
        return Err(format!("三个浏览器都没注册成功（{}）", failures.join("；")));
    }
    Ok(status())
}

pub fn unregister() -> Result<NativeHostStatus, String> {
    for (_, root) in BROWSERS {
        // 本来就没有不算失败：用户点两下撤销不该报错
        let _ = reg::delete_key(root, HOST_NAME);
    }
    if let Ok(path) = manifest_path() {
        let _ = std::fs::remove_file(path);
    }
    Ok(status())
}

#[cfg(windows)]
mod reg {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegGetValueW, RegSetValueExW, HKEY,
        HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_SZ,
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// 写 `<root>\<key>` 的默认值为 manifest 路径。注册表只认这条默认值。
    pub fn write_default(root: &str, key: &str, value: &str) -> Result<(), String> {
        let sub = wide(&format!("{root}\\{key}"));
        let mut hkey = HKEY::default();
        unsafe {
            let rc = RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(sub.as_ptr()),
                None,
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                None,
                &mut hkey,
                None,
            );
            if rc != ERROR_SUCCESS {
                return Err(format!("打开键失败，错误码 {}", rc.0));
            }
            let data = wide(value);
            let bytes =
                std::slice::from_raw_parts(data.as_ptr() as *const u8, data.len() * std::mem::size_of::<u16>());
            let rc = RegSetValueExW(hkey, PCWSTR::null(), None, REG_SZ, Some(bytes));
            let _ = RegCloseKey(hkey);
            if rc != ERROR_SUCCESS {
                return Err(format!("写值失败，错误码 {}", rc.0));
            }
        }
        Ok(())
    }

    pub fn is_registered(root: &str) -> bool {
        let sub = wide(&format!("{root}\\{}", super::HOST_NAME));
        unsafe {
            let rc = RegGetValueW(
                HKEY_CURRENT_USER,
                PCWSTR(sub.as_ptr()),
                PCWSTR::null(),
                RRF_RT_REG_SZ,
                None,
                None,
                None,
            );
            rc == ERROR_SUCCESS
        }
    }

    pub fn delete_key(root: &str, key: &str) -> Result<(), String> {
        let sub = wide(&format!("{root}\\{key}"));
        unsafe {
            let rc = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(sub.as_ptr()));
            if rc != ERROR_SUCCESS {
                return Err(format!("删除键失败，错误码 {}", rc.0));
            }
        }
        Ok(())
    }

    // KEY_READ 只在类型推导时需要，显式引用一次避免 unused import
    #[allow(dead_code)]
    const _: u32 = KEY_READ.0;
}

#[cfg(not(windows))]
mod reg {
    pub fn write_default(_root: &str, _key: &str, _value: &str) -> Result<(), String> {
        Err("仅支持 Windows".to_string())
    }
    pub fn is_registered(_root: &str) -> bool {
        false
    }
    pub fn delete_key(_root: &str, _key: &str) -> Result<(), String> {
        Err("仅支持 Windows".to_string())
    }
}

// ------------------------------------------------------------------ Tauri 命令

#[tauri::command]
pub fn native_host_status() -> NativeHostStatus {
    status()
}

/// 用户在设置页填的扩展 ID 就落在这一步：写 manifest + 三个 HKCU 根键。
/// 只接受一个 ID，不做「追加」——多一条 origin 就等于多一个能调 bridge 的扩展。
#[tauri::command]
pub fn native_host_register(extension_id: String) -> Result<NativeHostStatus, String> {
    register(&extension_id)
}

#[tauri::command]
pub fn native_host_unregister() -> Result<NativeHostStatus, String> {
    unregister()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_lowercase_and_uppercase_ids() {
        assert_eq!(
            normalize_extension_id("dggaikhafaceoibpmelilekelkebibee").unwrap(),
            "dggaikhafaceoibpmelilekelkebibee"
        );
        // 用户常常直接把卡片上的 ID 复制过来，大小写混着来也得认
        assert_eq!(
            normalize_extension_id("  DGGAikhafaceoibpmelilekelkebibee  ").unwrap(),
            "dggaikhafaceoibpmelilekelkebibee"
        );
    }

    #[test]
    fn rejects_wrong_length_or_charset() {
        // 少一位
        assert!(normalize_extension_id("abc").is_err());
        // 33 位
        assert!(normalize_extension_id(&"a".repeat(33)).is_err());
        // 含 a–p 之外的字母（q 是常见的手误）
        assert!(normalize_extension_id(&format!("q{}", "a".repeat(31))).is_err());
        // 混进数字
        assert!(normalize_extension_id(&format!("1{}", "a".repeat(31))).is_err());
        assert!(normalize_extension_id("   ").is_err());
    }

    #[test]
    fn manifest_escapes_windows_path_and_pins_single_origin() {
        let json = manifest_json(Path::new(r"C:\Users\me\Vaultine\vaultine-bridge.exe"), "abcdefghijklmnopabcdefghijklmnop");
        // 反斜杠必须被转义，否则 Chrome 拿到的是非法 JSON
        assert!(json.contains(r"C:\\Users\\me\\Vaultine\\vaultine-bridge.exe"), "{json}");
        assert!(json.contains("chrome-extension://abcdefghijklmnopabcdefghijklmnop/"), "{json}");
        // 只放行一个 origin：多写一条就等于给别的扩展开门
        assert_eq!(json.matches("chrome-extension://").count(), 1, "{json}");
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["name"], HOST_NAME);
        assert_eq!(v["type"], "stdio");
    }

    #[test]
    fn reads_back_registered_id() {
        let dir = std::env::temp_dir().join(format!("vaultine-nh-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("m.json");
        std::fs::write(&p, manifest_json(Path::new("x.exe"), "abcdefghijklmnopabcdefghijklmnop")).unwrap();
        assert_eq!(
            read_registered_id(&p).as_deref(),
            Some("abcdefghijklmnopabcdefghijklmnop")
        );
        // 没有 manifest 时返回 None，界面据此显示「未注册」
        assert_eq!(read_registered_id(&dir.join("nope.json")), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}