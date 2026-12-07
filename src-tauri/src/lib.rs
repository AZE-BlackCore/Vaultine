//! Vaultine Tauri 后端：IPC 命令层。
//!
//! 边界约定：前端只发操作意图，主密钥、明文主密码、Argon2 派生都在 Rust 侧完成；
//! 列表接口只返回不含密码的 `EntryPreview`，密码明文仅在用户主动打开单条时返回。

use serde::Serialize;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{Manager, State};
use vault_core::{BackupInfo, Entry, EntryPreview, HealthReport, Vault, VaultMeta};

mod single_instance;
mod bridge;
mod clipboard;
mod dpapi;
mod hello;
// 公开出去是为了让 examples/ 下的探针能直接调 register/status 做真机验证
pub mod native_host;
mod sync;
mod tray;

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
}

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
    vault.change_password(&old_password, &new_password).map_err(err)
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

/// 从 CSV 导入条目。返回 `(新增, 因重复跳过)`。
#[tauri::command(rename_all = "snake_case")]
fn import_csv(state: State<'_, AppState>, path: String) -> Result<(usize, usize), String> {
    if !std::path::Path::new(&path).exists() {
        return Err(format!("找不到文件：{path}"));
    }
    let meta = std::fs::metadata(&path).map_err(err)?;
    if meta.len() > 8 * 1024 * 1024 {
        return Err("文件超过 8 MB，先确认它确实是密码表 CSV".into());
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("读取失败（CSV 需要 UTF-8 编码）：{e}"))?;
    let entries = vault_core::portable::parse_csv(&text).map_err(err)?;
    let mut guard = state.vault.lock().map_err(err)?;
    let vault = guard.as_mut().ok_or("保险库未解锁")?;
    vault.import_entries(entries).map_err(err)
}

/// 「关闭窗口时最小化到托盘」开关。偏好存在前端 localStorage，启动时重新推给 Rust，
/// 所以这里只维护一个进程内标记，不需要额外配置文件。
#[tauri::command]
fn set_close_to_tray(enabled: bool) {
    tray::set_close_to_tray(enabled);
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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // 必须最先做：第二个实例直接退出，避免两份内存状态互相覆盖
    single_instance::ensure_single_instance();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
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
            });

            // 窗口尺寸交给 tauri.conf.json（逻辑像素）；启动早期调用 set_size/center
            // 在高 DPI 下会把窗口压成 3×3，因此这里不做运行时调整。

            // 每次窗口拿到焦点就放开前台切换限制，让第二个实例能把本窗口顶上来
            // （前台锁策略会静默拒绝后台进程的 SetForegroundWindow）。
            if let Some(win) = app.get_webview_window("main") {
                single_instance::allow_being_raised();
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

            tray::build(app.handle())?;
            // 浏览器桥：起不来只影响插件，不影响桌面端本体，所以错误在内部吞掉并打日志
            bridge::start(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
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
            restore_backup,
            export_entries,
            import_csv,
            set_close_to_tray,
            confirm_bridge_save,
            generate_password,
            sync::sync_status,
            sync::sync_save_config,
            sync::sync_test,
            sync::sync_now,
            sync::sync_disconnect,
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