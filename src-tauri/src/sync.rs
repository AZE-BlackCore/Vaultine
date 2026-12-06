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

use crate::AppState;

/// 同一时刻只允许一个同步在跑：两个同步线程互相覆盖，最后写谁赢全看调度。
static SYNCING: AtomicBool = AtomicBool::new(false);

fn cfg_paths(data_dir: &Path) -> (PathBuf, PathBuf) {
    let dir = data_dir.join("sync");
    (dir.join("sync.json"), dir.join("sync.secret"))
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
pub enum Direction {
    Auto,
    Upload,
    Download,
}

// ---------------------------------------------------------------- DPAPI

#[cfg(windows)]
fn dpapi_protect(plain: &[u8]) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };
    unsafe {
        let mut input = CRYPT_INTEGER_BLOB {
            cbData: plain.len() as u32,
            pbData: plain.as_ptr() as *mut u8,
        };
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        let ok = CryptProtectData(
            &mut input,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        );
        if ok == 0 {
            return Err(format!("DPAPI 加密失败：{}", std::io::Error::last_os_error()));
        }
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData as *mut core::ffi::c_void);
        Ok(bytes)
    }
}

#[cfg(windows)]
fn dpapi_unprotect(cipher: &[u8]) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };
    unsafe {
        let mut input = CRYPT_INTEGER_BLOB {
            cbData: cipher.len() as u32,
            pbData: cipher.as_ptr() as *mut u8,
        };
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        let ok = CryptUnprotectData(
            &mut input,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        );
        if ok == 0 {
            return Err("DPAPI 解密失败（换过 Windows 账号或配置文件被拷到别的机器）".into());
        }
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData as *mut core::ffi::c_void);
        Ok(bytes)
    }
}

#[cfg(not(windows))]
fn dpapi_protect(_plain: &[u8]) -> Result<Vec<u8>, String> {
    Err("当前平台不支持 DPAPI".into())
}

#[cfg(not(windows))]
fn dpapi_unprotect(_cipher: &[u8]) -> Result<Vec<u8>, String> {
    Err("当前平台不支持 DPAPI".into())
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

fn backup_local(path: &Path) {
    // 覆盖前留一手：备份失败只打日志，不阻断——但成功时用户的旧库一定能退回去
    if let Err(e) = vault_core::backup::backup_before_write(path) {
        eprintln!("同步前本地快照失败（继续）：{e}");
    }
}

/// 把远端字节落到本地：tmp + fsync + rename，和正常保存走同一套原子替换。
fn write_local_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let tmp = path.with_extension("vault.sync-tmp");
    {
        let mut f = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
        f.write_all(bytes).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
    }
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

fn run_sync(vault_path: PathBuf, data_dir: PathBuf, direction: Direction) -> Result<SyncOutcome, String> {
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
            let bytes = std::fs::read(&p.vault_path).map_err(|e| e.to_string())?;
            let stamp = p.dav.put(&p.cfg.remote_path, &bytes).map_err(|e| e.to_string())?;
            let local_stamp = read_local_stamp(&p.vault_path)?
                .ok_or_else(|| "上传后读不到本地文件".to_string())?;
            file.progress = Some(SyncProgress { local: local_stamp, remote: stamp, at: now });
            file.last_synced_at = Some(now);
            file.last_error = None;
            file.save(&json_path).map_err(|e| e.to_string())?;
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
            Ok(SyncOutcome {
                action: "downloaded".into(),
                reason: "远端有更新的版本，已下载（旧库留在历史版本里）".into(),
                remote_revision: Some(incoming.revision),
                remote_device: Some(incoming.device_id),
                at: now,
            })
        }
        Action::Conflict { kind } => {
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
    if outcome.action != "downloaded" {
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

    let joined = tauri::async_runtime::spawn_blocking(move || run_sync(vault_path, data_dir, dir)).await;
    SYNCING.store(false, Ordering::SeqCst);
    let outcome = joined.map_err(|e| e.to_string())??;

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