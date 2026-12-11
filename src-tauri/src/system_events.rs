//! 系统事件：全局热键唤出 + 「锁屏 / 休眠就锁库」。
//!
//! 为什么自己起一个消息线程，而不是用插件：
//! - 热键要能**换键**并报告「被别的程序占了」这种失败，插件只给一个笼统的 Result；
//! - 会话锁定（`WM_WTSSESSION_CHANGE`）与休眠（`WM_POWERBROADCAST`）必须收在同一个
//!   隐藏窗口上，且**不能**是 message-only 窗口——广播消息不会投递到 message-only 窗口。
//!
//! 线程模型：一个线程建隐藏顶层窗口 → `WTSRegisterSessionNotification` → 注册热键 →
//! `GetMessageW` 循环。改键通过 `PostThreadMessageW` 唤醒该线程，在它的消息队列里
//! 重新注册（`RegisterHotKey` 注册在哪个线程，`WM_HOTKEY` 就投到哪个线程）。

#![cfg(windows)]

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::RemoteDesktop::{
    WTSRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION,
};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, PostThreadMessageW,
    RegisterClassExW, SC_MONITORPOWER, TranslateMessage, MSG, WNDCLASSEXW, WM_APP, WM_HOTKEY,
    WM_POWERBROADCAST, WM_SYSCOMMAND, WM_WTSSESSION_CHANGE, WS_POPUP,
};

/// 热键 id：一个进程只用一个热键。
const HOTKEY_ID: i32 = 1;
/// 唤醒消息线程去处理改键请求的自定义消息。
const WM_APP_RELOAD: u32 = WM_APP + 101;

/// 电源事件：进入睡眠。
const PBT_APMSUSPEND: u32 = 0x0004;
/// 会话事件：注销 / 锁定（解锁是 0x8，不处理）。
const WTS_SESSION_LOGOFF: u32 = 0x6;
const WTS_SESSION_LOCK: u32 = 0x7;

/// 默认热键：Ctrl+Alt+V（V 取自 Vaultine）。
///
/// 最初想用 Ctrl+Shift+Space，实测在本机上已被别的程序占着（`RegisterHotKey` 返回 1409），
/// 所以改用三键组合——被输入法、截图工具、剪贴板工具同时占用的概率都低。
pub const DEFAULT_HOTKEY: &str = "Ctrl+Alt+V";

struct HotkeyCmd {
    mods: u32,
    vk: u32,
    spec: String,
    reply: Sender<Result<(), String>>,
}

static CMD_TX: OnceLock<Mutex<Option<Sender<HotkeyCmd>>>> = OnceLock::new();
static THREAD_ID: AtomicU32 = AtomicU32::new(0);
static APP: OnceLock<AppHandle> = OnceLock::new();
static CURRENT: Mutex<Option<(u32, u32)>> = Mutex::new(None);
static REGISTERED: AtomicU32 = AtomicU32::new(0); // 0 未知 / 1 成功 / 2 失败

fn cmd_slot() -> &'static Mutex<Option<Sender<HotkeyCmd>>> {
    CMD_TX.get_or_init(|| Mutex::new(None))
}

/// 当前热键是否真的注册上了（界面用它显示「已生效 / 被占用」）。
#[derive(serde::Serialize, Clone)]
pub struct HotkeyStatus {
    pub spec: String,
    pub registered: bool,
    pub message: String,
}

pub fn status() -> HotkeyStatus {
    let registered = REGISTERED.load(Ordering::Relaxed) == 1;
    let spec = last_spec();
    HotkeyStatus {
        message: if registered {
            "热键已生效".into()
        } else if spec.is_empty() {
            "还没注册热键".into()
        } else {
            format!("{spec} 没能注册：可能被其它程序占用了")
        },
        spec,
        registered,
    }
}

static LAST_SPEC: Mutex<String> = Mutex::new(String::new());

fn last_spec() -> String {
    LAST_SPEC.lock().map(|g| g.clone()).unwrap_or_default()
}

fn set_last_spec(spec: &str) {
    if let Ok(mut g) = LAST_SPEC.lock() {
        *g = spec.to_string();
    }
}

/* ------------------------------------------------------------------ */
/* 热键字符串 ⇄ 修饰位 / 虚拟键                                        */
/* ------------------------------------------------------------------ */

/// 解析 `Ctrl+Shift+Space` 这类写法，返回 `(修饰位, 虚拟键, 规范写法)`。
///
/// 规则：至少一个修饰键（否则等于把某个字母键从全系统抢走）；键名支持 A–Z、0–9、
/// F1–F24、Space、Enter、Tab、Esc。别名 ctrl/control、win/super/meta 都认。
pub fn parse_hotkey(input: &str) -> Result<(u32, u32, String), String> {
    let raw = input.trim();
    if raw.is_empty() {
        return Err("热键不能为空".into());
    }
    let mut mods = 0u32;
    let mut key: Option<(u32, String)> = None;
    let mut mod_names: Vec<&'static str> = Vec::new();

    for part in raw.split('+') {
        let p = part.trim();
        if p.is_empty() {
            return Err(format!("「{raw}」写法不对：+ 两边都要有键名"));
        }
        let lower = p.to_ascii_lowercase();
        match lower.as_str() {
            "ctrl" | "control" | "ctl" => {
                mods |= MOD_CONTROL;
                mod_names.push("Ctrl");
            }
            "shift" => {
                mods |= MOD_SHIFT;
                mod_names.push("Shift");
            }
            "alt" => {
                mods |= MOD_ALT;
                mod_names.push("Alt");
            }
            "win" | "super" | "meta" | "cmd" => {
                mods |= MOD_WIN;
                mod_names.push("Win");
            }
            _ => {
                if key.is_some() {
                    return Err("只支持一个非修饰键".into());
                }
                key = Some((parse_key(&lower, p)?, display_key(&lower, p)));
            }
        }
    }

    let (vk, key_name) = key.ok_or_else(|| "缺少要按的键，例如 Ctrl+Shift+Space".to_string())?;
    if mods == 0 {
        return Err("至少需要一个修饰键（Ctrl / Shift / Alt / Win）".into());
    }
    // 修饰键按固定顺序输出，避免「Shift+Ctrl+K」和「Ctrl+Shift+K」显示成两种
    mod_names.sort_by_key(|m| match *m {
        "Ctrl" => 0,
        "Shift" => 1,
        "Alt" => 2,
        _ => 3,
    });
    Ok((mods, vk, format!("{}+{}", mod_names.join("+"), key_name)))
}

fn parse_key(lower: &str, orig: &str) -> Result<u32, String> {
    if lower.len() == 1 {
        let c = lower.chars().next().unwrap();
        if c.is_ascii_alphabetic() {
            return Ok(c.to_ascii_uppercase() as u32); // VK_A..VK_Z 就是 0x41..0x5A
        }
        if c.is_ascii_digit() {
            return Ok(c as u32); // VK_0..VK_9 就是 0x30..0x39
        }
    }
    if let Some(rest) = lower.strip_prefix('f') {
        if let Ok(n) = rest.parse::<u32>() {
            if (1..=24).contains(&n) {
                return Ok(0x70 + n - 1); // VK_F1 = 0x70
            }
        }
    }
    match lower {
        "space" => Ok(0x20),
        "enter" | "return" => Ok(0x0D),
        "tab" => Ok(0x09),
        "esc" | "escape" => Ok(0x1B),
        _ => Err(format!("不认识的键：{orig}")),
    }
}

fn display_key(lower: &str, orig: &str) -> String {
    if lower.len() == 1 {
        return lower.to_ascii_uppercase();
    }
    match lower {
        "space" => "Space".into(),
        "enter" | "return" => "Enter".into(),
        "tab" => "Tab".into(),
        "esc" | "escape" => "Esc".into(),
        _ => orig.to_ascii_uppercase(),
    }
}

/* ------------------------------------------------------------------ */
/* 对外入口                                                            */
/* ------------------------------------------------------------------ */

/// 启动系统事件线程。`hotkey` 为空时用 [`DEFAULT_HOTKEY`]。
pub fn start(app: AppHandle, hotkey: Option<&str>) {
    let _ = APP.set(app.clone());
    let (tx, rx) = channel();
    if let Ok(mut slot) = cmd_slot().lock() {
        *slot = Some(tx);
    }
    let want = match hotkey.map(parse_hotkey).transpose() {
        Ok(Some(v)) => Some(v),
        Ok(None) => match parse_hotkey(DEFAULT_HOTKEY) {
            Ok(v) => Some(v),
            Err(_) => None,
        },
        Err(e) => {
            eprintln!("热键写法无效，改用默认：{e}");
            parse_hotkey(DEFAULT_HOTKEY).ok()
        }
    };
    std::thread::Builder::new()
        .name("vaultine-system-events".into())
        .spawn(move || run(app, want, rx))
        .map(|_| ())
        .unwrap_or_else(|e| eprintln!("系统事件线程启动失败：{e}"));
}

/// 换热键：在线程消息队列里注销旧的、注册新的，同步返回结果。
pub fn set_hotkey(spec: &str) -> Result<HotkeyStatus, String> {
    let (mods, vk, normalized) = parse_hotkey(spec)?;
    let tx = cmd_slot()
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .ok_or("系统事件线程还没起来")?;
    let (reply_tx, reply_rx) = channel();
    tx.send(HotkeyCmd { mods, vk, spec: normalized, reply: reply_tx })
        .map_err(|_| "系统事件线程已退出".to_string())?;
    let tid = THREAD_ID.load(Ordering::Relaxed);
    unsafe {
        let _ = PostThreadMessageW(tid, WM_APP_RELOAD, 0, 0);
    }
    match reply_rx.recv_timeout(Duration::from_secs(3)) {
        Ok(Ok(())) => Ok(status()),
        Ok(Err(e)) => {
            // 新键没抢到时注册线程会把旧键装回去，所以这里 registered 要照实反映「现在还有效没有」
            let registered = REGISTERED.load(Ordering::Relaxed) == 1;
            Ok(HotkeyStatus { spec: last_spec(), registered, message: e })
        }
        Err(_) => Err("等待热键注册结果超时".into()),
    }
}

fn run(app: AppHandle, initial: Option<(u32, u32, String)>, rx: Receiver<HotkeyCmd>) {
    unsafe {
        let hinstance = GetModuleHandleW(std::ptr::null());
        let class_name: Vec<u16> = "VaultineSystemWatch\0".encode_utf16().collect();
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
            hIconSm: std::ptr::null_mut(),
        };
        if RegisterClassExW(&wc) == 0 {
            eprintln!("注册系统事件窗口类失败");
            return;
        }
        // 隐藏的顶层窗口：WS_POPUP 且不带 WS_VISIBLE。必须是顶层窗口，
        // 否则收不到 WM_POWERBROADCAST 这类广播。
        let hwnd: HWND = CreateWindowExW(
            0,
            class_name.as_ptr(),
            std::ptr::null(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinstance,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            eprintln!("创建系统事件窗口失败");
            return;
        }
        if WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) == 0 {
            // 不是致命问题：热键还能用，只是少了「锁屏即锁」这一条
            eprintln!("会话通知注册失败：锁屏时不会自动锁库");
        }

        THREAD_ID.store(GetCurrentThreadId(), Ordering::Relaxed);

        if let Some((mods, vk, spec)) = initial {
            match register(hwnd, mods, vk) {
                Ok(()) => {
                    set_last_spec(&spec);
                    REGISTERED.store(1, Ordering::Relaxed);
                }
                Err(msg) => {
                    // 失败时不记进 last_spec：它表示「现在真的在用的那一个」
                    REGISTERED.store(2, Ordering::Relaxed);
                    eprintln!("{msg}");
                    let _ = app.emit(
                        "vaultine://hotkey",
                        HotkeyStatus { spec, registered: false, message: msg },
                    );
                }
            }
        }

        let mut msg: MSG = std::mem::zeroed();
        loop {
            let r = GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0);
            if r <= 0 {
                break;
            }
            if msg.message == WM_APP_RELOAD {
                loop {
                    match rx.try_recv() {
                        Ok(cmd) => {
                            let _ = UnregisterHotKey(hwnd, HOTKEY_ID);
                            let prev = CURRENT.lock().ok().and_then(|g| *g);
                            match register(hwnd, cmd.mods, cmd.vk) {
                                Ok(()) => {
                                    set_last_spec(&cmd.spec);
                                    REGISTERED.store(1, Ordering::Relaxed);
                                    let _ = cmd.reply.send(Ok(()));
                                }
                                Err(e) => {
                                    // 新键被占用时把旧键装回去：改键失败不该连唤出能力一起丢掉
                                    let restored = matches!(prev, Some((m, v)) if register(hwnd, m, v).is_ok());
                                    if restored {
                                        REGISTERED.store(1, Ordering::Relaxed);
                                    } else {
                                        REGISTERED.store(2, Ordering::Relaxed);
                                        eprintln!("{e}");
                                    }
                                    let msg = if restored {
                                        format!("{e}；已保留原来的 {}", last_spec())
                                    } else {
                                        e
                                    };
                                    let _ = cmd.reply.send(Err(msg));
                                }
                            }
                        }
                        Err(TryRecvError::Empty) => break,
                        Err(TryRecvError::Disconnected) => break,
                    }
                }
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

unsafe fn register(hwnd: HWND, mods: u32, vk: u32) -> Result<(), String> {
    // MOD_NOREPEAT：按住不放只触发一次，否则窗口会被反复顶到前台
    let ok = RegisterHotKey(hwnd, HOTKEY_ID, mods | MOD_NOREPEAT, vk);
    if ok != 0 {
        if let Ok(mut g) = CURRENT.lock() {
            *g = Some((mods, vk));
        }
        return Ok(());
    }
    let err = std::io::Error::last_os_error();
    // 1409 = ERROR_HOTKEY_ALREADY_REGISTERED，是最常见的一种，单独说清楚
    if err.raw_os_error() == Some(1409) {
        Err("热键注册失败：该组合已被其它程序占用，换一个试试".into())
    } else {
        Err(format!("热键注册失败：系统拒绝了这次注册（{err}）"))
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_HOTKEY if wparam as i32 == HOTKEY_ID => {
            summon();
            0
        }
        WM_WTSSESSION_CHANGE => {
            let reason = wparam as u32;
            if reason == WTS_SESSION_LOCK || reason == WTS_SESSION_LOGOFF {
                lock_now("session-lock");
            }
            0
        }
        WM_POWERBROADCAST if wparam as u32 == PBT_APMSUSPEND => {
            lock_now("suspend");
            0
        }
        // 显示器断电（含「关闭屏幕」与合盖休眠前的关屏）：lParam=2 表示 off。
        // 这一条是广播消息，隐藏的顶层窗口也能收到。
        WM_SYSCOMMAND if (wparam as u32) == SC_MONITORPOWER && lparam as i32 == 2 => {
            lock_now("monitor-off");
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// 热键：把窗口顶到面前。锁着的时候前端会把焦点落到主密码框。
fn summon() {
    let Some(app) = APP.get() else { return };
    crate::single_instance::allow_being_raised();
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
    let _ = app.emit("vaultine://summon", ());
}

/// 锁屏 / 休眠：先擦密钥（Rust 侧决定，不等前端点头），再让界面回到锁屏。
fn lock_now(reason: &str) {
    let Some(app) = APP.get() else { return };
    crate::tray::lock_from_tray(app);
    let _ = app.emit("vaultine://system-lock", reason);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_common_combinations() {
        assert_eq!(parse_hotkey("Ctrl+Shift+Space").unwrap(), (MOD_CONTROL | MOD_SHIFT, 0x20, "Ctrl+Shift+Space".into()));
        assert_eq!(parse_hotkey("ctrl+k").unwrap(), (MOD_CONTROL, 0x4B, "Ctrl+K".into()));
        assert_eq!(parse_hotkey("Shift+Ctrl+Alt+L").unwrap(), (MOD_CONTROL | MOD_SHIFT | MOD_ALT, 0x4C, "Ctrl+Shift+Alt+L".into()));
        assert_eq!(parse_hotkey("Win+F12").unwrap(), (MOD_WIN, 0x7B, "Win+F12".into()));
        assert_eq!(parse_hotkey("Ctrl+1").unwrap().1, 0x31);
    }

    #[test]
    fn rejects_bad_specs() {
        assert!(parse_hotkey("").is_err());
        assert!(parse_hotkey("K").is_err(), "没有修饰键会抢走正常打字");
        assert!(parse_hotkey("Ctrl+").is_err());
        assert!(parse_hotkey("Ctrl+K+L").is_err());
        assert!(parse_hotkey("Ctrl+F25").is_err());
        assert!(parse_hotkey("Ctrl+中").is_err());
    }

    #[test]
    fn unknown_separator_spelling_is_ok() {
        // 用户手写「control」「super」也认
        assert_eq!(parse_hotkey("control+shift+space").unwrap().2, "Ctrl+Shift+Space");
        assert_eq!(parse_hotkey("super+space").unwrap().0, MOD_WIN);
    }
}
