//! 条目模型、快照与健康检查。

use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn default_revision() -> u32 {
    1
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Entry {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
    #[serde(default)]
    pub url: String,
    /// 一个账号常对应多个入口（`github.com` 与 `gist.github.com`、`console.aws.amazon.com` 与
    /// `signin.aws.amazon.com`）。`url` 保留为主网址以兼容旧库与 CSV 导出，这里只放额外入口；
    /// 浏览器插件匹配时两者合并使用（见 `Entry::all_urls`）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub urls: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub note: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub totp_secret: Option<String>,
    #[serde(default)]
    pub favorite: bool,
    pub created_at: u64,
    pub updated_at: u64,
    #[serde(default = "default_revision")]
    pub revision: u32,
}

/// 手写 Debug：条目里含密码与 TOTP 密钥，禁止它们出现在任何日志 / panic 信息里。
impl std::fmt::Debug for Entry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Entry")
            .field("id", &self.id)
            .field("title", &self.title)
            .field("username", &self.username)
            .field("password", &"<已隐藏>")
            .field("url", &self.url)
            .field("urls", &self.urls)
            .field("tags", &self.tags)
            .field("note", &"<已隐藏>")
            .field("totp_secret", &self.totp_secret.as_ref().map(|_| "<已隐藏>"))
            .field("favorite", &self.favorite)
            .field("created_at", &self.created_at)
            .field("updated_at", &self.updated_at)
            .field("revision", &self.revision)
            .finish()
    }
}

/// 条目离开作用域时擦除敏感字段：`Entry` 会被 clone 多份，每一份都必须在 drop 时清零，
/// 否则密码明文会以「已释放但未覆盖」的形式留在堆上，可被同机进程或内存转储读到。
impl Drop for Entry {
    fn drop(&mut self) {
        use zeroize::Zeroize;
        self.password.zeroize();
        self.note.zeroize();
        if let Some(secret) = self.totp_secret.as_mut() {
            secret.zeroize();
        }
    }
}

impl Entry {
    pub fn new(title: impl Into<String>, username: impl Into<String>, password: impl Into<String>) -> Self {
        let ts = now_secs();
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            title: title.into(),
            username: username.into(),
            password: password.into(),
            url: String::new(),
            urls: Vec::new(),
            tags: Vec::new(),
            note: String::new(),
            totp_secret: None,
            favorite: false,
            created_at: ts,
            updated_at: ts,
            revision: 1,
        }
    }

    /// 主网址 + 额外入口，去掉空串与重复项。浏览器插件匹配只看这一个来源。
    pub fn all_urls(&self) -> Vec<String> {
        let mut out = Vec::with_capacity(self.urls.len() + 1);
        for u in std::iter::once(&self.url).chain(self.urls.iter()) {
            let t = u.trim();
            if !t.is_empty() && !out.iter().any(|x: &String| x == t) {
                out.push(t.to_string());
            }
        }
        out
    }

    pub fn preview(&self) -> EntryPreview {
        EntryPreview {
            id: self.id.clone(),
            title: self.title.clone(),
            username: self.username.clone(),
            url: self.url.clone(),
            tags: self.tags.clone(),
            favorite: self.favorite,
            has_totp: self.totp_secret.as_deref().map(|s| !s.is_empty()).unwrap_or(false),
            strength: password_strength(&self.password),
            updated_at: self.updated_at,
        }
    }
}

/// 列表用条目摘要：**不含密码明文**，避免每次列表刷新都解密到前端。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct EntryPreview {
    pub id: String,
    pub title: String,
    pub username: String,
    pub url: String,
    pub tags: Vec<String>,
    pub favorite: bool,
    pub has_totp: bool,
    /// 0..=4，0 表示空密码
    pub strength: u8,
    pub updated_at: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Snapshot {
    pub id: String,
    pub time: u64,
    pub summary: String,
    pub revision: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Payload {
    pub entries: Vec<Entry>,
    pub snapshots: Vec<Snapshot>,
}

impl Payload {
    pub fn push_snapshot(&mut self, summary: impl Into<String>, revision: u64) {
        self.snapshots.push(Snapshot {
            id: uuid::Uuid::new_v4().to_string(),
            time: now_secs(),
            summary: summary.into(),
            revision,
        });
        // 只保留最近 20 条，控制文件体积
        if self.snapshots.len() > 20 {
            let overflow = self.snapshots.len() - 20;
            self.snapshots.drain(0..overflow);
        }
    }
}

/// 密码强度：0 空 / 1 弱 / 2 一般 / 3 良好 / 4 强。
///
/// 按「长度 + 字符池」估熵，再用三条现实世界最常见的绕过手法打折：
/// 1. 变形替换（`P@ssw0rd!` 和 `password` 是同一档强度）；
/// 2. 键盘序列 / 连续字符（`qwerty`、`1qaz2wsx`、`abcd1234` 的熵远低于字符池估算）；
/// 3. 常见口令表（含去掉尾部数字后的词根）。
pub fn password_strength(pwd: &str) -> u8 {
    if pwd.is_empty() {
        return 0;
    }
    let len = pwd.chars().count();
    let lower = pwd.to_lowercase();
    let canonical = deobfuscate(&lower);

    if len < 8 || is_common_password(&lower) || is_common_password(&canonical) {
        return 1;
    }
    if is_trivial_pattern(&lower) {
        return 1;
    }

    let mut pool = 0u32;
    let has_lower = pwd.chars().any(|c| c.is_ascii_lowercase());
    let has_upper = pwd.chars().any(|c| c.is_ascii_uppercase());
    let has_digit = pwd.chars().any(|c| c.is_ascii_digit());
    let has_symbol = pwd.chars().any(|c| !c.is_ascii_alphanumeric());
    if has_lower {
        pool += 26;
    }
    if has_upper {
        pool += 26;
    }
    if has_digit {
        pool += 10;
    }
    if has_symbol {
        pool += 33;
    }
    let classes = [has_lower, has_upper, has_digit, has_symbol].iter().filter(|b| **b).count();

    let mut bits = len as f64 * (pool.max(2) as f64).log2();
    // 只有一类字符时，实际空间比字符池小得多
    if classes == 1 {
        bits *= 0.6;
    }
    if has_sequence(&lower) {
        bits -= 10.0;
    }
    if has_repeat(&lower) {
        bits -= 8.0;
    }

    match bits {
        b if b >= 90.0 => 4,
        b if b >= 64.0 => 3,
        b if b >= 44.0 => 2,
        _ => 1,
    }
}

/// 把常见「leet / 符号替换」还原成字母，便于和弱口令表比对。
fn deobfuscate(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '@' => 'a',
            '4' => 'a',
            '0' => 'o',
            '1' => 'l',
            '!' | '|' => 'i',
            '3' => 'e',
            '5' | '$' => 's',
            '7' => 't',
            '8' => 'b',
            '9' => 'g',
            _ => c,
        })
        .collect()
}

/// 键盘行走 / 连续递增，如 `qwerty`、`asdfgh`、`1qaz2wsx`、`abcdef`、`123456`。
fn is_trivial_pattern(s: &str) -> bool {
    const RUNS: &[&str] = &[
        "qwertyuiop", "asdfghjkl", "zxcvbnm", "1234567890", "abcdefghijklmnopqrstuvwxyz",
        "1qaz2wsx", "qazwsx", "zaq12wsx", "qweasd", "asdf1234", "abcd1234",
    ];
    let chars: Vec<char> = s.chars().collect();
    if chars.iter().all(|c| *c == chars[0]) {
        return true;
    }
    if chars.iter().all(|c| c.is_ascii_digit()) {
        // 纯数字：6 位以内基本等于没有密码
        return chars.len() <= 6;
    }
    RUNS.iter().any(|run| run.len() >= 4 && (run.contains(s) || s.contains(run)))
}

fn has_sequence(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() < 4 {
        return false;
    }
    b.windows(4).any(|w| {
        (w[1] == w[0] + 1 && w[2] == w[1] + 1 && w[3] == w[2] + 1)
            || (w[0] == w[1] + 1 && w[1] == w[2] + 1 && w[2] == w[3] + 1)
    })
}

fn has_repeat(s: &str) -> bool {
    let b = s.as_bytes();
    b.windows(3).any(|w| w[0] == w[1] && w[1] == w[2])
}

pub fn is_common_password(pwd: &str) -> bool {
    const COMMON: &[&str] = &[
        "123456", "1234567", "12345678", "123456789", "1234567890", "password", "passw0rd",
        "qwerty", "qwertyuiop", "abc123", "abc123456", "admin", "admin123", "admin888",
        "root", "toor", "test", "test123", "guest", "letmein", "welcome", "welcome1",
        "iloveyou", "monkey", "dragon", "sunshine", "princess", "football", "baseball",
        "master", "shadow", "superman", "batman", "trustno1", "whatever", "freedom",
        "888888", "666666", "111111", "000000", "123123", "112233", "121212", "654321",
        "5201314", "woaini", "woaini1314", "a123456", "a123456789", "qazwsx", "1qaz2wsx",
        "1q2w3e4r", "qwe123", "asd123", "zxcvbnm", "pass1234", "p@ssw0rd", "p@ssword",
        "password1", "password123", "changeme", "default", "secret", "login", "user",
        "mima", "mima123", "qq123456", "wang123", "li123456", "zhang123", "chen123",
        "vaultine", "vaultine2026", "vaultine@2026", "vaultine@2026!",
    ];
    let lower = pwd.to_lowercase();
    if COMMON.iter().any(|c| *c == lower) {
        return true;
    }
    // `password2026` / `admin!2024` 这类「词根 + 年份/数字尾部」也算常见口令
    let stem: String = lower
        .trim_end_matches(|c: char| c.is_ascii_digit() || "!@#$%^&*._-".contains(c))
        .to_string();
    stem.len() >= 4 && stem != lower && COMMON.iter().any(|c| *c == stem)
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct HealthIssue {
    /// "high" | "medium"
    pub level: String,
    pub entry_id: String,
    pub title: String,
    pub reason: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct HealthReport {
    pub score: u32,
    pub total: u32,
    pub weak: u32,
    pub reused: u32,
    pub stale: u32,
    pub totp_enabled: u32,
    pub avg_length: u32,
    pub issues: Vec<HealthIssue>,
}

pub fn health_report(entries: &[Entry]) -> HealthReport {
    let now = now_secs();
    let total = entries.len() as u32;
    if entries.is_empty() {
        return HealthReport::default();
    }

    let mut weak = 0u32;
    let mut stale = 0u32;
    let mut totp_enabled = 0u32;
    let mut len_sum = 0u32;
    let mut issues = Vec::new();

    // 重复密码统计（不区分大小写之外的归一，直接精确比对）
    let mut counts: std::collections::HashMap<&str, u32> = std::collections::HashMap::new();
    for e in entries {
        if !e.password.is_empty() {
            *counts.entry(e.password.as_str()).or_insert(0) += 1;
        }
    }
    let mut reused = 0u32;

    for e in entries {
        let strength = password_strength(&e.password);
        len_sum += e.password.chars().count() as u32;
        if e.totp_secret.as_deref().map(|s| !s.is_empty()).unwrap_or(false) {
            totp_enabled += 1;
        }
        if strength <= 1 {
            weak += 1;
            issues.push(HealthIssue {
                level: "high".into(),
                entry_id: e.id.clone(),
                title: e.title.clone(),
                reason: if is_common_password(&e.password) {
                    "使用了常见弱口令".into()
                } else {
                    "密码长度或复杂度不足".into()
                },
            });
        }
        if counts.get(e.password.as_str()).copied().unwrap_or(0) > 1 && !e.password.is_empty() {
            reused += 1;
            issues.push(HealthIssue {
                level: "high".into(),
                entry_id: e.id.clone(),
                title: e.title.clone(),
                reason: format!("与另外 {} 个条目重复使用同一密码", counts[e.password.as_str()] - 1),
            });
        }
        let age_days = (now.saturating_sub(e.updated_at)) / 86_400;
        if age_days > 365 {
            stale += 1;
            issues.push(HealthIssue {
                level: "medium".into(),
                entry_id: e.id.clone(),
                title: e.title.clone(),
                reason: format!("上次更新于 {} 天前", age_days),
            });
        }
    }

    issues.sort_by(|a, b| a.level.cmp(&b.level));
    issues.truncate(12);

    let penalty = weak * 8 + reused * 5 + stale * 3;
    let score = 100u32.saturating_sub(penalty).max(10);

    HealthReport {
        score,
        total,
        weak,
        reused,
        stale,
        totp_enabled,
        avg_length: len_sum / total.max(1),
        issues,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strength_levels() {
        assert_eq!(password_strength(""), 0);
        assert_eq!(password_strength("abc1234"), 1);
        assert_eq!(password_strength("admin888"), 1);
        assert_eq!(password_strength("Cmb@8810#Secure"), 4);
    }

    #[test]
    fn leet_and_sequence_passwords_are_weak() {
        // 变形替换不能让它变强
        assert_eq!(password_strength("P@ssw0rd!2026"), 1);
        assert_eq!(password_strength("Passw0rd2026!"), 1);
        // 键盘行走 / 连续序列
        assert_eq!(password_strength("qwertyuiop123"), 1);
        assert_eq!(password_strength("abcd1234"), 1);
        // 单一字符类别 + 序列
        assert_eq!(password_strength("aaaaaaaabbbbbbbb"), 1);
    }

    #[test]
    fn word_plus_year_is_weak() {
        assert!(is_common_password("password2026"));
        assert!(is_common_password("admin!2024"));
        assert!(!is_common_password("kR7#tqVz9!mLp2"));
    }

    #[test]
    fn duplicate_passwords_are_counted() {
        let mut a = Entry::new("a", "u", "same-password-9!");
        let mut b = Entry::new("b", "u", "same-password-9!");
        a.updated_at = now_secs();
        b.updated_at = now_secs();
        let report = health_report(&[a, b]);
        assert_eq!(report.reused, 2);
        assert!(report.score < 100);
    }

    #[test]
    fn preview_never_contains_password_field() {
        let e = Entry::new("GitHub", "me", "secret");
        let json = serde_json::to_string(&e.preview()).unwrap();
        assert!(!json.contains("secret"));
        assert!(!json.contains("password"));
    }

    #[test]
    fn debug_output_redacts_secrets() {
        let e = Entry::new("GitHub", "me", "S3cr3t-Value-9");
        let out = format!("{e:?}");
        assert!(!out.contains("S3cr3t-Value-9"), "Debug 输出不能带密码");
        assert!(out.contains("<已隐藏>"));
    }
}