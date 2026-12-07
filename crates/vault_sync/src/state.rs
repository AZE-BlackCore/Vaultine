//! 同步配置与进度。
//!
//! 这个文件**不含密码**。WebDAV 凭据由桌面端用 DPAPI 单独加密存放，
//! 原因很简单：同步配置要能读出来才能显示「已连接 某某云」，
//! 而读到状态不该顺带读到密码。

use crate::decision::SyncProgress;
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const DEFAULT_REMOTE_PATH: &str = "personal.vault";

fn default_remote_path() -> String {
    DEFAULT_REMOTE_PATH.to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SyncConfig {
    #[serde(default)]
    pub enabled: bool,
    /// 目录地址，如 `https://dav.jianguoyun.com/dav/Vaultine`
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub username: String,
    /// 远端文件名（相对上面的目录）
    #[serde(default = "default_remote_path")]
    pub remote_path: String,
    /// 用户显式同意在明文 HTTP 上同步。内网自建 DAV 常见，但要用户自己点一下。
    #[serde(default)]
    pub allow_insecure: bool,

    /// 自动同步间隔（分钟）。0 = 只手动点「立即同步」。
    ///
    /// 单独放一个字段而不是塞进 `enabled`：用户在同步面板里可能只想「配好但不自动跑」，
    /// 也可能想手动跑一次看看再开自动。
    #[serde(default)]
    pub auto_minutes: u32,

    /// 自动同步撞上冲突后暂停，直到用户手动同步一次或改配置。
    ///
    /// 没有这个开关，两边都改过的库会每次 tick 都撞一次冲突、每次都留一条错误，
    /// 用户却什么都没做——一个必须由人决定的事，机器不该反复问。
    #[serde(default)]
    pub auto_paused: bool,
}

impl Default for SyncConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            base_url: String::new(),
            username: String::new(),
            remote_path: default_remote_path(),
            allow_insecure: false,
            auto_minutes: 0,
            auto_paused: false,
        }
    }
}

impl SyncConfig {
    /// 配置是否足以发起同步。密码单独判（它不在这个结构里）。
    pub fn is_complete(&self) -> bool {
        !self.base_url.trim().is_empty() && !self.username.trim().is_empty()
    }

    pub fn is_https(&self) -> bool {
        self.base_url.trim().to_ascii_lowercase().starts_with("https://")
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SyncFile {
    #[serde(default)]
    pub config: SyncConfig,
    #[serde(default)]
    pub progress: Option<SyncProgress>,
    #[serde(default)]
    pub last_synced_at: Option<u64>,
    #[serde(default)]
    pub last_error: Option<String>,
}

impl SyncFile {
    pub fn load(path: &Path) -> Self {
        match std::fs::read(path) {
            Ok(raw) => serde_json::from_slice(&raw).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let raw = serde_json::to_vec_pretty(self).unwrap_or_else(|_| b"{}".to_vec());
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, &raw)?;
        std::fs::rename(&tmp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_disabled_and_https_less() {
        let c = SyncConfig::default();
        assert!(!c.enabled);
        assert!(!c.is_complete());
        assert!(!c.is_https());
        assert_eq!(c.remote_path, "personal.vault");
    }

    #[test]
    fn empty_saved_file_deserializes_to_defaults() {
        // 旧版本或手工删空的配置文件不能让应用起不来
        let f: SyncFile = serde_json::from_str("{}").unwrap();
        assert!(!f.config.enabled);
        assert!(f.progress.is_none());
    }

    #[test]
    fn save_and_load_roundtrip() {
        let dir = std::env::temp_dir().join(format!("vaultine-sync-{}", std::process::id()));
        let path = dir.join("sync.json");
        let mut f = SyncFile::default();
        f.config.base_url = "https://dav.example.com/x".into();
        f.config.username = "me".into();
        f.config.enabled = true;
        f.config.auto_minutes = 30;
        f.save(&path).unwrap();
        let back = SyncFile::load(&path);
        assert_eq!(back.config.base_url, "https://dav.example.com/x");
        assert!(back.config.enabled);
        assert_eq!(back.config.auto_minutes, 30);
        assert!(!back.config.auto_paused);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn old_config_without_auto_fields_still_loads() {
        // 上一版写出的 sync.json 没有 auto_* 两个字段：必须落到「手动模式」
        let f: SyncFile = serde_json::from_str(
            r#"{"config":{"enabled":true,"base_url":"https://d/x","username":"u"},"last_synced_at":10}"#,
        )
        .unwrap();
        assert!(f.config.enabled);
        assert_eq!(f.config.auto_minutes, 0);
        assert!(!f.config.auto_paused);
        assert_eq!(f.last_synced_at, Some(10));
    }
}