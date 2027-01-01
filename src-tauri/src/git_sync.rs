//! Git 版本同步的命令层：后台调用系统 `git`，把加密 `.vault` 提交到 GitCode / GitHub 私有仓库。
//!
//! 和 WebDAV 同步（`sync.rs`）同一套口径：
//! - 只搬密文，锁着也能同步；
//! - 令牌走 Windows DPAPI（`sync/git.secret`），不写 `.git/config`，不经 IPC 回传；
//! - 下载 / 恢复旧版覆盖本地前先留 history 备份，再原子写；
//! - 覆盖后丢掉内存里的 `Vault` 并发 `vault-replaced`，界面回到解锁屏。
//!
//! `git` 提交历史就是版本历史：每次上传、每次恢复都产生一个提交。
//! 手动同步（上传 / 恢复）时还会在仓库根目录一并维护 `README.md` 与 `CHANGELOG.md`（更新记录），
//! 两份文件只写受控字段并做脱敏（见 `vault_sync::repo_docs`），与 `.vault` 落在同一个提交里。

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, Manager};
use vault_sync::git::{DEFAULT_BRANCH, DEFAULT_REMOTE_PATH, MAX_HISTORY};
use vault_sync::repo_docs::MAX_DOC_ENTRIES;
use vault_sync::{
    blob_hash, decide_git, mask_device, render_changelog, render_readme, validate_branch,
    validate_remote_path, validate_repo_url, DocAction, DocEntry, Git, GitAction, GitCommit,
    GitProvider, CHANGELOG_PATH, README_PATH,
};

use crate::dpapi::{dpapi_protect, dpapi_unprotect};
use crate::sync::{backup_local, write_local_atomic, Direction, SYNCING};
use crate::AppState;

fn cfg_paths(data_dir: &Path) -> (PathBuf, PathBuf) {
    let dir = data_dir.join("sync");
    (dir.join("git.json"), dir.join("git.secret"))
}

/// 本地镜像仓库：只放密文与提交元数据，删掉可重建。
fn repo_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("git").join("repo")
}

#[derive(Serialize, Deserialize, Clone)]
struct GitConfig {
    #[serde(default = "default_true")]
    enabled: bool,
    #[serde(default)]
    repo_url: String,
    #[serde(default = "default_branch")]
    branch: String,
    #[serde(default = "default_remote_path")]
    remote_path: String,
}

fn default_true() -> bool {
    true
}
fn default_branch() -> String {
    DEFAULT_BRANCH.to_string()
}
fn default_remote_path() -> String {
    DEFAULT_REMOTE_PATH.to_string()
}

impl Default for GitConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            repo_url: String::new(),
            branch: default_branch(),
            remote_path: default_remote_path(),
        }
    }
}

impl GitConfig {
    fn is_complete(&self) -> bool {
        !self.repo_url.trim().is_empty()
            && validate_repo_url(&self.repo_url).is_ok()
            && validate_branch(&self.branch).is_ok()
            && validate_remote_path(&self.remote_path).is_ok()
    }
}

#[derive(Serialize, Deserialize, Clone, Default)]
struct GitFile {
    #[serde(default)]
    config: GitConfig,
    #[serde(default)]
    last_blob: Option<String>,
    #[serde(default)]
    last_commit: Option<String>,
    #[serde(default)]
    last_synced_at: Option<u64>,
    #[serde(default)]
    last_error: Option<String>,
}

impl GitFile {
    fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }
    fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| e.to_string())
    }
}

fn save_token(data_dir: &Path, token: &str) -> Result<(), String> {
    let (_, secret) = cfg_paths(data_dir);
    if token.is_empty() {
        let _ = std::fs::remove_file(&secret);
        return Ok(());
    }
    let cipher = dpapi_protect(token.as_bytes())?;
    if let Some(dir) = secret.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&secret, &cipher).map_err(|e| e.to_string())?;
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

fn load_token(data_dir: &Path) -> Result<Option<String>, String> {
    let (_, secret) = cfg_paths(data_dir);
    if !secret.is_file() {
        return Ok(None);
    }
    let cipher = std::fs::read(&secret).map_err(|e| e.to_string())?;
    let plain = dpapi_unprotect(&cipher)?;
    String::from_utf8(plain).map(Some).map_err(|_| "保存的令牌不是合法文本".to_string())
}

fn git_available() -> bool {
    let mut c = std::process::Command::new("git");
    c.arg("--version")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c.status().map(|s| s.success()).unwrap_or(false)
}

// ---------------------------------------------------------------- 返回给前端的结构

#[derive(Serialize)]
pub struct GitSyncStatus {
    pub configured: bool,
    pub enabled: bool,
    pub repo_url: String,
    /// 目标平台：`github` / `gitcode`（由仓库地址主机名决定）
    pub provider: String,
    pub branch: String,
    pub remote_path: String,
    pub has_token: bool,
    pub git_available: bool,
    pub last_synced_at: Option<u64>,
    pub last_error: Option<String>,
    pub last_commit: Option<String>,
    pub local_revision: Option<u64>,
}

#[derive(Serialize)]
pub struct GitSyncOutcome {
    /// `uploaded` / `downloaded` / `up_to_date` / `conflict` / `restored`
    pub action: String,
    pub reason: String,
    pub commit: Option<String>,
    pub remote_revision: Option<u64>,
    pub remote_device: Option<String>,
    pub at: u64,
}

#[derive(Deserialize)]
pub struct SaveGitConfig {
    pub enabled: bool,
    pub repo_url: String,
    pub branch: String,
    pub remote_path: String,
    /// `None` 表示沿用已保存的令牌；`Some("")` 表示清除
    pub token: Option<String>,
}

fn status_of(vault_path: &Path, data_dir: &Path) -> GitSyncStatus {
    let (json_path, secret) = cfg_paths(data_dir);
    let file = GitFile::load(&json_path);
    let cfg = file.config;
    let local_revision = vault_core::read_header(vault_path).ok().map(|h| h.revision);
    GitSyncStatus {
        configured: cfg.is_complete(),
        enabled: cfg.enabled,
        provider: GitProvider::from_url(&cfg.repo_url).slug().to_string(),
        repo_url: cfg.repo_url,
        branch: cfg.branch,
        remote_path: cfg.remote_path,
        has_token: secret.is_file(),
        git_available: git_available(),
        last_synced_at: file.last_synced_at,
        last_error: file.last_error,
        last_commit: file.last_commit,
        local_revision,
    }
}

// ---------------------------------------------------------------- 同步主流程

struct Prepared {
    git: Git,
}

fn prepare(data_dir: &Path, file: &GitFile) -> Result<Prepared, String> {
    let cfg = file.config.clone();
    if !cfg.is_complete() {
        return Err("Git 同步未配置完整：需要仓库地址与分支".into());
    }
    let token = load_token(data_dir)?
        .ok_or_else(|| "还没有保存访问令牌，请先在 Git 同步设置里填写".to_string())?;
    let git = Git::new(
        &repo_dir(data_dir),
        &cfg.repo_url,
        &cfg.branch,
        &cfg.remote_path,
        &token,
    )?;
    Ok(Prepared { git })
}

fn header_of(bytes: &[u8]) -> Option<vault_core::Header> {
    vault_core::read_header_bytes(bytes).ok()
}

fn commit_message(bytes: &[u8], verb: &str) -> String {
    match header_of(bytes) {
        // 提交说明同样只写掩码后的设备标识：完整设备 UUID 不再进入仓库提交历史
        Some(h) if !h.device_id.is_empty() => {
            format!("vault: {verb} rev {} · {}", h.revision, mask_device(&h.device_id))
        }
        Some(h) => format!("vault: {verb} rev {}", h.revision),
        None => format!("vault: {verb}"),
    }
}

/// 把历史提交说明归类成受控的动作标签（不直接搬运原始说明文本）。
fn history_action(subject: &str) -> DocAction {
    let s = subject.trim();
    match s.strip_prefix("vault: restore") {
        Some(rest) => DocAction::Restore {
            from: rest.split_whitespace().next().unwrap_or("").to_string(),
        },
        None => DocAction::Update,
    }
}

/// 生成要随 `.vault` 一起提交的仓库文档：`README.md` 与 `CHANGELOG.md`（更新记录）。
///
/// 只取受控字段（版本号、UTC 时间、字节数、动作、短哈希、掩码设备标识）；
/// 旧提交的原始说明不会写进文档，避免把其中可能存在的完整设备标识带过去。
fn build_repo_docs(
    git: &Git,
    branch: &str,
    remote_path: &str,
    bytes: &[u8],
    action: DocAction,
    now: u64,
) -> (String, String) {
    let header = header_of(bytes);
    let mut entries = vec![DocEntry {
        short: None,
        time: now,
        revision: header.as_ref().map(|h| h.revision),
        device_id: header.as_ref().map(|h| h.device_id.clone()).unwrap_or_default(),
        bytes: bytes.len() as u64,
        action,
    }];

    if let Ok(list) = git.log(MAX_DOC_ENTRIES.saturating_sub(1)) {
        for c in list {
            let blob = git.file_at(&c.hash).ok().flatten();
            let h = blob.as_deref().and_then(header_of);
            entries.push(DocEntry {
                short: Some(c.hash.clone()),
                time: c.time,
                revision: h.as_ref().map(|h| h.revision),
                device_id: h.as_ref().map(|h| h.device_id.clone()).unwrap_or_default(),
                bytes: if c.size > 0 { c.size } else { blob.map(|b| b.len() as u64).unwrap_or(0) },
                action: history_action(&c.subject),
            });
        }
    }

    let readme = render_readme(branch, remote_path, &entries[0]);
    let changelog = render_changelog(&entries);
    (readme, changelog)
}

fn doc_files(readme: String, changelog: String) -> Vec<(String, Vec<u8>)> {
    vec![
        (README_PATH.to_string(), readme.into_bytes()),
        (CHANGELOG_PATH.to_string(), changelog.into_bytes()),
    ]
}

fn run_sync_git(
    vault_path: PathBuf,
    data_dir: PathBuf,
    direction: Direction,
) -> Result<GitSyncOutcome, String> {
    let (json_path, _) = cfg_paths(&data_dir);
    let mut file = GitFile::load(&json_path);
    let p = prepare(&data_dir, &file)?;

    let remote_head = p.git.fetch()?;
    let remote_bytes = match remote_head.as_deref() {
        Some(h) => p.git.file_at(h)?,
        None => None,
    };
    let remote_blob = remote_bytes.as_deref().map(blob_hash);

    let local_bytes = std::fs::read(&vault_path).ok().filter(|b| !b.is_empty());
    let local_exists = local_bytes.is_some();
    let local_blob = local_bytes.as_deref().map(blob_hash);

    let action = match direction {
        Direction::Auto => decide_git(
            local_exists,
            local_blob.as_deref(),
            remote_blob.as_deref(),
            file.last_blob.as_deref(),
        )?,
        Direction::Download => {
            if remote_bytes.is_none() {
                return Err("仓库里还没有保险库文件，无法下载".into());
            }
            GitAction::Download
        }
        Direction::Upload => {
            if !local_exists {
                return Err("本地没有保险库文件，无法上传".into());
            }
            GitAction::Upload { first_time: remote_bytes.is_none() }
        }
    };

    let now = vault_core::now_secs();
    match action {
        GitAction::UpToDate => {
            file.last_synced_at = Some(now);
            file.last_error = None;
            file.last_blob = local_blob;
            file.save(&json_path).map_err(|e| e.to_string())?;
            Ok(GitSyncOutcome {
                action: "up_to_date".into(),
                reason: "本地与仓库里的保险库没有变化".into(),
                commit: remote_head,
                remote_revision: None,
                remote_device: None,
                at: now,
            })
        }
        GitAction::Upload { first_time } => {
            let bytes = local_bytes.ok_or_else(|| "本地没有保险库文件，无法上传".to_string())?;
            let msg = commit_message(&bytes, "update");
            // 手动同步：连同脱敏后的 README.md 与更新记录一起提交（同一个提交，不额外多出版本）
            let action = if first_time { DocAction::Initial } else { DocAction::Update };
            let (readme, changelog) = build_repo_docs(
                &p.git,
                &file.config.branch,
                &file.config.remote_path,
                &bytes,
                action,
                now,
            );
            let commit = p.git.commit_and_push_with_files(
                &bytes,
                &doc_files(readme, changelog),
                &msg,
                remote_head.as_deref(),
            )?;
            file.last_blob = Some(blob_hash(&bytes));
            file.last_commit = Some(commit.clone());
            file.last_synced_at = Some(now);
            file.last_error = None;
            file.save(&json_path).map_err(|e| e.to_string())?;
            let h = header_of(&bytes);
            Ok(GitSyncOutcome {
                action: "uploaded".into(),
                reason: if first_time {
                    "仓库原本没有保险库，已上传并生成第一个版本（README.md 与更新记录已一并生成）".into()
                } else {
                    "本地有改动，已上传并生成新版本（README.md 与更新记录已同步更新）".into()
                },
                commit: Some(commit),
                remote_revision: h.as_ref().map(|h| h.revision),
                remote_device: h.as_ref().map(|h| h.device_id.clone()),
                at: now,
            })
        }
        GitAction::Download => {
            let bytes = remote_bytes.ok_or_else(|| "仓库里还没有保险库文件，无法下载".to_string())?;
            let h = header_of(&bytes);
            backup_local(&vault_path);
            write_local_atomic(&vault_path, &bytes)?;
            file.last_blob = Some(blob_hash(&bytes));
            file.last_commit = remote_head.clone();
            file.last_synced_at = Some(now);
            file.last_error = None;
            file.save(&json_path).map_err(|e| e.to_string())?;
            Ok(GitSyncOutcome {
                action: "downloaded".into(),
                reason: "仓库里有更新的版本，已下载（旧库留在历史版本里）".into(),
                commit: remote_head,
                remote_revision: h.as_ref().map(|h| h.revision),
                remote_device: h.as_ref().map(|h| h.device_id.clone()),
                at: now,
            })
        }
        GitAction::Conflict => {
            let reason = if file.last_blob.is_none() {
                "仓库里已经有保险库，本地从未连过这个仓库。请选择以哪一边为准——这一步不会自动决定".to_string()
            } else {
                "上次同步之后本地和仓库里都改过。直接覆盖任何一边都会丢数据，请先选方向".to_string()
            };
            file.last_error = Some(reason.clone());
            let _ = file.save(&json_path);
            Ok(GitSyncOutcome {
                action: "conflict".into(),
                reason,
                commit: remote_head,
                remote_revision: None,
                remote_device: None,
                at: now,
            })
        }
    }
}

/// 下载 / 恢复会替换磁盘上的库文件：丢掉内存里的 Vault，通知前端回到解锁屏。
fn reset_in_memory(app: &AppHandle, action: &str, at: u64) {
    if action != "downloaded" && action != "restored" {
        return;
    }
    let state = app.state::<AppState>();
    if let Ok(mut g) = state.vault.lock() {
        *g = None;
    }
    let _ = app.emit("vault-replaced", at);
}

// ---------------------------------------------------------------- 命令

#[tauri::command]
pub fn git_sync_status(app: AppHandle) -> Result<GitSyncStatus, String> {
    let state = app.state::<AppState>();
    Ok(status_of(&state.vault_path, &state.data_dir))
}

#[tauri::command]
pub fn git_sync_save_config(app: AppHandle, config: SaveGitConfig) -> Result<GitSyncStatus, String> {
    let state = app.state::<AppState>();
    let (json_path, _) = cfg_paths(&state.data_dir);

    let repo_url = validate_repo_url(&config.repo_url)?;
    let branch = if config.branch.trim().is_empty() {
        DEFAULT_BRANCH.to_string()
    } else {
        validate_branch(&config.branch)?
    };
    let remote_path = if config.remote_path.trim().is_empty() {
        DEFAULT_REMOTE_PATH.to_string()
    } else {
        validate_remote_path(&config.remote_path)?
    };

    let mut file = GitFile::load(&json_path);
    let changed_target = file.config.repo_url != repo_url
        || file.config.branch != branch
        || file.config.remote_path != remote_path;
    file.config = GitConfig {
        enabled: config.enabled,
        repo_url,
        branch,
        remote_path,
    };
    // 换了仓库 / 分支 / 路径，上次同步的基线就作废了
    if changed_target {
        file.last_blob = None;
        file.last_commit = None;
        file.last_error = None;
    }
    file.save(&json_path).map_err(|e| e.to_string())?;

    if let Some(tok) = config.token {
        save_token(&state.data_dir, &tok)?;
    }
    Ok(status_of(&state.vault_path, &state.data_dir))
}

#[tauri::command]
pub async fn git_sync_test(app: AppHandle, config: SaveGitConfig) -> Result<String, String> {
    let state = app.state::<AppState>();
    let data_dir = state.data_dir.clone();
    let token = match config.token.as_deref() {
        Some(t) if !t.trim().is_empty() => t.trim().to_string(),
        _ => load_token(&data_dir)?.ok_or_else(|| "还没有访问令牌，无法测试连接".to_string())?,
    };
    let url = validate_repo_url(&config.repo_url)?;
    let branch = if config.branch.trim().is_empty() {
        DEFAULT_BRANCH.to_string()
    } else {
        validate_branch(&config.branch)?
    };
    let remote_path = if config.remote_path.trim().is_empty() {
        DEFAULT_REMOTE_PATH.to_string()
    } else {
        validate_remote_path(&config.remote_path)?
    };

    let result = tauri::async_runtime::spawn_blocking(move || {
        let git = Git::new(&repo_dir(&data_dir), &url, &branch, &remote_path, &token)?;
        git.probe()
    })
    .await
    .map_err(|e| e.to_string())?;

    result.map(|_| "连接成功".to_string())
}

#[tauri::command]
pub async fn git_sync_now(app: AppHandle, direction: Option<Direction>) -> Result<GitSyncOutcome, String> {
    if SYNCING.swap(true, Ordering::SeqCst) {
        return Err("上一次同步还没完成".into());
    }
    let state = app.state::<AppState>();
    let vault_path = state.vault_path.clone();
    let data_dir = state.data_dir.clone();
    let dir = direction.unwrap_or(Direction::Auto);

    let joined =
        tauri::async_runtime::spawn_blocking(move || run_sync_git(vault_path, data_dir, dir)).await;
    SYNCING.store(false, Ordering::SeqCst);

    let outcome = match joined.map_err(|e| e.to_string()).and_then(|r| r) {
        Ok(o) => o,
        Err(e) => {
            let (json_path, _) = cfg_paths(&app.state::<AppState>().data_dir);
            let mut f = GitFile::load(&json_path);
            f.last_error = Some(e.clone());
            let _ = f.save(&json_path);
            return Err(e);
        }
    };

    reset_in_memory(&app, &outcome.action, outcome.at);
    Ok(outcome)
}

#[tauri::command]
pub fn git_sync_disconnect(app: AppHandle) -> Result<GitSyncStatus, String> {
    let state = app.state::<AppState>();
    let (json_path, secret) = cfg_paths(&state.data_dir);
    let _ = std::fs::remove_file(&secret);
    let _ = std::fs::remove_file(&json_path);
    // 本地镜像里存的是密文历史副本；断开后一并清掉，不留多余拷贝
    let _ = std::fs::remove_dir_all(state.data_dir.join("git"));
    Ok(status_of(&state.vault_path, &state.data_dir))
}

#[tauri::command]
pub async fn git_sync_history(app: AppHandle, limit: Option<usize>) -> Result<Vec<GitCommit>, String> {
    if SYNCING.swap(true, Ordering::SeqCst) {
        return Err("上一次同步还没完成".into());
    }
    let state = app.state::<AppState>();
    let data_dir = state.data_dir.clone();
    let n = limit.unwrap_or(20).min(MAX_HISTORY);

    let joined = tauri::async_runtime::spawn_blocking(move || -> Result<Vec<GitCommit>, String> {
        let (json_path, _) = cfg_paths(&data_dir);
        let file = GitFile::load(&json_path);
        let p = prepare(&data_dir, &file)?;
        if p.git.fetch()?.is_none() {
            return Ok(Vec::new());
        }
        p.git.log(n)
    })
    .await;
    SYNCING.store(false, Ordering::SeqCst);
    joined.map_err(|e| e.to_string())?
}

/// 把仓库里某个历史版本的 `.vault` 恢复到本地，并作为一个新提交推回仓库。
///
/// 恢复走「新提交」而不是把远端分支指回旧提交：保留完整历史，也不会让下一次同步误判。
#[tauri::command]
pub async fn git_sync_restore(app: AppHandle, commit: String) -> Result<GitSyncOutcome, String> {
    let commit = commit.trim().to_string();
    if commit.len() < 7
        || commit.len() > 40
        || !commit.chars().all(|c| c.is_ascii_hexdigit())
    {
        return Err("版本号格式不对".into());
    }
    if SYNCING.swap(true, Ordering::SeqCst) {
        return Err("上一次同步还没完成".into());
    }
    let state = app.state::<AppState>();
    let vault_path = state.vault_path.clone();
    let data_dir = state.data_dir.clone();

    let joined = tauri::async_runtime::spawn_blocking(move || -> Result<GitSyncOutcome, String> {
        let (json_path, _) = cfg_paths(&data_dir);
        let mut file = GitFile::load(&json_path);
        let p = prepare(&data_dir, &file)?;

        let remote_head = p.git.fetch()?;
        let bytes = p
            .git
            .file_at(&commit)?
            .ok_or_else(|| "这个版本里没有保险库文件，无法恢复".to_string())?;

        backup_local(&vault_path);
        write_local_atomic(&vault_path, &bytes)?;

        let now = vault_core::now_secs();
        let short: String = commit.chars().take(7).collect();
        let msg = format!("vault: restore {}", short);
        // 恢复也产生新提交：README.md 与更新记录同步刷新，动作记为「恢复旧版本」
        let (readme, changelog) = build_repo_docs(
            &p.git,
            &file.config.branch,
            &file.config.remote_path,
            &bytes,
            DocAction::Restore { from: short.clone() },
            now,
        );
        let new_commit = p.git.commit_and_push_with_files(
            &bytes,
            &doc_files(readme, changelog),
            &msg,
            remote_head.as_deref(),
        )?;

        file.last_blob = Some(blob_hash(&bytes));
        file.last_commit = Some(new_commit.clone());
        file.last_synced_at = Some(now);
        file.last_error = None;
        file.save(&json_path).map_err(|e| e.to_string())?;

        let h = header_of(&bytes);
        Ok(GitSyncOutcome {
            action: "restored".into(),
            reason: format!("已恢复到版本 {short}，并在仓库里生成了一个新版本"),
            commit: Some(new_commit),
            remote_revision: h.as_ref().map(|h| h.revision),
            remote_device: h.as_ref().map(|h| h.device_id.clone()),
            at: now,
        })
    })
    .await;
    SYNCING.store(false, Ordering::SeqCst);

    let outcome = joined.map_err(|e| e.to_string())??;
    reset_in_memory(&app, &outcome.action, outcome.at);
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_vault_bytes(device: &str, revision: u64) -> Vec<u8> {
        let header = format!(
            r#"{{"format":"vaultine","version":2,"kdf":{{"m_cost":8192,"t_cost":1,"p":1}},"salt":"AAAA","cipher":"chacha20poly1305","device_id":"{device}","revision":{revision},"created_at":1700000000,"updated_at":1700000000,"note":""}}"#
        );
        let mut out = Vec::new();
        out.extend_from_slice(b"VLTN");
        out.push(2);
        out.extend_from_slice(&(header.len() as u32).to_le_bytes());
        out.extend_from_slice(header.as_bytes());
        out
    }

    #[test]
    fn commit_message_masks_device_id() {
        let bytes = fake_vault_bytes("3f2a9c1e-7b54-4d0a-9e6f-0123456789ab", 4);
        let msg = commit_message(&bytes, "update");
        assert_eq!(msg, "vault: update rev 4 · 3f2a****");
        assert!(!msg.contains("7b54"));
        assert!(!msg.contains("0123456789ab"));
        // 读不到头部时不带设备信息
        assert_eq!(commit_message(b"not a vault", "update"), "vault: update");
    }

    #[test]
    fn history_actions_are_classified_without_copying_text() {
        assert_eq!(history_action("vault: update rev 3 · 3f2a9c1e"), DocAction::Update);
        assert_eq!(
            history_action("vault: restore abc1234"),
            DocAction::Restore { from: "abc1234".into() }
        );
        // 任意说明（哪怕带原始设备标识、换行、Markdown）都只归类为普通更新，文本不会进入文档
        assert_eq!(history_action("update rev 4 · 3f2a9c1e-7b54-4d0a-9e6f-0123456789ab"), DocAction::Update);
        assert_eq!(history_action(""), DocAction::Update);
    }

    #[test]
    fn doc_files_use_repo_root_paths() {
        let files = doc_files("# readme".into(), "# log".into());
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].0, README_PATH);
        assert_eq!(files[1].0, CHANGELOG_PATH);
        assert_eq!(files[0].1, b"# readme".to_vec());
    }
}
