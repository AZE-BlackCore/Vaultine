//! Vaultine 核心：本地保险库文件、条目模型、健康检查与 TOTP。
//!
//! 这一层不依赖 Tauri，可单独测试、也可被 CLI 复用。

pub mod backup;
pub mod generator;
pub mod import;
pub mod match_url;
pub mod merge;
pub mod model;
pub mod portable;
pub mod secret;
pub mod totp;
pub mod vault;

pub use backup::BackupInfo;
pub use generator::{generate, generate_passphrase, GenError, GenSpec, PhraseSpec};
pub use import::{parse as parse_import, Outcome as ImportOutcome, Source as ImportSource};
pub use match_url::{match_entries, match_entry, parse_site, MatchLevel, Site, SiteMatch};

pub use model::{
    health_report, is_common_password, now_secs, password_bits, password_strength, Entry,
    EntryPreview, HealthEntry, HealthIssue, HealthReport, PasswordHistory, Payload, Snapshot,
    PASSWORD_HISTORY_MAX, Tombstone,
};
pub use merge::{three_way, MergeReport};
pub use secret::LockedKey;
pub use vault::{payload_from_bytes, read_header, read_header_bytes, Header, Vault, VaultError, VaultMeta, FORMAT_VERSION, MAGIC, MIN_READ_VERSION};

/// 数据库文件名约定。
pub const DEFAULT_VAULT_FILE: &str = "personal.vault";