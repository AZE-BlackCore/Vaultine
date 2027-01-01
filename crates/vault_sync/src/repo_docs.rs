//! 手动同步时一并提交到仓库的 `README.md` 与 `CHANGELOG.md`（更新记录）。
//!
//! 这些文件会长期留在仓库的提交历史里，所以**只写受控字段、默认脱敏**：
//!
//! - 设备标识只保留前 4 位加 `****`（原始值是 UUID，绝不写全量）；
//! - 只写保险库版本号、UTC 时间、字节数、动作与短提交哈希，不搬运原始提交说明
//!   （旧提交说明里可能带完整设备标识）；
//! - 不写本机路径、Windows 用户名、主机名、邮箱、令牌或仓库地址里的任何凭据；
//! - 时间一律 UTC，不暴露本机时区；
//! - 文本里的控制字符会清掉、反引号替换成单引号、表格里的 `|` 会转义，避免破坏 Markdown 结构。
//!
//! 写入的文件本身是纯文本、无密钥；没有主密码时 `.vault` 仍是不可解的随机数据。

/// 仓库根目录的说明文件（GitCode / GitHub 首页默认展示它）。
pub const README_PATH: &str = "README.md";
/// 仓库根目录的更新记录。
pub const CHANGELOG_PATH: &str = "CHANGELOG.md";
/// 更新记录最多保留多少条（含本次），再旧的提交仍可在 Git 历史里查到。
pub const MAX_DOC_ENTRIES: usize = 20;

/// 一条版本记录对应的人工操作类别。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocAction {
    /// 首次上传（仓库里本来没有保险库）
    Initial,
    /// 普通上传更新
    Update,
    /// 从旧版本恢复；`from` 是来源版本的短哈希（渲染时会再做一次十六进制过滤）
    Restore { from: String },
}

/// 写进文档的一条版本记录（原始字段在这里，脱敏在渲染时统一做）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocEntry {
    /// 提交短哈希；`None` 表示「本次同步即将产生的提交」（提交哈希在提交前算不出来）
    pub short: Option<String>,
    /// 提交时间（Unix 秒，UTC 渲染）
    pub time: u64,
    /// 保险库头部里的版本号；读不到头部时为 `None`
    pub revision: Option<u64>,
    /// 保险库头部里的设备标识（原始值，渲染时掩码）
    pub device_id: String,
    /// 该版本 `.vault` 的字节数
    pub bytes: u64,
    pub action: DocAction,
}

/// 设备标识脱敏：只保留前 4 位字母数字，后面固定 `****`；太短或为空时写「已隐藏」。
///
/// 例：`3f2a9c1e-7b54-4d0a-9e6f-0123456789ab` → `3f2a****`。
pub fn mask_device(raw: &str) -> String {
    let clean: String = raw.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    if clean.len() < 6 {
        return "已隐藏".into();
    }
    format!("{}****", &clean[..4])
}

/// 短哈希只允许十六进制字符并截到 7 位；不合法返回 `None`。
pub fn clean_short(raw: &str) -> Option<String> {
    let hex: String = raw
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .take(7)
        .collect::<String>()
        .to_ascii_lowercase();
    if hex.len() == 7 {
        Some(hex)
    } else {
        None
    }
}

/// Unix 秒 → `YYYY-MM-DD HH:MM UTC`（不依赖 chrono；按 Howard Hinnant 的 civil_from_days 算法）。
pub fn format_utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (hour, minute) = (rem / 3_600, (rem % 3_600) / 60);

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02} UTC")
}

/// 字节数排版：只保留 1–2 位小数，够看就行。
pub fn size_text(bytes: u64) -> String {
    let n = bytes as f64;
    if n >= 1024.0 * 1024.0 {
        format!("{:.2} MB", n / 1024.0 / 1024.0)
    } else if n >= 1024.0 {
        format!("{:.1} KB", n / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

/// 单行文本净化：去掉控制字符、反引号换成单引号、超长截断。
fn inline(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control())
        .map(|c| if c == '`' { '\'' } else { c })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.chars().count() > 120 {
        let mut s: String = trimmed.chars().take(120).collect();
        s.push('…');
        s
    } else {
        trimmed.to_string()
    }
}

/// 放进 Markdown 表格单元格：在 `inline` 基础上转义竖线。
fn cell(raw: &str) -> String {
    inline(raw).replace('|', "\\|")
}

fn revision_text(revision: Option<u64>) -> String {
    match revision {
        Some(r) => format!("第 {r} 版"),
        None => "版本未知".into(),
    }
}

fn action_text(action: &DocAction) -> String {
    match action {
        DocAction::Initial => "首次上传（初始化仓库）".into(),
        DocAction::Update => "上传更新".into(),
        DocAction::Restore { from } => match clean_short(from) {
            Some(s) => format!("恢复旧版本 `{s}`"),
            None => "恢复旧版本".into(),
        },
    }
}

/// 生成仓库根目录的 `README.md`（最新一条记录即当前状态）。
pub fn render_readme(branch: &str, remote_path: &str, latest: &DocEntry) -> String {
    let branch = cell(branch);
    let vault = cell(remote_path);
    let device = mask_device(&latest.device_id);
    let when = format_utc(latest.time);
    let size = size_text(latest.bytes);
    let revision = revision_text(latest.revision);
    let action = action_text(&latest.action);

    format!(
        "# Vaultine 加密保险库仓库\n\
\n\
> 本仓库由 Vaultine 桌面端在**手动同步**时自动生成与更新，每次同步会覆盖本文件与 `CHANGELOG.md`。\n\
\n\
## 仓库里有什么\n\
\n\
| 文件 | 说明 |\n\
|---|---|\n\
| `{vault}` | Vaultine 加密保险库：只含密文，没有主密码无法解开 |\n\
| `CHANGELOG.md` | 更新记录：每次上传 / 恢复旧版对应一条，最新在前 |\n\
| `README.md` | 本说明 |\n\
\n\
## 当前状态（已脱敏）\n\
\n\
- 保险库版本：{revision}\n\
- 最近操作：{action}\n\
- 最近更新：{when}\n\
- 设备标识：`{device}`（只显示前 4 位，其余隐藏）\n\
- 文件大小：{size}\n\
- 分支：`{branch}`\n\
\n\
## 安全说明\n\
\n\
- 仓库里只有密文：`.vault` 使用主密码派生的密钥加密（Argon2id + ChaCha20-Poly1305），\n\
  提交历史里的任何一版都是密文；**请勿把主密码写进这个仓库**。\n\
- 访问令牌只保存在同步设备本机（Windows DPAPI 加密），不会进入仓库。\n\
- 本文件与 `CHANGELOG.md` 已做脱敏：不包含本机路径、用户名、主机名、邮箱、令牌，\n\
  设备标识只保留掩码，时间一律为 UTC。\n\
\n\
## 如何恢复\n\
\n\
1. 在另一台设备安装 Vaultine，打开「同步」→「Git 仓库」页签；\n\
2. 填写本仓库的 HTTPS 地址、分支 `{branch}`、仓库内文件路径 `{vault}` 与访问令牌；\n\
3. 保存并启用后点「加载版本历史」，选择任意一版「恢复」即可取回对应版本的保险库。\n\
"
    )
}

/// 生成仓库根目录的 `CHANGELOG.md`（更新记录），`entries` 按「最新在前」传入。
pub fn render_changelog(entries: &[DocEntry]) -> String {
    let mut out = String::from(
        "# 更新记录\n\n\
> 由 Vaultine 在每次手动同步（上传 / 恢复旧版）时根据提交历史自动生成，最新在前。\n\
> 已脱敏：设备标识只显示前 4 位掩码；不含本机路径、用户名、主机名、邮箱、令牌等凭据；时间均为 UTC。\n",
    );
    if entries.is_empty() {
        out.push_str("\n（暂无版本记录）\n");
        return out;
    }
    for entry in entries {
        let when = format_utc(entry.time);
        let revision = revision_text(entry.revision);
        let device = mask_device(&entry.device_id);
        let size = size_text(entry.bytes);
        let action = action_text(&entry.action);
        let commit = match entry.short.as_deref().and_then(clean_short) {
            Some(short) => format!("`{short}`"),
            None => "本次提交".to_string(),
        };
        out.push('\n');
        out.push_str(&format!("## {when} · {revision}\n\n"));
        out.push_str(&format!("- 动作：{action}\n"));
        out.push_str(&format!("- 提交：{commit}\n"));
        out.push_str(&format!("- 设备：`{device}`\n"));
        out.push_str(&format!("- 大小：{size}\n"));
    }
    out
}

// ---------------------------------------------------------------- 测试

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(short: Option<&str>, time: u64, revision: u64, device: &str, action: DocAction) -> DocEntry {
        DocEntry {
            short: short.map(str::to_string),
            time,
            revision: Some(revision),
            device_id: device.into(),
            bytes: 2048,
            action,
        }
    }

    #[test]
    fn device_is_masked() {
        let uuid = "3f2a9c1e-7b54-4d0a-9e6f-0123456789ab";
        assert_eq!(mask_device(uuid), "3f2a****");
        assert_eq!(mask_device(""), "已隐藏");
        assert_eq!(mask_device("abc"), "已隐藏");
        // 掩码结果里绝不能出现原始标识的其余部分
        let masked = mask_device(uuid);
        assert!(!masked.contains("7b54"));
        assert!(!masked.contains("0123456789ab"));
    }

    #[test]
    fn utc_formatting() {
        assert_eq!(format_utc(0), "1970-01-01 00:00 UTC");
        // 1700000000 = 2023-11-14 22:13:20 UTC
        assert_eq!(format_utc(1_700_000_000), "2023-11-14 22:13 UTC");
        // 闰年 2 月 29 日
        assert_eq!(format_utc(1_709_164_800), "2024-02-29 00:00 UTC");
    }

    #[test]
    fn short_hash_is_filtered() {
        assert_eq!(clean_short("ABC1234def").as_deref(), Some("abc1234"));
        assert_eq!(clean_short("abc`12"), None);
        assert_eq!(clean_short(""), None);
    }

    #[test]
    fn readme_is_sanitized() {
        let raw_device = "3f2a9c1e-7b54-4d0a-9e6f-0123456789ab";
        let e = entry(None, 1_700_000_000, 7, raw_device, DocAction::Update);
        let md = render_readme("main", "vault/personal.vault", &e);
        assert!(md.contains("第 7 版"));
        assert!(md.contains("3f2a****"));
        assert!(!md.contains(raw_device));
        assert!(!md.contains("7b54"));
        assert!(md.contains("vault/personal.vault"));
        assert!(md.contains("无主密码") || md.contains("主密码"));
        assert!(md.contains("UTC"));
    }

    #[test]
    fn changelog_lists_newest_first_and_sanitizes() {
        let raw_device = "aaaa1111-bbbb-cccc-dddd-eeeeeeeeeeee";
        let entries = vec![
            entry(None, 1_700_000_100, 9, raw_device, DocAction::Update),
            entry(Some("ABCDEF1234567"), 1_700_000_000, 8, raw_device, DocAction::Update),
            entry(
                Some("1234567"),
                1_699_999_000,
                7,
                "short",
                DocAction::Restore { from: "bad`code|inject".into() },
            ),
        ];
        let md = render_changelog(&entries);
        assert!(md.contains("本次提交"));
        assert!(md.contains("`abcdef1`"));
        // 最新的排最前
        let first = md.find("第 9 版").unwrap();
        let second = md.find("第 8 版").unwrap();
        let third = md.find("第 7 版").unwrap();
        assert!(first < second && second < third);
        // 原始设备标识与注入内容都不能出现
        assert!(!md.contains(raw_device));
        assert!(!md.contains("bad`code"));
        assert!(!md.contains("|inject"));
        assert!(md.contains("已隐藏"));
        assert!(md.contains("恢复旧版本"));
    }

    #[test]
    fn changelog_empty_and_readme_escapes_table() {
        let md = render_changelog(&[]);
        assert!(md.contains("暂无版本记录"));
        let e = entry(None, 0, 1, "dev12345", DocAction::Initial);
        let readme = render_readme("we|ird", "a`b.vault", &e);
        assert!(readme.contains("we\\|ird"));
        assert!(readme.contains("a'b.vault"));
        assert!(readme.contains("首次上传"));
    }
}
