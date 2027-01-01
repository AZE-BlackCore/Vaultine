//! Git 版本同步：把加密后的 `.vault` 作为一个文件提交到 Git 仓库（GitCode / GitHub 私有仓库）。
//!
//! 设计取舍：
//! - **只调用系统 `git`**，不引 libgit2 / gitoxide：同步只用 fetch / show / commit / push 四个动作，
//!   HTTPS、分块上传、代理、证书这些都交给 git 自己处理；代价是机器上必须有 Git（界面与 README 写明）。
//! - **只传密文**：提交的是本地 `.vault` 原子节。仓库里拿到的和磁盘上一模一样，没有主密码就是随机数据。
//! - **令牌不落盘**：remote 里只存不带凭据的 https 地址；令牌由桌面端 DPAPI 单独存，
//!   每次联网调用时用 `-c http.extraHeader=...` 临时注入，不写进 `.git/config`。
//! - **一次提交就是一个版本**：上传、恢复旧版都会产生一次提交，`git log` 即版本历史。
//! - **平台差异只在认证头**：GitCode（GitLab 系）用 `oauth2:<token>`，GitHub 用 `x-access-token:<token>`，
//!   其余 git 命令完全一致。

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use sha1::{Digest, Sha1};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

pub const DEFAULT_BRANCH: &str = "main";
pub const DEFAULT_REMOTE_PATH: &str = "vault/personal.vault";
/// 版本历史一次最多列这么多条：再多列表也没人翻，反倒拖慢界面
pub const MAX_HISTORY: usize = 50;

const AUTHOR_NAME_ARG: &str = "user.name=Vaultine";
const AUTHOR_EMAIL_ARG: &str = "user.email=vaultine@users.noreply.gitcode.com";

// ---------------------------------------------------------------- 托管平台

/// 同步目标平台：决定 git over HTTPS 的 Basic 认证用户名。
///
/// 只按主机名区分，不改变仓库地址校验口径（只接受不带凭据的 https 地址）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitProvider {
    /// GitCode（GitLab 系）：用户名 `oauth2`，密码为访问令牌。
    GitCode,
    /// GitHub：用户名 `x-access-token`，密码为 Personal Access Token（经典 / 细粒度均可）。
    GitHub,
}

impl GitProvider {
    /// 按仓库地址的主机名识别：`github.com`（及其子域）→ GitHub，其余沿用 GitCode / GitLab 系口径。
    pub fn from_url(url: &str) -> Self {
        let trimmed = url.trim();
        // 主机名不区分大小写：先整体转小写再剥协议头
        let lower = trimmed.to_ascii_lowercase();
        let rest = lower
            .strip_prefix("https://")
            .or_else(|| lower.strip_prefix("http://"))
            .unwrap_or(lower.as_str());
        let host = rest
            .split(['/', ':'])
            .next()
            .unwrap_or("");
        if host == "github.com" || host.ends_with(".github.com") {
            Self::GitHub
        } else {
            Self::GitCode
        }
    }

    /// 给界面用的平台标识（小写）。
    pub fn slug(self) -> &'static str {
        match self {
            Self::GitCode => "gitcode",
            Self::GitHub => "github",
        }
    }

    /// 给人看的平台名。
    pub fn label(self) -> &'static str {
        match self {
            Self::GitCode => "GitCode",
            Self::GitHub => "GitHub",
        }
    }

    /// git over HTTPS 的 Basic 用户名。
    pub fn username(self) -> &'static str {
        match self {
            Self::GitCode => "oauth2",
            Self::GitHub => "x-access-token",
        }
    }

    /// 构造 `http.extraHeader` 的值：`AUTHORIZATION: Basic base64("<user>:<token>")`。
    ///
    /// 令牌只出现在本次进程的参数里，不写进 `.git/config`，也不拼进 URL。
    pub fn auth_header(self, token: &str) -> String {
        format!(
            "AUTHORIZATION: Basic {}",
            B64.encode(format!("{}:{}", self.username(), token))
        )
    }
}

// ---------------------------------------------------------------- 校验

/// 仓库地址：只接受不带凭据的 https 地址。令牌单独走 DPAPI，不允许塞进 URL（会落进 .git/config）。
pub fn validate_repo_url(raw: &str) -> Result<String, String> {
    let url = raw.trim();
    if url.is_empty() {
        return Err("仓库地址不能为空".into());
    }
    let lower = url.to_ascii_lowercase();
    if !lower.starts_with("https://") {
        return Err("仓库地址必须以 https:// 开头（GitCode 形如 https://gitcode.com/<用户>/<仓库>.git，GitHub 形如 https://github.com/<用户>/<仓库>.git）".into());
    }
    let rest = &url["https://".len()..];
    if rest.is_empty() || !rest.contains('/') {
        return Err("仓库地址不完整：应包含主机名与仓库路径".into());
    }
    if rest.contains('@') {
        return Err("仓库地址里不要带用户名或令牌：令牌请填在下方单独一栏".into());
    }
    if url.chars().any(char::is_whitespace) {
        return Err("仓库地址里不能有空格".into());
    }
    Ok(url.to_string())
}

pub fn validate_branch(raw: &str) -> Result<String, String> {
    let b = raw.trim();
    if b.is_empty() {
        return Err("分支名不能为空".into());
    }
    if b.len() > 80 {
        return Err("分支名太长".into());
    }
    if b.starts_with('-') || b.starts_with('/') || b.ends_with('/') || b.ends_with('.')
        || b.contains("..") || b.contains("//") || b.ends_with(".lock")
    {
        return Err("分支名不符合 Git 规则".into());
    }
    if !b.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '-' | '_' | '.')) {
        return Err("分支名只能包含字母、数字与 / - _ .".into());
    }
    Ok(b.to_string())
}

/// 仓库内路径：相对路径、正斜杠、不能跳出仓库、不能指向 `.git`。
pub fn validate_remote_path(raw: &str) -> Result<String, String> {
    let p = raw.trim().replace('\\', "/");
    let p = p.trim_start_matches('/');
    if p.is_empty() {
        return Err("仓库内文件路径不能为空".into());
    }
    if p.ends_with('/') {
        return Err("仓库内文件路径要以文件名结尾".into());
    }
    if p.contains("..") || p.contains(':') || p.starts_with(".git/") || p == ".git" {
        return Err("仓库内文件路径不合法".into());
    }
    if p.chars().any(|c| c.is_control()) {
        return Err("仓库内文件路径含控制字符".into());
    }
    Ok(p.to_string())
}

/// Git blob 哈希：`sha1("blob <len>\0" + bytes)`。用它比较本地文件与仓库里的同名文件，
/// 不用真的问 git，锁着库也能算。
pub fn blob_hash(bytes: &[u8]) -> String {
    let mut h = Sha1::new();
    h.update(format!("blob {}\0", bytes.len()).as_bytes());
    h.update(bytes);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

// ---------------------------------------------------------------- 决策

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitAction {
    UpToDate,
    Upload { first_time: bool },
    Download,
    Conflict,
}

/// 和 WebDAV 同一套判断口径，只是「远端版本」用文件 blob 哈希表示：
/// - 本地没有、仓库有 → 拉；
/// - 仓库没有 → 推（首次）；
/// - 两边一样 → 无事；
/// - 一边动过（与上次同步时的 blob 相同的一边没动）→ 拉 / 推另一边；
/// - 两边都和上次同步时不同（或从来没有同步记录）→ 冲突，交给人选方向。
pub fn decide_git(
    local_exists: bool,
    local_blob: Option<&str>,
    remote_blob: Option<&str>,
    last_blob: Option<&str>,
) -> Result<GitAction, String> {
    if !local_exists {
        return match remote_blob {
            Some(_) => Ok(GitAction::Download),
            None => Err("本地与仓库里都没有保险库：先在本机新建一个再同步".into()),
        };
    }
    let local = local_blob.ok_or_else(|| "读不到本地保险库文件".to_string())?;
    match remote_blob {
        None => Ok(GitAction::Upload { first_time: true }),
        Some(r) if r == local => Ok(GitAction::UpToDate),
        Some(r) => match last_blob {
            Some(l) if l == local => Ok(GitAction::Download),
            Some(l) if l == r => Ok(GitAction::Upload { first_time: false }),
            _ => Ok(GitAction::Conflict),
        },
    }
}

// ---------------------------------------------------------------- 历史

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct GitCommit {
    pub hash: String,
    pub short: String,
    /// 提交时间（Unix 秒）
    pub time: u64,
    pub subject: String,
    /// 该提交里 `.vault` 的字节数
    pub size: u64,
}

pub fn parse_log(output: &str) -> Vec<GitCommit> {
    output
        .lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|line| {
            let mut it = line.splitn(3, '\u{1f}');
            let hash = it.next()?.trim().to_string();
            let time = it.next()?.trim().parse::<u64>().ok()?;
            let subject = it.next().unwrap_or("").trim().to_string();
            if hash.is_empty() {
                return None;
            }
            let short = hash.chars().take(7).collect::<String>();
            Some(GitCommit { hash, short, time, subject, size: 0 })
        })
        .collect()
}

// ---------------------------------------------------------------- Git 客户端

pub struct Git {
    repo_dir: PathBuf,
    url: String,
    branch: String,
    remote_path: String,
    token: String,
    provider: GitProvider,
}

impl Git {
    pub fn new(
        repo_dir: &Path,
        url: &str,
        branch: &str,
        remote_path: &str,
        token: &str,
    ) -> Result<Self, String> {
        let url = validate_repo_url(url)?;
        let branch = validate_branch(branch)?;
        let remote_path = validate_remote_path(remote_path)?;
        if token.trim().is_empty() {
            return Err("还没有填写访问令牌".into());
        }
        let provider = GitProvider::from_url(&url);
        Ok(Self {
            repo_dir: repo_dir.to_path_buf(),
            url,
            branch,
            remote_path,
            token: token.trim().to_string(),
            provider,
        })
    }

    /// 当前同步目标平台（由仓库地址主机名决定）。
    pub fn provider(&self) -> GitProvider {
        self.provider
    }

    fn auth_header(&self) -> String {
        // GitCode / GitLab 系用 oauth2:<token>；GitHub 用 x-access-token:<token>（经典与细粒度 PAT 通用）
        self.provider.auth_header(&self.token)
    }

    fn command(&self, network: bool) -> Command {
        let mut c = Command::new("git");
        c.env("GIT_TERMINAL_PROMPT", "0")
            .env("GCM_INTERACTIVE", "never")
            .env("GIT_ASKPASS", "")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW：别每次同步都在任务栏闪一个黑框
            c.creation_flags(0x0800_0000);
        }
        c.arg("-C").arg(&self.repo_dir);
        c.args(["-c", "credential.helper="]);
        c.args(["-c", "core.autocrlf=false"]);
        c.args(["-c", "core.quotepath=false"]);
        if network {
            c.arg("-c").arg(format!("http.extraHeader={}", self.auth_header()));
        }
        c
    }

    fn run(&self, args: &[&str], network: bool) -> Result<Output, String> {
        let mut c = self.command(network);
        c.args(args);
        c.output().map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                "找不到 git 命令：请先安装 Git for Windows 并加入 PATH".to_string()
            } else {
                format!("启动 git 失败：{e}")
            }
        })
    }

    fn check(&self, args: &[&str], network: bool) -> Result<String, String> {
        let out = self.run(args, network)?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).to_string())
        } else {
            Err(self.friendly_err(&out))
        }
    }

    fn friendly_err(&self, out: &Output) -> String {
        let raw = String::from_utf8_lossy(&out.stderr).trim().to_string();
        // 兜底：任何输出里都不允许把令牌原样带回界面
        let clean = raw.replace(&self.token, "***");
        let low = clean.to_ascii_lowercase();
        if low.contains("authentication failed")
            || low.contains("could not read username")
            || low.contains("could not read password")
            || low.contains("http basic: access denied")
            || low.contains("invalid username or token")
            || low.contains("bad credentials")
            || low.contains("support for password authentication was removed")
            || low.contains("403")
            || low.contains("401")
            || low.contains("access denied")
        {
            return format!(
                "{} 认证失败：请检查访问令牌是否有效、是否勾选了仓库读写权限，以及仓库地址是否填对",
                self.provider.label()
            );
        }
        if low.contains("repository not found") || low.contains("project not found") {
            return "仓库不存在或没有权限：请确认这是私有仓库的 https 地址，且令牌属于有权限的账号".into();
        }
        if low.contains("couldn't find remote ref") || low.contains("not our ref") {
            return "远端没有这个分支".into();
        }
        if low.contains("non-fast-forward") || low.contains("fetch first") || low.contains("failed to push") {
            return "远端有更新的提交，本次推送被拒绝；请重新同步并处理冲突".into();
        }
        clean.chars().take(600).collect()
    }

    fn ensure_repo(&self) -> Result<(), String> {
        std::fs::create_dir_all(&self.repo_dir).map_err(|e| format!("创建本地仓库目录失败：{e}"))?;
        if !self.repo_dir.join(".git").is_dir() {
            self.check(&["init", "-q"], false)?;
        }
        let remotes = self.check(&["remote"], false)?;
        if remotes.lines().any(|l| l.trim() == "origin") {
            self.check(&["remote", "set-url", "origin", &self.url], false)?;
        } else {
            self.check(&["remote", "add", "origin", &self.url], false)?;
        }
        Ok(())
    }

    /// 测连接：能列出远端分支即说明地址、令牌都可用。
    pub fn probe(&self) -> Result<(), String> {
        std::fs::create_dir_all(&self.repo_dir).map_err(|e| format!("创建本地仓库目录失败：{e}"))?;
        self.check(&["ls-remote", "--heads", &self.url], true)?;
        Ok(())
    }

    /// 拉取远端分支，返回远端 HEAD 提交哈希；远端还没有这个分支时返回 `None`。
    pub fn fetch(&self) -> Result<Option<String>, String> {
        self.ensure_repo()?;
        let heads = self.check(&["ls-remote", "--heads", "origin", &self.branch], true)?;
        if heads.trim().is_empty() {
            return Ok(None);
        }
        let refspec = format!("+refs/heads/{0}:refs/remotes/origin/{0}", self.branch);
        self.check(&["fetch", "-q", "--prune", "origin", &refspec], true)?;
        let rev = self.check(
            &["rev-parse", "--verify", &format!("refs/remotes/origin/{}", self.branch)],
            false,
        )?;
        Ok(Some(rev.trim().to_string()))
    }

    /// 读某个提交里的 `.vault` 字节；提交或文件不存在返回 `None`。
    pub fn file_at(&self, rev: &str) -> Result<Option<Vec<u8>>, String> {
        let spec = format!("{rev}:{}", self.remote_path);
        let probe = self.run(&["cat-file", "-e", &spec], false)?;
        if !probe.status.success() {
            return Ok(None);
        }
        let out = self.run(&["cat-file", "blob", &spec], false)?;
        if !out.status.success() {
            return Err(self.friendly_err(&out));
        }
        Ok(Some(out.stdout))
    }

    fn size_at(&self, rev: &str) -> u64 {
        let spec = format!("{rev}:{}", self.remote_path);
        self.run(&["cat-file", "-s", &spec], false)
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<u64>().ok())
            .unwrap_or(0)
    }

    /// 把本地镜像工作区对齐到远端 HEAD（下载后调用，保证下次提交是快进）。
    pub fn reset_to_remote(&self, remote_head: &str) -> Result<(), String> {
        self.check(&["checkout", "-q", "-f", "-B", &self.branch, remote_head], false)?;
        Ok(())
    }

    /// 写入 `.vault` → 提交 → 推送到远端分支，返回新提交哈希。
    ///
    /// `remote_head` 是刚 fetch 到的远端 HEAD；传 `None` 表示远端还没有这个分支（首次推送）。
    pub fn commit_and_push(
        &self,
        bytes: &[u8],
        message: &str,
        remote_head: Option<&str>,
    ) -> Result<String, String> {
        self.commit_and_push_with_files(bytes, &[], message, remote_head)
    }

    /// 同 `commit_and_push`，但把额外文件（如仓库根目录的 `README.md` 与 `CHANGELOG.md`）
    /// 与 `.vault` 放进**同一个提交**：一次手动同步仍只产生一个版本提交。
    ///
    /// 额外文件的路径同样要过 `validate_remote_path`，不允许指向 `.git` 或跳出仓库。
    /// `.vault` 本身没有变化时不会提交（也不会留下只改文档的空提交）。
    pub fn commit_and_push_with_files(
        &self,
        bytes: &[u8],
        extra_files: &[(String, Vec<u8>)],
        message: &str,
        remote_head: Option<&str>,
    ) -> Result<String, String> {
        self.ensure_repo()?;
        match remote_head {
            Some(h) => {
                self.check(&["checkout", "-q", "-f", "-B", &self.branch, h], false)?;
            }
            None => {
                let has_head = self
                    .run(&["rev-parse", "--verify", "HEAD"], false)
                    .map(|o| o.status.success())
                    .unwrap_or(false);
                if has_head {
                    self.check(&["checkout", "-q", "-f", "-B", &self.branch], false)?;
                } else {
                    self.check(&["symbolic-ref", "HEAD", &format!("refs/heads/{}", self.branch)], false)?;
                }
            }
        }

        let target = self.repo_dir.join(&self.remote_path);
        if let Some(dir) = target.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("创建仓库内目录失败：{e}"))?;
        }
        std::fs::write(&target, bytes).map_err(|e| format!("写入本地镜像失败：{e}"))?;
        self.check(&["add", "--", &self.remote_path], false)?;

        let status = self.check(&["status", "--porcelain", "--", &self.remote_path], false)?;
        if status.trim().is_empty() {
            return match remote_head {
                Some(h) => Ok(h.to_string()),
                None => Err("没有可提交的改动".into()),
            };
        }

        // 额外的仓库文档（README.md / CHANGELOG.md 等）与密文同一个提交
        let mut paths: Vec<String> = vec![self.remote_path.clone()];
        for (raw_path, content) in extra_files {
            let path = validate_remote_path(raw_path)?;
            if path == self.remote_path {
                return Err("仓库文档路径不能与保险库文件路径相同".into());
            }
            let file_target = self.repo_dir.join(&path);
            if let Some(dir) = file_target.parent() {
                std::fs::create_dir_all(dir).map_err(|e| format!("创建仓库内目录失败：{e}"))?;
            }
            std::fs::write(&file_target, content).map_err(|e| format!("写入仓库文档失败：{e}"))?;
            paths.push(path);
        }
        if !extra_files.is_empty() {
            let mut add_args: Vec<&str> = vec!["add", "--"];
            add_args.extend(paths.iter().map(String::as_str));
            self.check(&add_args, false)?;
        }

        let mut commit_args: Vec<&str> = vec![
            "-c",
            AUTHOR_NAME_ARG,
            "-c",
            AUTHOR_EMAIL_ARG,
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "-m",
            message,
            "--",
        ];
        commit_args.extend(paths.iter().map(String::as_str));
        self.check(&commit_args, false)?;

        let push = self.run(&["push", "-q", "origin", &format!("HEAD:refs/heads/{}", self.branch)], true)?;
        if !push.status.success() {
            return Err(self.friendly_err(&push));
        }
        let head = self.check(&["rev-parse", "HEAD"], false)?;
        Ok(head.trim().to_string())
    }

    /// 读远端分支上的提交历史（只列改过 `.vault` 的提交），新的在前。
    pub fn log(&self, limit: usize) -> Result<Vec<GitCommit>, String> {
        let n = limit.clamp(1, MAX_HISTORY);
        let rev = format!("refs/remotes/origin/{}", self.branch);
        let out = self.check(
            &[
                "log",
                "-n",
                &n.to_string(),
                "--format=%H%x1f%ct%x1f%s",
                &rev,
                "--",
                &self.remote_path,
            ],
            false,
        )?;
        let mut list = parse_log(&out);
        for c in &mut list {
            c.size = self.size_at(&c.hash);
        }
        Ok(list)
    }
}

// ---------------------------------------------------------------- 测试

#[cfg(test)]
mod tests {
    use super::*;

    fn git_available() -> bool {
        Command::new("git")
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    #[test]
    fn blob_hash_matches_git() {
        // `printf 'hello\n' | git hash-object --stdin` = ce013625030ba8dba906f756967f9e9ca394464a
        assert_eq!(blob_hash(b"hello\n"), "ce013625030ba8dba906f756967f9e9ca394464a");
    }

    #[test]
    fn repo_url_rules() {
        assert!(validate_repo_url("https://gitcode.com/AZE-BlackCore/vault-store.git").is_ok());
        assert!(validate_repo_url("http://gitcode.com/a/b.git").is_err());
        assert!(validate_repo_url("https://user:token@gitcode.com/a/b.git").is_err());
        assert!(validate_repo_url("https://gitcode.com").is_err());
        assert!(validate_repo_url(" https://gitcode.com/a/b ").is_ok());
        assert!(validate_repo_url("").is_err());
    }

    #[test]
    fn branch_and_path_rules() {
        assert!(validate_branch("main").is_ok());
        assert!(validate_branch("vault/sync").is_ok());
        assert!(validate_branch("-bad").is_err());
        assert!(validate_branch("a..b").is_err());
        assert!(validate_branch("has space").is_err());
        assert!(validate_branch("").is_err());

        assert!(validate_remote_path("vault/personal.vault").is_ok());
        assert!(validate_remote_path("\\vault\\personal.vault").is_ok());
        assert!(validate_remote_path("../escape.vault").is_err());
        assert!(validate_remote_path(".git/config").is_err());
        assert!(validate_remote_path("C:/x.vault").is_err());
        assert!(validate_remote_path("/").is_err());
    }

    #[test]
    fn parse_log_lines() {
        let raw = "aaaa1111\u{1f}1700000000\u{1f}vault: rev 3\nbbbb2222\u{1f}1699999999\u{1f}vault: rev 2\n";
        let list = parse_log(raw);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].short, "aaaa111");
        assert_eq!(list[0].time, 1700000000);
        assert_eq!(list[1].subject, "vault: rev 2");
    }

    #[test]
    fn decide_matrix() {
        // 本地没有、远端有 → 拉
        assert_eq!(decide_git(false, None, Some("r"), None).unwrap(), GitAction::Download);
        // 两边都没有 → 报错
        assert!(decide_git(false, None, None, None).is_err());
        // 远端没有 → 首次推
        assert_eq!(
            decide_git(true, Some("l"), None, None).unwrap(),
            GitAction::Upload { first_time: true }
        );
        // 一致 → 无事
        assert_eq!(decide_git(true, Some("x"), Some("x"), None).unwrap(), GitAction::UpToDate);
        // 只有远端变 → 拉
        assert_eq!(decide_git(true, Some("l"), Some("r"), Some("l")).unwrap(), GitAction::Download);
        // 只有本地变 → 推
        assert_eq!(
            decide_git(true, Some("l"), Some("r"), Some("r")).unwrap(),
            GitAction::Upload { first_time: false }
        );
        // 两边都变 → 冲突
        assert_eq!(decide_git(true, Some("l"), Some("r"), Some("base")).unwrap(), GitAction::Conflict);
        // 从未同步过且内容不同 → 冲突（不猜）
        assert_eq!(decide_git(true, Some("l"), Some("r"), None).unwrap(), GitAction::Conflict);
    }

    #[test]
    fn provider_detection_and_auth_headers() {
        // GitHub 主机（含 www.）识别为 GitHub
        assert_eq!(GitProvider::from_url("https://github.com/AZE-BlackCore/Vaultine.git"), GitProvider::GitHub);
        assert_eq!(GitProvider::from_url("https://www.github.com/a/b"), GitProvider::GitHub);
        assert_eq!(GitProvider::from_url("  https://GitHub.com/a/b.git "), GitProvider::GitHub);
        // GitCode 及其他自建 GitLab 继续走 oauth2
        assert_eq!(GitProvider::from_url("https://gitcode.com/AZE-BlackCore/Vaultine.git"), GitProvider::GitCode);
        assert_eq!(GitProvider::from_url("https://git.example.com/a/b.git"), GitProvider::GitCode);
        // 不带协议头也能按主机名识别
        assert_eq!(GitProvider::from_url("github.com/a/b"), GitProvider::GitHub);
        assert_eq!(GitProvider::GitHub.slug(), "github");
        assert_eq!(GitProvider::GitCode.slug(), "gitcode");
        assert_eq!(GitProvider::GitHub.label(), "GitHub");
        assert_eq!(GitProvider::GitCode.label(), "GitCode");

        // 认证头：GitHub = Basic base64("x-access-token:<token>")
        let gh = GitProvider::GitHub.auth_header("ghp_demo");
        assert_eq!(gh, format!("AUTHORIZATION: Basic {}", B64.encode("x-access-token:ghp_demo")));
        // GitCode = Basic base64("oauth2:<token>")
        let gc = GitProvider::GitCode.auth_header("demo");
        assert_eq!(gc, format!("AUTHORIZATION: Basic {}", B64.encode("oauth2:demo")));
        // 解出来的用户名各自正确
        let decoded = String::from_utf8(B64.decode(gh.trim_start_matches("AUTHORIZATION: Basic ")).unwrap()).unwrap();
        assert!(decoded.starts_with("x-access-token:"));

        // GitHub 地址同样能通过 URL 校验并选中 GitHub provider
        let g = Git::new(
            std::path::Path::new("unused"),
            "https://github.com/AZE-BlackCore/vault-store.git",
            "main",
            "vault/personal.vault",
            "ghp_demo",
        )
        .unwrap();
        assert_eq!(g.provider(), GitProvider::GitHub);
    }

    #[test]
    fn local_bare_repo_roundtrip() {
        if !git_available() {
            eprintln!("跳过：本机没有 git");
            return;
        }
        let base = std::env::temp_dir().join(format!("vaultine-git-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let remote = base.join("remote.git");
        std::fs::create_dir_all(&remote).unwrap();
        let st = Command::new("git").args(["init", "-q", "--bare"]).arg(&remote).status().unwrap();
        assert!(st.success());

        let url = remote.to_string_lossy().replace('\\', "/");
        // 测试走本地裸仓库，绕过 https 校验（生产路径只允许 https）
        let g = Git {
            repo_dir: base.join("repo"),
            url: url.clone(),
            branch: "main".into(),
            remote_path: "vault/personal.vault".into(),
            token: "dummy".into(),
            provider: GitProvider::GitCode,
        };

        // 空仓库：fetch 返回 None
        assert!(g.fetch().unwrap().is_none());

        // 首次提交并推送
        let b1 = b"VLTN first version bytes";
        let c1 = g.commit_and_push(b1, "vault: rev 1", None).unwrap();
        let head = g.fetch().unwrap().unwrap();
        assert_eq!(head, c1);
        assert_eq!(g.file_at(&head).unwrap().unwrap(), b1);

        // 第二次提交：旧提交仍能取到旧字节
        let b2 = b"VLTN second version bytes!";
        let c2 = g.commit_and_push(b2, "vault: rev 2", Some(&head)).unwrap();
        assert_ne!(c1, c2);
        let head2 = g.fetch().unwrap().unwrap();
        assert_eq!(head2, c2);
        assert_eq!(g.file_at(&head2).unwrap().unwrap(), b2);
        assert_eq!(g.file_at(&c1).unwrap().unwrap(), b1);

        let log = g.log(10).unwrap();
        assert_eq!(log.len(), 2);
        assert_eq!(log[0].hash, c2);
        assert_eq!(log[0].size, b2.len() as u64);
        assert_eq!(log[1].hash, c1);

        // 工作区对齐远端口令路径可用
        g.reset_to_remote(&head2).unwrap();

        // 带仓库文档的提交：README.md 与 CHANGELOG.md 和 .vault 落在同一个提交里
        let b3 = b"VLTN third version bytes!!";
        let docs = vec![
            ("README.md".to_string(), b"# Vaultine repo\n".to_vec()),
            ("CHANGELOG.md".to_string(), b"# changelog\n".to_vec()),
        ];
        let c3 = g.commit_and_push_with_files(b3, &docs, "vault: rev 3", Some(&head2)).unwrap();
        assert_ne!(c3, c2);
        let head3 = g.fetch().unwrap().unwrap();
        assert_eq!(head3, c3);
        // 文档与密文都在最新提交里，且版本历史只多了一条（文档没有另起提交）
        let show_tree = Command::new("git")
            .arg("-C")
            .arg(base.join("repo"))
            .args(["ls-tree", "-r", "--name-only", &head3])
            .output()
            .unwrap();
        let names = String::from_utf8_lossy(&show_tree.stdout).replace('\r', "");
        assert!(names.lines().any(|l| l == "README.md"), "{names}");
        assert!(names.lines().any(|l| l == "CHANGELOG.md"), "{names}");
        assert!(names.lines().any(|l| l == "vault/personal.vault"), "{names}");
        let log3 = g.log(10).unwrap();
        assert_eq!(log3.len(), 3);
        assert_eq!(log3[0].hash, c3);

        // 密文没变化时不会留下只改文档的空提交
        let same = g
            .commit_and_push_with_files(
                b3,
                &[("README.md".to_string(), b"# changed docs only\n".to_vec())],
                "vault: rev 3 again",
                Some(&head3),
            )
            .unwrap();
        assert_eq!(same, head3);
        assert_eq!(g.fetch().unwrap().unwrap(), head3);

        // 文档里允许的路径同样受限：不能写 .git 或跳出仓库
        let bad = g.commit_and_push_with_files(
            b"VLTN fourth version bytes!",
            &[(".git/config".to_string(), b"evil".to_vec())],
            "vault: rev 4",
            Some(&head3),
        );
        assert!(bad.is_err());

        let _ = std::fs::remove_dir_all(&base);
    }
}
