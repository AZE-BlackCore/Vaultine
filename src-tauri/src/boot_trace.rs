//! 启动打点。
//!
//! 白屏/黑屏这类问题没法靠猜：窗口是 Tauri 在 `setup` 之前同步创建的，之后还要等
//! WebView2 起来、页面加载、React 挂载，任何一段变慢都表现为「窗口是空的」。
//! 这里把各阶段耗时写进 `%TEMP%\vaultine-boot.log`，只在设置 `VAULTINE_BOOT_TRACE=1`
//! 时生效——正常启动只多一次环境变量探测，不写盘、不分配。
use std::io::Write;
use std::sync::OnceLock;
use std::time::Instant;

static START: OnceLock<Instant> = OnceLock::new();
static ENABLED: OnceLock<bool> = OnceLock::new();

fn enabled() -> bool {
    *ENABLED.get_or_init(|| std::env::var_os("VAULTINE_BOOT_TRACE").is_some())
}

/// 记录进程内起点，必须在 `run()` 最开头调用一次。
pub fn start() {
    START.get_or_init(Instant::now);
    if enabled() {
        let path = std::env::temp_dir().join("vaultine-boot.log");
        let _ = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .and_then(|mut f| writeln!(f, "===== 启动 ====="));
    }
}

/// 打一个阶段点。未开启追踪时是空操作。
pub fn mark(stage: &str) {
    if !enabled() {
        return;
    }
    let elapsed = START.get_or_init(Instant::now).elapsed().as_millis();
    let path = std::env::temp_dir().join("vaultine-boot.log");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        // 前端传来的点带自己的 performance.now()，方便把「导航开始」也对上
        let _ = writeln!(f, "{elapsed:>6}ms  {stage}");
    }
}