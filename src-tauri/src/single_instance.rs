//! 单实例保护。
//!
//! 为什么需要：两个 Vaultine 进程各自持有一份内存状态，后保存的会整体覆盖先保存的，
//! 是真正的数据丢失路径（不是理论风险，实际撞到过）。
//!
//! 实现不引第三方依赖：Windows 命名互斥体做判定，命中已有实例就把它的窗口恢复并提到前台，
//! 然后本进程退出。互斥体随进程结束自动释放，不会留残留文件。

/// 与 `tauri.conf.json` 里窗口标题保持一致；作为查找窗口的快速路径。
const WINDOW_TITLE: &str = "Vaultine · 个人保险库";
const MUTEX_NAME: &str = "Local\\Vaultine.SingleInstance";

const ERROR_ALREADY_EXISTS: u32 = 183;
const SW_RESTORE: i32 = 9;

#[cfg(windows)]
mod imp {
    use super::{ERROR_ALREADY_EXISTS, SW_RESTORE};
    use std::ffi::c_void;

    type Handle = *mut c_void;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateMutexW(attrs: *const c_void, initial_owner: i32, name: *const u16) -> Handle;
        fn GetLastError() -> u32;
        fn GetCurrentThreadId() -> u32;
        fn OpenProcess(desired_access: u32, inherit: i32, process_id: u32) -> Handle;
        fn QueryFullProcessImageNameW(
            process: Handle,
            flags: u32,
            exe_name: *mut u16,
            size: *mut u32,
        ) -> i32;
        fn CloseHandle(handle: Handle) -> i32;
    }

    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(class_name: *const u16, window_name: *const u16) -> Handle;
        fn ShowWindow(hwnd: Handle, cmd: i32) -> i32;
        fn SetForegroundWindow(hwnd: Handle) -> i32;
        fn GetForegroundWindow() -> Handle;
        fn BringWindowToTop(hwnd: Handle) -> i32;
        fn AttachThreadInput(attach: u32, attach_to: u32, do_attach: i32) -> i32;
        fn FlashWindowEx(info: *mut FlashInfo) -> i32;
        fn AllowSetForegroundWindow(pid: i32) -> i32;
        fn EnumWindows(cb: EnumProc, lparam: isize) -> i32;
        fn GetWindowThreadProcessId(hwnd: Handle, pid: *mut u32) -> u32;
        fn IsWindowVisible(hwnd: Handle) -> i32;
    }

    /// `FLASHWINFO`，用于强制前台失败时给任务栏一个提示。
    #[repr(C)]
    struct FlashInfo {
        cb_size: u32,
        hwnd: Handle,
        flags: u32,
        count: u32,
        timeout: u32,
    }

    const FLASHW_ALL: u32 = 3;
    const FLASHW_TIMERNOFG: u32 = 12;

    type EnumProc = extern "system" fn(Handle, isize) -> i32;

    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// 返回 true 表示本进程是唯一实例，可以继续启动。
    pub fn acquire(mutex_name: &str) -> bool {
        let name = wide(mutex_name);
        // SAFETY: 传的是有效的、以 0 结尾的 UTF-16 缓冲区；返回值只用于判空。
        let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
        if handle.is_null() {
            // 拿不到互斥体（极端情况）按「允许启动」处理，不能因为这个把应用锁死。
            return true;
        }
        // SAFETY: CreateMutexW 之后立即取错误码，语义明确。
        let already = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        if already {
            // 句柄故意不关闭：它要活到进程结束，进程退出时内核回收。
            return false;
        }
        true
    }

    struct Ctx {
        target: String,
        found: Handle,
    }

    extern "system" fn enum_cb(hwnd: Handle, lparam: isize) -> i32 {
        // SAFETY: lparam 由 EnumWindows 原样传回，指向仍在栈上的 Ctx。
        let ctx = unsafe { &mut *(lparam as *mut Ctx) };
        // SAFETY: hwnd 由系统给出的顶层窗口句柄。
        unsafe {
            if IsWindowVisible(hwnd) == 0 {
                return 1;
            }
            let mut pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == 0 {
                return 1;
            }
            let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if proc.is_null() {
                return 1;
            }
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(proc, 0, buf.as_mut_ptr(), &mut len);
            CloseHandle(proc);
            if ok == 0 || len == 0 {
                return 1;
            }
            let path = String::from_utf16_lossy(&buf[..len as usize]);
            let name = path.rsplit(['\\', '/']).next().unwrap_or("").to_ascii_lowercase();
            if name == ctx.target {
                ctx.found = hwnd;
                return 0; // 找到即停
            }
            1
        }
    }

    /// 找同名的另一个 Vaultine 窗口。先按标题找（快），找不到就遍历顶层窗口按进程映像名匹配
    /// —— 无边框窗口在某些环境下 Win32 标题是空的，只靠标题会漏。
    fn find_running_window(title: &str) -> Handle {
        let title_w = wide(title);
        // SAFETY: 类名为空表示按标题查找；标题缓冲区以 0 结尾。
        let by_title = unsafe { FindWindowW(std::ptr::null(), title_w.as_ptr()) };
        if !by_title.is_null() {
            return by_title;
        }

        let target = std::env::current_exe()
            .ok()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()))
            .unwrap_or_else(|| "vaultine.exe".to_string());
        let mut ctx = Ctx { target, found: std::ptr::null_mut() };
        // SAFETY: 回调函数签名与 Win32 约定一致，lparam 指向调用栈上的 ctx，调用期间有效。
        unsafe {
            EnumWindows(enum_cb, &mut ctx as *mut Ctx as isize);
        }
        ctx.found
    }

    /// 把已经运行的那个窗口恢复并提到前台，让用户明白「为什么没开第二个」。
    pub fn focus_existing(title: &str) {
        let hwnd = find_running_window(title);
        if hwnd.is_null() {
            return;
        }
        // SAFETY: hwnd 来自 FindWindowW / EnumWindows，非空已在上面判过。
        unsafe {
            ShowWindow(hwnd, SW_RESTORE);

            // 直接 SetForegroundWindow 常被前台锁策略拒掉（调用方不是前台进程），
            // 于是借前台线程的输入队列把窗口顶上去。
            let fg = GetForegroundWindow();
            if fg != hwnd {
                let fg_tid = GetWindowThreadProcessId(fg, std::ptr::null_mut());
                let my_tid = GetCurrentThreadId();
                let attached = fg_tid != 0 && fg_tid != my_tid && AttachThreadInput(my_tid, fg_tid, 1) != 0;
                SetForegroundWindow(hwnd);
                BringWindowToTop(hwnd);
                if attached {
                    AttachThreadInput(my_tid, fg_tid, 0);
                }
            }

            // 仍没抢到前台（系统策略），至少让任务栏按钮闪一下，别让用户以为没反应。
            if GetForegroundWindow() != hwnd {
                let mut info = FlashInfo {
                    cb_size: std::mem::size_of::<FlashInfo>() as u32,
                    hwnd,
                    flags: FLASHW_ALL | FLASHW_TIMERNOFG,
                    count: 3,
                    timeout: 0,
                };
                FlashWindowEx(&mut info);
            }
        }
    }

    /// 允许任意进程把本窗口提到前台。
    ///
    /// 前台锁策略下，后台进程的 SetForegroundWindow 会被静默拒绝，第二个实例就抢不动前台。
    /// 本进程每次拿到焦点时重新授权一次，等价于「我在最前面时，允许别人来叫我」。
    pub fn grant_foreground_permission() {
        const ASFW_ANY: i32 = -1;
        // SAFETY: ASFW_ANY 表示不限定进程，无内存访问风险。
        unsafe {
            AllowSetForegroundWindow(ASFW_ANY);
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn acquire(_mutex_name: &str) -> bool {
        true
    }
    pub fn focus_existing(_title: &str) {}
    pub fn grant_foreground_permission() {}
}

/// 主窗口获得焦点时调用，放开前台切换限制。
pub fn allow_being_raised() {
    imp::grant_foreground_permission();
}

/// 在创建任何窗口 / 加载保险库之前调用。
///
/// 若已有实例在跑：把它的窗口提到前台，然后结束当前进程。
pub fn ensure_single_instance() {
    // 只在 debug 构建里给自动化测试留一个逃生口：探针要能在用户正开着正式版的情况下
    // 起一个临时库实例去验窗口行为。release 构建里这个分支不存在，行为不变。
    #[cfg(any(debug_assertions, feature = "probe"))]
    if std::env::var_os("VAULTINE_NO_SINGLE_INSTANCE").is_some() {
        return;
    }
    if imp::acquire(MUTEX_NAME) {
        return;
    }
    imp::focus_existing(WINDOW_TITLE);
    // 让用户看到的是「窗口跳到前台」，而不是「点了没反应」。
    std::process::exit(0);
}