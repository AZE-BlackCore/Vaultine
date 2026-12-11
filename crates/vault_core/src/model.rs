//! 条目模型、快照与健康检查。

use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn default_revision() -> u32 {
    1
}

/// 条目级的旧密码记录：整库历史只能看到「上一版整个库」，看不到「这条之前用的什么」。
///
/// 上限 5 条，按时间从旧到新。只在本程序内部使用——导出 JSON 时会显式清空，
/// 否则「导出但不带密码」这份文件反而把历史口令带了出去。
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct PasswordHistory {
    pub password: String,
    /// 这条旧密码被替换掉的时刻（秒）
    pub changed_at: u64,
}

impl std::fmt::Debug for PasswordHistory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PasswordHistory")
            .field("password", &"<已隐藏>")
            .field("changed_at", &self.changed_at)
            .finish()
    }
}

impl Drop for PasswordHistory {
    fn drop(&mut self) {
        use zeroize::Zeroize;
        self.password.zeroize();
    }
}

/// 条目级旧密码最多留几条。再长只会让「库被盗即历史一锅端」的损失扩大，收益为零。
pub const PASSWORD_HISTORY_MAX: usize = 5;

#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Entry {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
    /// 改密时自动追加的旧口令，最多 5 条。`serde(default)` 保证 0.3.x 的旧库照常能读。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub password_history: Vec<PasswordHistory>,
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
            .field("password_history", &format!("{} 条（<已隐藏>）", self.password_history.len()))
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
        for h in self.password_history.iter_mut() {
            h.password.zeroize();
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
            password_history: Vec::new(),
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
    /// 删除墓碑：删掉的条目留一条 id + 时间，三方合并才能把删除传播出去。
    ///
    /// 只在本机删过才写；`serde(default)` 让 0.4.x 写的库（无此字段）照常读。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tombstones: Vec<Tombstone>,
}

/// 一条删除记录。只存在密文 payload 里，明文头部不出现。
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Tombstone {
    pub id: String,
    /// 删除时的标题：合并后界面上能说清「哪条被删了」，墓碑过期清理时也便于人工核对
    pub title: String,
    pub deleted_at: u64,
}

impl Payload {
    /// 墓碑最多留多少条：正常库一年删不了这么多，超出说明有别的毛病，先按时间淘汰
    pub const TOMBSTONE_MAX: usize = 500;
    /// 墓碑保留一年。合并的窗口是「两台机器多久会同步一次」，一年足够宽；
    /// 再久的墓碑已经没有传播价值，留着只是让文件变大
    pub const TOMBSTONE_TTL_SECS: u64 = 365 * 24 * 3600;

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

    /// 淘汰过旧 / 过多的墓碑。每次保存都调一次，不用定时任务。
    pub fn prune_tombstones(&mut self) {
        let now = now_secs();
        let ttl = Self::TOMBSTONE_TTL_SECS;
        self.tombstones.retain(|t| now.saturating_sub(t.deleted_at) <= ttl);
        if self.tombstones.len() > Self::TOMBSTONE_MAX {
            // 留最近的（删除时间最大的）
            self.tombstones.sort_by_key(|t| t.deleted_at);
            let overflow = self.tombstones.len() - Self::TOMBSTONE_MAX;
            self.tombstones.drain(0..overflow);
        }
    }
}

/// 估算密码的「有效熵」（bit）。
///
/// 先按长度 × 字符池算名义熵，再用三条现实世界最常见的绕过手法打折：
/// 1. 变形替换（`P@ssw0rd!` 和 `password` 是同一档强度）；
/// 2. 键盘序列 / 连续字符（`qwerty`、`1qaz2wsx`、`abcd1234` 的熵远低于字符池估算）；
/// 3. 常见口令表（含去掉尾部数字后的词根）。
///
/// 这个数字只是给人看的量级参考，不是严格的密码学假设证明；
/// 界面上的评级、体检里的「弱密码」判定都以它为准。
pub fn password_bits(pwd: &str) -> u32 {
    if pwd.is_empty() {
        return 0;
    }
    let len = pwd.chars().count();
    let lower = pwd.to_lowercase();
    let canonical = deobfuscate(&lower);

    // 命中常见口令 / 键盘行走：长度再长，实际搜索空间也就字典那么大
    if is_common_password(&lower) || is_common_password(&canonical) || is_trivial_pattern(&lower) {
        return 8;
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
    bits.max(0.0).round() as u32
}

/// 密码强度：0 空 / 1 弱 / 2 一般 / 3 良好 / 4 强。
///
/// 不足 8 位一律算弱——密码管理器记的账号往往没有锁定策略，
/// 「短但花」在离线爆破面前并不比长口令安全。
pub fn password_strength(pwd: &str) -> u8 {
    if pwd.is_empty() {
        return 0;
    }
    if pwd.chars().count() < 8 {
        return 1;
    }
    match password_bits(pwd) {
        b if b >= 90 => 4,
        b if b >= 64 => 3,
        b if b >= 44 => 2,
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
    /// 问题类别，前端按它筛选与配图标：
    /// "common" | "weak" | "reused" | "similar" | "stale" | "http"
    pub kind: String,
    pub entry_id: String,
    pub title: String,
    pub reason: String,
}

/// 单条目的体检结果。列表页直接渲染这个，不用再回头找条目。
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct HealthEntry {
    pub id: String,
    pub title: String,
    /// 0 空密码 / 1 弱 / 2 一般 / 3 良好 / 4 强
    pub strength: u8,
    /// 估算熵（bit）
    pub bits: u32,
    pub age_days: u32,
    pub has_totp: bool,
    /// 同上 kind 的集合，便于前端做标签与筛选
    pub flags: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct HealthReport {
    pub score: u32,
    pub total: u32,
    pub weak: u32,
    pub reused: u32,
    pub similar: u32,
    pub stale: u32,
    pub insecure_url: u32,
    pub totp_enabled: u32,
    pub avg_length: u32,
    pub avg_bits: u32,
    pub issues: Vec<HealthIssue>,
    pub entries: Vec<HealthEntry>,
}

/// 「同根不同尾」的归一：`Work@2024!` 与 `Work@2025!` 去掉尾部数字/符号后同根。
/// 同根但不同密码 = 近似复用，改一处就能猜另一处，风险接近完全复用。
fn stem_of(pwd: &str) -> String {
    pwd.to_lowercase()
        .trim_end_matches(|c: char| c.is_ascii_digit() || "!@#$%^&*._-".contains(c))
        .to_string()
}

fn is_plain_http(url: &str) -> bool {
    let u = url.trim().to_lowercase();
    u.starts_with("http://")
}

pub fn health_report(entries: &[Entry]) -> HealthReport {
    let now = now_secs();
    let total = entries.len() as u32;
    if entries.is_empty() {
        return HealthReport::default();
    }

    let mut weak = 0u32;
    let mut common = 0u32;
    let mut stale = 0u32;
    let mut insecure_url = 0u32;
    let mut totp_enabled = 0u32;
    let mut len_sum = 0u32;
    let mut bits_sum = 0u32;
    let mut issues = Vec::new();
    let mut rows: Vec<HealthEntry> = Vec::with_capacity(entries.len());

    // 完全复用：同一个密码出现在几个条目里
    let mut counts: std::collections::HashMap<&str, u32> = std::collections::HashMap::new();
    for e in entries {
        if !e.password.is_empty() {
            *counts.entry(e.password.as_str()).or_insert(0) += 1;
        }
    }

    // 近似复用：同根词干下出现了不同密码（完全相同的交给上面的 counts）
    let mut stems: std::collections::HashMap<String, std::collections::HashSet<&str>> =
        std::collections::HashMap::new();
    for e in entries {
        if e.password.chars().count() >= 4 {
            stems.entry(stem_of(&e.password)).or_default().insert(e.password.as_str());
        }
    }

    let mut reused = 0u32;
    let mut similar = 0u32;

    for e in entries {
        let strength = password_strength(&e.password);
        let bits = password_bits(&e.password);
        len_sum += e.password.chars().count() as u32;
        bits_sum += bits;
        if e.totp_secret.as_deref().map(|s| !s.is_empty()).unwrap_or(false) {
            totp_enabled += 1;
        }

        let mut flags: Vec<String> = Vec::new();

        if strength <= 1 && !e.password.is_empty() {
            weak += 1;
            let is_common = is_common_password(&e.password)
                || is_common_password(&deobfuscate(&e.password.to_lowercase()));
            if is_common {
                common += 1;
            }
            flags.push(if is_common { "common" } else { "weak" }.into());
            issues.push(HealthIssue {
                level: "high".into(),
                kind: if is_common { "common" } else { "weak" }.into(),
                entry_id: e.id.clone(),
                title: e.title.clone(),
                reason: if is_common {
                    "使用了公开字典里的常见口令".into()
                } else {
                    format!("强度不足：{} 位、约 {} bit", e.password.chars().count(), bits)
                },
            });
        }

        if counts.get(e.password.as_str()).copied().unwrap_or(0) > 1 && !e.password.is_empty() {
            reused += 1;
            flags.push("reused".into());
            issues.push(HealthIssue {
                level: "high".into(),
                kind: "reused".into(),
                entry_id: e.id.clone(),
                title: e.title.clone(),
                reason: format!("与另外 {} 个条目重复使用同一密码", counts[e.password.as_str()] - 1),
            });
        } else if e.password.chars().count() >= 4
            && stems.get(&stem_of(&e.password)).map(|s| s.len() > 1).unwrap_or(false)
        {
            similar += 1;
            flags.push("similar".into());
            issues.push(HealthIssue {
                level: "medium".into(),
                kind: "similar".into(),
                entry_id: e.id.clone(),
                title: e.title.clone(),
                reason: "与其他条目只差几个字符（同根词干），改一处就能猜到另一处".into(),
            });
        }

        let age_days = (now.saturating_sub(e.updated_at) / 86_400) as u32;
        if age_days > 365 {
            stale += 1;
            flags.push("stale".into());
            issues.push(HealthIssue {
                level: "medium".into(),
                kind: "stale".into(),
                entry_id: e.id.clone(),
                title: e.title.clone(),
                reason: format!("上次更新于 {age_days} 天前"),
            });
        }

        if is_plain_http(&e.url) {
            insecure_url += 1;
            flags.push("http".into());
            issues.push(HealthIssue {
                level: "medium".into(),
                kind: "http".into(),
                entry_id: e.id.clone(),
                title: e.title.clone(),
                reason: "网站使用明文 HTTP，密码可能在传输途中被截获".into(),
            });
        }

        rows.push(HealthEntry {
            id: e.id.clone(),
            title: e.title.clone(),
            strength,
            bits,
            age_days,
            has_totp: e.totp_secret.as_deref().map(|s| !s.is_empty()).unwrap_or(false),
            flags,
        });
    }

    // 高危在前；同级里按 kind 的严重程度排，避免「弱密码」被 HTTP 提示埋掉
    let kind_rank = |k: &str| match k {
        "common" => 0,
        "weak" => 1,
        "reused" => 2,
        "similar" => 3,
        "stale" => 4,
        _ => 5,
    };
    issues.sort_by(|a, b| {
        a.level
            .cmp(&b.level)
            .then(kind_rank(&a.kind).cmp(&kind_rank(&b.kind)))
    });

    // 弱密码每项 6 分，其中常见口令按 10 分算（它比「长度不够」更糟）
    let penalty = (weak.saturating_sub(common)) * 6
        + common * 10
        + reused * 7
        + similar * 4
        + stale * 3
        + insecure_url * 2;
    let score = 100u32.saturating_sub(penalty).max(10);
    let n = total.max(1);

    HealthReport {
        score,
        total,
        weak,
        reused,
        similar,
        stale,
        insecure_url,
        totp_enabled,
        avg_length: len_sum / n,
        avg_bits: bits_sum / n,
        issues,
        entries: rows,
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
    fn bits_track_length_and_charset() {
        // 常见口令哪怕 12 位，熵也只有字典级别
        assert!(password_bits("password2026") <= 8);
        // 同样的长度，字符集越宽熵越高
        assert!(password_bits("kR7#tqVz9!mLp2") > password_bits("krtqvzmlpabcde"));
        // 空密码是 0，不是「很强」
        assert_eq!(password_bits(""), 0);
    }

    #[test]
    fn similar_passwords_are_flagged_once() {
        let mut a = Entry::new("工作邮箱", "u", "Work@Vaultine#2024");
        let mut b = Entry::new("工作网盘", "u", "Work@Vaultine#2025");
        let mut c = Entry::new("别的", "u", "Unrelated-Secret-7788");
        for e in [&mut a, &mut b, &mut c] {
            e.updated_at = now_secs();
        }
        let report = health_report(&[a, b, c]);
        assert_eq!(report.reused, 0, "不同密码不算完全复用");
        assert_eq!(report.similar, 2, "同根词干的两条都该被标出来");
        assert!(report
            .entries
            .iter()
            .any(|row| row.flags.contains(&"similar".to_string())));
        // 完全相同的密码只报 reused，不同时报 similar，两者不重复计
        let same = health_report(&[
            Entry::new("x", "u", "Same-Secret-9911"),
            Entry::new("y", "u", "Same-Secret-9911"),
        ]);
        assert_eq!(same.reused, 2);
        assert_eq!(same.similar, 0);
    }

    #[test]
    fn plain_http_urls_are_flagged() {
        let mut e = Entry::new("老站点", "u", "Str0ng#Passw0rd!77");
        e.url = "http://legacy.example.com/login".into();
        e.updated_at = now_secs();
        let report = health_report(&[e]);
        assert_eq!(report.insecure_url, 1);
        assert_eq!(report.issues[0].kind, "http");

        let mut https = Entry::new("新站点", "u", "Str0ng#Passw0rd!77");
        https.url = "https://example.com/login".into();
        https.updated_at = now_secs();
        assert_eq!(health_report(&[https]).insecure_url, 0);
    }

    #[test]
    fn report_lists_every_entry_not_just_first_dozen() {
        // 旧实现把 issues 截断到 12 条，用户根本看不到剩下的问题
        let entries: Vec<Entry> = (0..20)
            .map(|i| {
                // 密码各不相同也不共享词干，只触发「弱」不触发「复用 / 近似复用」
                let mut e = Entry::new(format!("站点{i}"), "u", &format!("aaaaaaa{}", (b'a' + i as u8) as char));
                e.updated_at = now_secs();
                e
            })
            .collect();
        let report = health_report(&entries);
        assert_eq!(report.entries.len(), 20);
        assert_eq!(report.weak, 20);
        assert_eq!(report.reused, 0);
        assert_eq!(report.issues.len(), 20, "每条弱口令都要有一条问题项");
        assert_eq!(report.avg_length, 8);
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