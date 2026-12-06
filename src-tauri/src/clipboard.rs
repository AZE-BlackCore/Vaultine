//! 敏感文本剪贴板。
//!
//! 为什么不用 `navigator.clipboard`：WebView2 下 `readText()` 常被策略拒绝，前端就只能
//! 「到期无条件清空」——用户期间复制的别的文字会被一起抹掉。把写入和清除都放到 Rust 侧，
//! 清除前能拿到真实内容做比对，既保证口令不在剪贴板里久留，也不误伤无关内容。
//!
//! 不引第三方依赖：直接用 user32/kernel32 的剪贴板 API。

use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

const CF_UNICODETEXT: u32 = 13;
const GMEM_MOVEABLE: u32 = 0x0002;

/// 每次写入自增。定时器只在「自己仍是最后一次写入」时才动手，避免连点时旧定时器清掉新内容。
static GENERATION: AtomicU64 = AtomicU64::new(0);

#[cfg(windows)]
mod imp {
    use super::{CF_UNICODETEXT, GMEM_MOVEABLE};
    use std::ffi::c_void;
    use std::time::Duration;

    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalAlloc(flags: u32, bytes: usize) -> *mut c_void;
        fn GlobalLock(mem: *mut c_void) -> *mut c_void;
        fn GlobalUnlock(mem: *mut c_void) -> i32;
        fn GlobalFree(mem: *mut c_void) -> *mut c_void;
    }

    #[link(name = "user32")]
    extern "system" {
        fn OpenClipboard(owner: *mut c_void) -> i32;
        fn CloseClipboard() -> i32;
        fn EmptyClipboard() -> i32;
        fn SetClipboardData(format: u32, mem: *mut c_void) -> *mut c_void;
        fn GetClipboardData(format: u32) -> *mut c_void;
        fn IsClipboardFormatAvailable(format: u32) -> i32;
    }

    /// 剪贴板同一时刻只能被一个进程打开，被占用时短暂重试。
    fn with_clipboard<T>(owner: *mut c_void, f: impl FnOnce() -> T) -> Option<T> {
        for _ in 0..5 {
            // SAFETY: owner 可为 0 或有效 HWND，系统不要求该句柄必须属于当前线程。
            if unsafe { OpenClipboard(owner) } != 0 {
                let r = f();
                // SAFETY: 与上面的 OpenClipboard 成对。
                unsafe {
                    CloseClipboard();
                }
                return Some(r);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        None
    }

    pub fn write_text(owner: *mut c_void, text: &str) -> Result<(), String> {
        // 以 0 结尾的 UTF-16，系统要按 C 字符串语义读。
        let utf16: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let bytes = utf16.len() * 2;

        let ok = with_clipboard(owner, || unsafe {
            if EmptyClipboard() == 0 {
                return false;
            }
            let mem = GlobalAlloc(GMEM_MOVEABLE, bytes);
            if mem.is_null() {
                return false;
            }
            let dst = GlobalLock(mem);
            if dst.is_null() {
                GlobalFree(mem);
                return false;
            }
            std::ptr::copy_nonoverlapping(utf16.as_ptr() as *const u8, dst as *mut u8, bytes);
            GlobalUnlock(mem);
            // 成功后这块内存归系统所有，不能再 GlobalFree。
            if SetClipboardData(CF_UNICODETEXT, mem).is_null() {
                GlobalFree(mem);
                return false;
            }
            true
        });

        match ok {
            Some(true) => Ok(()),
            Some(false) => Err("剪贴板写入失败".into()),
            None => Err("剪贴板被其他程序占用".into()),
        }
    }

    pub fn read_text(owner: *mut c_void) -> Option<String> {
        with_clipboard(owner, || unsafe {
            if IsClipboardFormatAvailable(CF_UNICODETEXT) == 0 {
                return None;
            }
            let mem = GetClipboardData(CF_UNICODETEXT);
            if mem.is_null() {
                return None;
            }
            let ptr = GlobalLock(mem);
            if ptr.is_null() {
                return None;
            }
            let w = ptr as *const u16;
            let mut len = 0usize;
            // 上限只是防御：正常剪贴板文本不会到 1M 个字符。
            while len < 1_000_000 && *w.add(len) != 0 {
                len += 1;
            }
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(w, len));
            GlobalUnlock(mem);
            Some(s)
        })
        .flatten()
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn write_text(_owner: *mut c_void, _text: &str) -> Result<(), String> {
        Err("当前平台未实现".into())
    }
    pub fn read_text(_owner: *mut c_void) -> Option<String> {
        None
    }
}

/// 把文本写进剪贴板；`clear_after_ms > 0` 时在后台线程到期清除。
///
/// 清除前会比对当前内容是否仍是本次写入的值——用户中途复制了别的东西就不动它。
#[tauri::command]
pub fn copy_secret(app: tauri::AppHandle, text: String, clear_after_ms: u64) -> Result<(), String> {
    // 有窗口句柄更稳（系统会把剪贴板归属记到该窗口）；拿不到就用 0。
    let owner = owner_handle(&app);
    imp::write_text(owner, &text)?;

    if clear_after_ms == 0 {
        GENERATION.fetch_add(1, Ordering::SeqCst);
        return Ok(());
    }

    let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    let expected = text;
    // 裸指针不能跨线程传，转成整数带过去（HWND 的值本身与线程无关）。
    let owner_addr = owner as usize;
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(clear_after_ms));
        // 期间又复制过（哪怕是同样的文本），交给新的定时器负责。
        if GENERATION.load(Ordering::SeqCst) != generation {
            return;
        }
        let owner = owner_addr as *mut c_void;
        if imp::read_text(owner).as_deref() != Some(expected.as_str()) {
            return;
        }
        let _ = imp::write_text(owner, "");
    });

    Ok(())
}

#[cfg(windows)]
fn owner_handle(app: &tauri::AppHandle) -> *mut c_void {
    use tauri::Manager;
    app.get_webview_window("main")
        .and_then(|w| w.hwnd().ok())
        .map(|h| h.0)
        .unwrap_or(std::ptr::null_mut())
}

#[cfg(not(windows))]
fn owner_handle(_app: &tauri::AppHandle) -> *mut c_void {
    std::ptr::null_mut()
}