//! WebDAV 同步的命令层。
//!
//! 三件事在这里完成，别的都下沉到 `vault_sync`：
//! 1. **凭据保护**：WebDAV 密码用 Windows DPAPI 加密存储（绑定当前用户），
//!    不落明文、不进 `sync.json`、不经 IPC 回传给前端。
//! 2. **文件落地**：下载覆盖本地前先留一份 history 备份，然后 tmp + rename，
//!    中途掉电不会留下半个库。
//! 3. **内存一致**：覆盖本地文件后必须把内存里那个 `Vault` 丢掉——
//!    它的密钥对应旧文件，留着只会写回一个「看起来正常但和新文件无关」的库。

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, Manager};
use vault_sync::{
    decide, read_local_stamp, stamp_of_bytes, Action, ConflictKind, RemoteStamp, SyncConfig,
    SyncFile, SyncProgress, WebDav,
};

use crate::dpapi::{dpapi_protect, dpapi_unprotect};
use crate::AppState;

/// 同一时刻只允许一个同步在跑：两个同步线程互相覆盖，最后写谁赢全看调度。
pub(crate) static SYNCING: AtomicBool = AtomicBool::new(false);

fn cfg_paths(data_dir: &Path) -> (PathBuf, PathBuf) {
    let dir = data_dir.join("sync");
    (dir.join("sync.json"), dir.join("sync.secret"))
}

/// 上次同步成功时的密文基线：三方合并要拿它当「共同祖先」。
/// 只存密文，没有主密码一样打不开；锁屏状态下的同步也不受影响。
fn base_path(data_dir: &Path) -> PathBuf {
    data_dir.join("sync").join("base.vault")
}

/// 每次同步成功（上传 / 下载 / 合并）后刷新基线。写失败只影响下一次合并，不阻断同步。
fn save_base(data_dir: &Path, bytes: &[u8]) {
    let p = base_path(data_dir);
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(e) = std::fs::write(&p, bytes) {
        eprintln!("基线快照写入失败（下次合并只能用人工选择）：{e}");
    }
}

#[derive(Serialize)]
pub struct SyncStatus {
    pub configured: bool,
    pub enabled: bool,
    pub base_url: String,
    pub username: String,
    pub remote_path: String,
    pub allow_insecure: bool,
    pub https: bool,
    pub has_password: bool,
    pub last_synced_at: Option<u64>,
    pub last_error: Option<String>,
    pub local_revision: Option<u64>,
    pub last_sync_remote: Option<RemoteStamp>,
    /// 自动同步间隔（分钟），0 = 只手动
    pub auto_minutes: u32,
    /// 自动同步因冲突暂停中
    pub auto_paused: bool,
}

#[derive(Serialize)]
pub struct SyncOutcome {
    /// `uploaded` / `downloaded` / `up_to_date` / `conflict`
    pub action: String,
    pub reason: String,
    pub remote_revision: Option<u64>,
    pub remote_device: Option<String>,
    pub at: u64,
}

#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Direction {
    Auto,
    Upload,
    Download,
}

fn save_password(data_dir: &Path, password: &str) -> Result<(), String> {
    let (_, secret) = cfg_paths(data_dir);
    if password.is_empty() {
        let _ = std::fs::remove_file(&secret);
        return Ok(());
    }
    let cipher = dpapi_protect(password.as_bytes())?;
    if let Some(dir) = secret.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&secret, &cipher).map_err(|e| e.to_string())?;
    // DPAPI 已经绑定用户，这里再降一层：去掉从父目录继承的权限，挡住同机其他用户误读密文。
    // 用 spawn 而不是 output：icacls 是锦上添花，启动它要几十到几百毫秒，
    // 让它在前台等会白白拖慢保存（实测界面会卡在「保存中」好两秒）。
    #[cfg(windows)]
    {
        let user = std::env::var("USERNAME").unwrap_or_else(|_| "*S-1-1-0".into());
        let _ = std::process::Command::new("icacls")
            .arg(&secret)
            .args(["/inheritance:r", "/grant:r"])
            .arg(format!("{user}:F"))
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
    Ok(())
}

fn load_password(data_dir: &Path) -> Result<Option<String>, String> {
    let (_, secret) = cfg_paths(data_dir);
    if !secret.is_file() {
        return Ok(None);
    }
    let cipher = std::fs::read(&secret).map_err(|e| e.to_string())?;
    let plain = dpapi_unprotect(&cipher)?;
    String::from_utf8(plain).map(Some).map_err(|_| "保存的密码不是合法文本".to_string())
}

/// 当前内存里的文件密钥：只有解锁态才有。锁着返回 `None`，同步照常搬密文。
fn key_of(app: &AppHandle) -> Option<[u8; 32]> {
    let state = app.state::<AppState>();
    let guard = state.vault.lock().ok()?;
    guard.as_ref().and_then(|v| v.key_copy().ok())
}

// ---------------------------------------------------------------- 同步主流程

struct Prepared {
    vault_path: PathBuf,
    cfg: SyncConfig,
    dav: WebDav,
}

fn prepare(vault_path: &Path, data_dir: &Path, cfg: SyncConfig) -> Result<Prepared, String> {
    if !cfg.is_complete() {
        return Err("同步未配置完整：需要目录地址与用户名".into());
    }
    if !cfg.is_https() && !cfg.allow_insecure {
        return Err("远端地址不是 HTTPS。若这是内网自建服务，请先勾选「允许明文 HTTP」".into());
    }
    let password = load_password(data_dir)?
        .ok_or_else(|| "还没有保存 WebDAV 密码，请先在同步设置里填写".to_string())?;
    let dav = WebDav::new(&cfg.base_url, &cfg.username, &password).map_err(|e| e.to_string())?;
    Ok(Prepared { vault_path: vault_path.to_path_buf(), cfg, dav })
}

pub(crate) fn backup_local(path: &Path) {
    // 覆盖前留一手：备份失败只打日志，不阻断——但成功时用户的旧库一定能退回去
    if let Err(e) = vault_core::backup::backup_before_write(path) {
        eprintln!("同步前本地快照失败（继续）：{e}");
    }
}

/// 把远端字节落到本地：tmp + fsync + rename，和正常保存走同一套原子替换。
pub(crate) fn write_local_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let tmp = path.with_extension("vault.sync-tmp");
    {
        let mut f = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
        f.write_all(bytes).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
    }
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

/// 试着把「两边都改过」自动合成一份。返回 `None` 表示没有基线 / 解不开 / 没差异，
/// 调用方按原来的「请选方向」处理。
///
/// 三个条件必须同时成立才动手：有基线密文、当前已解锁（有密钥）、三份都能解出 v2 payload。
/// 缺一个就退回人工选择——合并错了比不合并更糟。
fn try_merge(
    p: &Prepared,
    data_dir: &Path,
    key: &[u8; 32],
) -> Result<Option<(Vec<u8>, vault_core::MergeReport)>, String> {
    let base_raw = match std::fs::read(base_path(data_dir)) {
        Ok(b) => b,
        Err(_) => return Ok(None),
    };
    let local_raw = std::fs::read(&p.vault_path).map_err(|e| e.to_string())?;
    let remote_raw = p.dav.get(&p.cfg.remote_path).map_err(|e| e.to_string())?;

    let (base, local, remote) = match (
        vault_core::payload_from_bytes(key, &base_raw),
        vault_core::payload_from_bytes(key, &local_raw),
        vault_core::payload_from_bytes(key, &remote_raw),
    ) {
        (Ok(b), Ok(l), Ok(r)) => (b, l, r),
        _ => return Ok(None),
    };

    let (merged, report) = vault_core::three_way(&base, &local, &remote);
    if !report.touched() {
        return Ok(None);
    }

    // 写回本地走 open_with_key + replace_payload：salt / 主密码 / device_id 都不变，
    // 只是内容换成合并结果，用户不需要重新设置任何东西。
    let mut vault = vault_core::Vault::open_with_key(&p.vault_path, key).map_err(|e| e.to_string())?;
    vault
        .replace_payload(merged, format!("同步合并：{}", report.summary()))
        .map_err(|e| e.to_string())?;
    drop(vault);

    let bytes = std::fs::read(&p.vault_path).map_err(|e| e.to_string())?;
    Ok(Some((bytes, report)))
}

fn run_sync(
    vault_path: PathBuf,
    data_dir: PathBuf,
    direction: Direction,
    key: Option<[u8; 32]>,
) -> Result<SyncOutcome, String> {
    let (json_path, _) = cfg_paths(&data_dir);
    let mut file = SyncFile::load(&json_path);
    let p = prepare(&vault_path, &data_dir, file.config.clone())?;

    p.dav.ensure_collection().map_err(|e| e.to_string())?;

    let remote = p.dav.stat(&p.cfg.remote_path).map_err(|e| e.to_string())?;
    let local = read_local_stamp(&p.vault_path)?;

    let action = match (direction, local.clone()) {
        // 本地还没有库：只能拉，不能推
        (Direction::Auto, None) => match remote {
            Some(_) => Action::Download,
            None => return Err("本地和远端都没有保险库，先在本机新建一个再同步".into()),
        },
        (Direction::Download, _) => Action::Download,
        (Direction::Upload, Some(_)) => Action::Upload { first_time: remote.is_none() },
        (Direction::Upload, None) => return Err("本地没有保险库文件，无法上传".into()),
        (Direction::Auto, Some(l)) => decide(&l, remote.as_ref(), file.progress.as_ref()),
    };

    let now = vault_core::now_secs();
    match action {
        Action::UpToDate => {
            // 即使无事可做也把「确认过」的时间记下来，界面上的「上次同步」才有意义
            file.last_synced_at = Some(now);
            file.last_error = None;
            if let (Some(l), Some(r)) = (local, remote) {
                file.progress = Some(SyncProgress { local: l, remote: r, at: now });
            }
            file.save(&json_path).map_err(|e| e.to_string())?;
            Ok(SyncOutcome {
                action: "up_to_date".into(),
                reason: "两边都没有变化".into(),
                remote_revision: None,
                remote_device: None,
                at: now,
            })
        }
        Action::Upload { first_time } => {
            // 覆盖远端之前先把远端那一份存进 history/：PUT 是整文件覆盖，
            // 不做这一步，被覆盖的那一版（可能正是另一台机器上没同步过的最新改动）就永久消失了。
            // 留底失败就中止：宁可这次不推，也不能无备份地盖掉远端。
            if !first_time {
                let current = p.dav.get(&p.cfg.remote_path).map_err(|e| {
                    format!("上传前读取远端失败，为免覆盖远端上一版，已中止：{e}")
                })?;
                match vault_core::backup::store_remote_snapshot(&p.vault_path, &current) {
                    Ok(name) => eprintln!("远端版本已留底：history/{name}"),
                    Err(e) => return Err(format!("远端版本留底失败，已中止上传：{e}")),
                }
            }
            let bytes = std::fs::read(&p.vault_path).map_err(|e| e.to_string())?;
            let stamp = p.dav.put(&p.cfg.remote_path, &bytes).map_err(|e| e.to_string())?;
            let local_stamp = read_local_stamp(&p.vault_path)?
                .ok_or_else(|| "上传后读不到本地文件".to_string())?;
            file.progress = Some(SyncProgress { local: local_stamp, remote: stamp, at: now });
            file.last_synced_at = Some(now);
            file.last_error = None;
            file.save(&json_path).map_err(|e| e.to_string())?;
            // 基线：下次撞上「两边都改过」时，靠它才知道哪些字段是各自改的
            save_base(&data_dir, &bytes);
            Ok(SyncOutcome {
                action: "uploaded".into(),
                reason: if first_time { "远端原本没有保险库，已上传".into() } else { "本地有改动，已上传".into() },
                remote_revision: None,
                remote_device: None,
                at: now,
            })
        }
        Action::Download => {
            let bytes = p.dav.get(&p.cfg.remote_path).map_err(|e| e.to_string())?;
            let incoming = stamp_of_bytes(&bytes)?;
            backup_local(&p.vault_path);
            write_local_atomic(&p.vault_path, &bytes)?;
            let after = p.dav.stat(&p.cfg.remote_path).map_err(|e| e.to_string())?;
            if let Some(r) = after.clone() {
                file.progress = Some(SyncProgress { local: incoming.clone(), remote: r, at: now });
            }
            file.last_synced_at = Some(now);
            file.last_error = None;
            file.save(&json_path).map_err(|e| e.to_string())?;
            // 基线跟着换成刚下载的这一份
            save_base(&data_dir, &bytes);
            Ok(SyncOutcome {
                action: "downloaded".into(),
                reason: "远端有更新的版本，已下载（旧库留在历史版本里）".into(),
                remote_revision: Some(incoming.revision),
                remote_device: Some(incoming.device_id),
                at: now,
            })
        }
        Action::Conflict { kind } => {
            // 「两边都改过」且已解锁、有基线 → 先试自动合并。
            // FirstLink 不试：那时候根本没有共同祖先，合出来的东西没有依据。
            if matches!(kind, ConflictKind::BothChanged) {
                if let Some(key) = key {
                    match try_merge(&p, &data_dir, &key) {
                        Ok(Some((bytes, report))) => {
                            let stamp = p
                                .dav
                                .put(&p.cfg.remote_path, &bytes)
                                .map_err(|e| e.to_string())?;
                            let local_stamp = read_local_stamp(&p.vault_path)?
                                .ok_or_else(|| "合并后读不到本地文件".to_string())?;
                            file.progress = Some(SyncProgress {
                                local: local_stamp,
                                remote: stamp,
                                at: now,
                            });
                            file.last_synced_at = Some(now);
                            file.last_error = None;
                            file.save(&json_path).map_err(|e| e.to_string())?;
                            save_base(&data_dir, &bytes);
                            return Ok(SyncOutcome {
                                action: "merged".into(),
                                reason: format!("两边都改过，已自动合并：{}", report.summary()),
                                remote_revision: None,
                                remote_device: None,
                                at: now,
                            });
                        }
                        // 没有基线 / 解不开 / 合并后没有差异 → 退回人工选择
                        Ok(None) => {}
                        Err(e) => eprintln!("自动合并失败，退回人工选择：{e}"),
                    }
                }
            }
            let reason = match kind {
                ConflictKind::FirstLink => {
                    "远端已经有保险库，本地从未同步过。请选择以哪一边为准——这一步不会自动决定".to_string()
                }
                ConflictKind::BothChanged => {
                    "上次同步之后本地和远端都改过。直接覆盖任何一边都会丢数据，请先选方向".to_string()
                }
            };
            // 冲突不算错误，但要留痕，界面能显示「上次同步中断于冲突」
            file.last_error = Some(reason.clone());
            let _ = file.save(&json_path);
            Ok(SyncOutcome {
                action: "conflict".into(),
                reason,
                remote_revision: None,
                remote_device: None,
                at: now,
            })
        }
    }
}

/// 下载覆盖后，内存里那个 Vault 必须丢掉，并且不能让界面继续拿着旧数据。
fn reset_in_memory(app: &AppHandle, outcome: &SyncOutcome) {
    // 下载覆盖和自动合并都会把磁盘上的文件换成新内容：内存里那个 Vault 的密钥
    // 还对应旧文件，留着只会写回一个和新文件无关的库
    if outcome.action != "downloaded" && outcome.action != "merged" {
        return;
    }
    let state = app.state::<AppState>();
    if let Ok(mut g) = state.vault.lock() {
        *g = None;
    }
    // 前端收到这个事件要回到解锁界面：新文件用的是新 salt，旧密钥已经对不上了
    let _ = app.emit("vault-replaced", outcome.at);
}

// ---------------------------------------------------------------- 命令

fn status_of(vault_path: &Path, data_dir: &Path) -> SyncStatus {
    let (json_path, secret) = cfg_paths(data_dir);
    let file = SyncFile::load(&json_path);
    let cfg = file.config;
    let local_revision = read_local_stamp(vault_path).ok().flatten().map(|s| s.revision);
    SyncStatus {
        configured: cfg.is_complete(),
        enabled: cfg.enabled,
        base_url: cfg.base_url.clone(),
        username: cfg.username.clone(),
        remote_path: cfg.remote_path.clone(),
        allow_insecure: cfg.allow_insecure,
        https: cfg.is_https(),
        has_password: secret.is_file(),
        last_synced_at: file.last_synced_at,
        last_error: file.last_error,
        local_revision,
        last_sync_remote: file.progress.map(|p| p.remote),
        auto_minutes: cfg.auto_minutes,
        auto_paused: cfg.auto_paused,
    }
}

#[tauri::command]
pub fn sync_status(app: AppHandle) -> Result<SyncStatus, String> {
    let state = app.state::<AppState>();
    Ok(status_of(&state.vault_path, &state.data_dir))
}

#[derive(Deserialize)]
pub struct SaveSyncConfig {
    pub base_url: String,
    pub username: String,
    pub remote_path: String,
    pub allow_insecure: bool,
    pub enabled: bool,
    /// `None` 表示沿用已保存的密码；`Some("")` 表示清除密码
    pub password: Option<String>,
}

#[tauri::command]
pub fn sync_save_config(app: AppHandle, config: SaveSyncConfig) -> Result<SyncStatus, String> {
    let state = app.state::<AppState>();
    let (json_path, _) = cfg_paths(&state.data_dir);

    let base = config.base_url.trim();
    if !base.is_empty() {
        let lower = base.to_ascii_lowercase();
        if !(lower.starts_with("http://") || lower.starts_with("https://")) {
            return Err("目录地址必须以 https:// 或 http:// 开头".into());
        }
        if lower.starts_with("http://") && !config.allow_insecure {
            return Err("http 地址需要显式允许明文传输".into());
        }
    }

    let mut file = SyncFile::load(&json_path);
    // 自动同步的两个开关不在保存表单里（表单只管地址/账号/密码），这里原样带过去，
    // 否则「修改配置」会把用户设过的自动同步悄悄关掉。
    let keep_auto_minutes = file.config.auto_minutes;
    let keep_auto_paused = file.config.auto_paused;
    file.config = SyncConfig {
        enabled: config.enabled,
        base_url: base.to_string(),
        username: config.username.trim().to_string(),
        remote_path: if config.remote_path.trim().is_empty() {
            vault_sync::state::DEFAULT_REMOTE_PATH.to_string()
        } else {
            config.remote_path.trim().to_string()
        },
        allow_insecure: config.allow_insecure,
        auto_minutes: keep_auto_minutes,
        auto_paused: keep_auto_paused,
    };
    // 换了地址或账号，上次的进度就作废了：拿旧进度去判断新远端会得出荒谬的结论
    if file.progress.is_some() {
        file.progress = None;
    }
    file.last_error = None;
    file.save(&json_path).map_err(|e| e.to_string())?;

    if let Some(pw) = config.password {
        save_password(&state.data_dir, &pw)?;
    }
    Ok(status_of(&state.vault_path, &state.data_dir))
}

#[tauri::command]
pub async fn sync_test(app: AppHandle, config: SaveSyncConfig) -> Result<String, String> {
    let state = app.state::<AppState>();
    let data_dir = state.data_dir.clone();
    // 测试用这条配置里的密码；没填就退回已保存的那个
    let password = match config.password.as_deref() {
        Some(p) if !p.is_empty() => p.to_string(),
        _ => load_password(&data_dir)?
            .ok_or_else(|| "还没有密码，无法测试连接".to_string())?,
    };
    let base = config.base_url.clone();
    let user = config.username.clone();

    let result = tauri::async_runtime::spawn_blocking(move || {
        let dav = WebDav::new(&base, &user, &password)?;
        dav.probe()
    })
    .await
    .map_err(|e| e.to_string())?;

    match result {
        Ok(()) => Ok("连接成功".into()),
        Err(e) => Err(e.to_string()),
    }
}

#[tauri::command]
pub async fn sync_now(app: AppHandle, direction: Option<Direction>) -> Result<SyncOutcome, String> {
    if SYNCING.swap(true, Ordering::SeqCst) {
        return Err("上一次同步还没完成".into());
    }
    let state = app.state::<AppState>();
    let vault_path = state.vault_path.clone();
    let data_dir = state.data_dir.clone();
    let dir = direction.unwrap_or(Direction::Auto);

    // 合并要用密钥；锁着就传 None，走原来的「请选方向」路径
    let key = key_of(&app);
    let joined =
        tauri::async_runtime::spawn_blocking(move || run_sync(vault_path, data_dir, dir, key)).await;
    SYNCING.store(false, Ordering::SeqCst);
    let outcome = joined.map_err(|e| e.to_string())??;

    // 用户手动跑了一次：冲突暂停可以解除，下一次定时任务照常
    if outcome.action != "conflict" {
        let (json_path, _) = cfg_paths(&app.state::<AppState>().data_dir);
        let mut f = SyncFile::load(&json_path);
        if f.config.auto_paused {
            f.config.auto_paused = false;
            let _ = f.save(&json_path);
        }
    }

    reset_in_memory(&app, &outcome);
    Ok(outcome)
}

#[tauri::command]
pub fn sync_disconnect(app: AppHandle) -> Result<SyncStatus, String> {
    let state = app.state::<AppState>();
    let (json_path, secret) = cfg_paths(&state.data_dir);
    let _ = std::fs::remove_file(&secret);
    let _ = std::fs::remove_file(&json_path);
    Ok(status_of(&state.vault_path, &state.data_dir))
}

/// 允许的自动同步间隔。只给固定几档，避免用户填一个 1 分钟让后台不停打服务端。
pub const AUTO_MINUTES_CHOICES: [u32; 4] = [0, 15, 30, 60];

/// 设置自动同步间隔（0 = 只手动）。改这一项同时解除「冲突暂停」——
/// 用户主动动了这个开关，就是想让它再跑一次。
#[tauri::command]
pub fn sync_set_auto(app: AppHandle, minutes: u32) -> Result<SyncStatus, String> {
    if !AUTO_MINUTES_CHOICES.contains(&minutes) {
        return Err(format!("自动同步间隔只能是 {AUTO_MINUTES_CHOICES:?} 分钟其中之一"));
    }
    let state = app.state::<AppState>();
    let (json_path, _) = cfg_paths(&state.data_dir);
    let mut file = SyncFile::load(&json_path);
    file.config.auto_minutes = minutes;
    file.config.auto_paused = false;
    file.save(&json_path).map_err(|e| e.to_string())?;
    Ok(status_of(&state.vault_path, &state.data_dir))
}

// ---------------------------------------------------------------- 自动同步

/// 后台定时器：每 30 秒看一眼是否到点，到点就按「自动」方向跑一次。
///
/// 几条刻意的限制：
/// - 只在配置完整、`enabled`、`auto_minutes > 0` 且没被冲突暂停时才跑；
/// - 与手动同步共用 `SYNCING` 互斥，不会两个线程同时改文件；
/// - 锁着也能跑：同步只搬密文，不需要密钥。下载覆盖后会发 `vault-replaced`，
///   界面回到解锁屏（内存里那把旧密钥已经不匹配新文件了）；
/// - 撞上冲突就暂停并通知，不反复重试——那是必须由人来选的事。
pub fn start_auto_sync(app: AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_secs(30));
        let state = app.state::<AppState>();
        let vault_path = state.vault_path.clone();
        let data_dir = state.data_dir.clone();
        drop(state);

        let (json_path, _) = cfg_paths(&data_dir);
        let file = SyncFile::load(&json_path);
        if !file.config.enabled || !file.config.is_complete() {
            continue;
        }
        if file.config.auto_minutes == 0 || file.config.auto_paused {
            continue;
        }
        let interval = u64::from(file.config.auto_minutes) * 60;
        let now = vault_core::now_secs();
        if let Some(last) = file.last_synced_at {
            // 用 saturating：机器时间往前跳过（改系统时间）时不要算出巨大的负值
            if now.saturating_sub(last) < interval {
                continue;
            }
        }
        if SYNCING.swap(true, Ordering::SeqCst) {
            continue;
        }
        let result = run_sync(vault_path, data_dir, Direction::Auto, key_of(&app));
        SYNCING.store(false, Ordering::SeqCst);

        match result {
            Ok(outcome) if outcome.action == "conflict" => {
                let mut f = SyncFile::load(&json_path);
                f.config.auto_paused = true;
                let _ = f.save(&json_path);
                let _ = app.emit("sync-attention", &outcome.reason);
            }
            Ok(outcome) => {
                reset_in_memory(&app, &outcome);
                let _ = app.emit("sync-auto-done", &outcome);
            }
            Err(e) => {
                // 网络抖动这类失败不暂停：下一个周期再试。错误留在文件里给界面看。
                let mut f = SyncFile::load(&json_path);
                f.last_error = Some(e.clone());
                let _ = f.save(&json_path);
                let _ = app.emit("sync-auto-failed", e);
            }
        }
    });
}
