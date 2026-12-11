//! 导入导出：CSV / JSON。
//!
//! 两条原则：
//! 1. **默认不带密码**。导出时 `include_secrets=false` 会把密码与 TOTP 密钥留空，
//!    带密码必须由用户在界面上显式勾选，并且自己承担「明文落盘」的风险。
//! 2. **导入只认 CSV**。KeePass `.kdbx` 需要完整实现 KDBX4 容器与 AES-KDF/Argon2，
//!    属二期；CSV 已能覆盖 Bitwarden / 1Password / Chrome 等主流导出的主要字段。
//!
//! CSV 列名同时认中英文常见表头，顺序无所谓，缺列按空值处理。

use crate::model::Entry;
use crate::vault::{Result, VaultError};
use serde::Serialize;

/// 导出的列顺序（也是写 CSV 时的表头）
pub const CSV_COLUMNS: [&str; 8] = [
    "title",
    "username",
    "password",
    "url",
    "note",
    "tags",
    "favorite",
    "totp_secret",
];

/// 单次导入的条目上限：挡住「把整个数据库当 CSV 拖进来」这类误操作
pub const MAX_IMPORT_ROWS: usize = 20_000;

/* ------------------------------------------------------------------ */
/* 导出                                                                */
/* ------------------------------------------------------------------ */

fn csv_field(v: &str) -> String {
    let needs_quote = v
        .chars()
        .any(|c| matches!(c, ',' | '"' | '\n' | '\r'))
        || v.starts_with(' ')
        || v.ends_with(' ');
    if needs_quote {
        format!("\"{}\"", v.replace('"', "\"\""))
    } else {
        v.to_string()
    }
}

pub fn to_csv(entries: &[Entry], include_secrets: bool) -> String {
    let mut out = String::with_capacity(entries.len() * 120);
    out.push_str(&CSV_COLUMNS.join(","));
    out.push_str("\r\n");
    for e in entries {
        let password = if include_secrets { e.password.as_str() } else { "" };
        let totp = if include_secrets {
            e.totp_secret.as_deref().unwrap_or("")
        } else {
            ""
        };
        let row = [
            e.title.as_str(),
            e.username.as_str(),
            password,
            e.url.as_str(),
            e.note.as_str(),
            // 标签用竖线连接：逗号在 CSV 里太容易和分隔符打架
            &e.tags.join("|"),
            if e.favorite { "true" } else { "false" },
            totp,
        ];
        for (i, f) in row.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str(&csv_field(f));
        }
        out.push_str("\r\n");
    }
    out
}

#[derive(Serialize)]
struct JsonExport {
    format: &'static str,
    version: u8,
    exported_at: u64,
    include_secrets: bool,
    count: usize,
    entries: Vec<Entry>,
}

pub fn to_json(entries: &[Entry], include_secrets: bool) -> Result<String> {
    let mut list = entries.to_vec();
    for e in &mut list {
        // 历史口令一律不带出：连「导出但不含密码」这一档都不该把旧密码写进文件，
        // 何况这份导出常常是发给别人或存到网盘里的
        e.password_history.clear();
        if !include_secrets {
            e.password.clear();
            e.totp_secret = None;
        }
    }
    let doc = JsonExport {
        format: "vaultine-export",
        version: 1,
        exported_at: crate::model::now_secs(),
        include_secrets,
        count: list.len(),
        entries: list,
    };
    Ok(serde_json::to_string_pretty(&doc)?)
}

/* ------------------------------------------------------------------ */
/* 导入                                                                */
/* ------------------------------------------------------------------ */

/// RFC 4180 状态机：支持 `""` 转义、字段内逗号 / 换行、CRLF 与 LF 混用。
///
/// `pub(crate)`：Bitwarden 那份 CSV 的表头（`login_username` 之类）通用解析器认不出，
/// 由 [`crate::import`] 复用同一个状态机按它自己的列名走一遍。
pub(crate) fn parse_rows(text: &str) -> Vec<Vec<String>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut it = text.chars().peekable();

    while let Some(c) = it.next() {
        if in_quotes {
            if c == '"' {
                if it.peek() == Some(&'"') {
                    it.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(c);
            }
            continue;
        }
        match c {
            '"' if field.is_empty() => in_quotes = true,
            ',' => row.push(std::mem::take(&mut field)),
            '\r' => {
                if it.peek() == Some(&'\n') {
                    it.next();
                }
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            '\n' => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            _ => field.push(c),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    // 全空行直接丢掉（Excel 另存常留尾行）
    rows.retain(|r| r.iter().any(|f| !f.trim().is_empty()));
    rows
}

fn looks_true(v: &str) -> bool {
    matches!(v.trim().to_lowercase().as_str(), "true" | "1" | "yes" | "y" | "是" | "★")
}

pub fn parse_csv(text: &str) -> Result<Vec<Entry>> {
    let rows = parse_rows(text);
    if rows.is_empty() {
        return Err(VaultError::BadFormat("CSV 是空的".into()));
    }
    if rows.len() - 1 > MAX_IMPORT_ROWS {
        return Err(VaultError::BadFormat(format!(
            "一次最多导入 {MAX_IMPORT_ROWS} 条，这份文件有 {} 行",
            rows.len() - 1
        )));
    }

    let header: Vec<String> = rows[0].iter().map(|h| h.trim().to_lowercase()).collect();
    let col = |names: &[&str]| -> Option<usize> {
        header.iter().position(|h| names.contains(&h.as_str()))
    };

    let c_title = col(&["title", "name", "标题", "名称", "站点", "site", "item"]);
    let c_user = col(&["username", "user", "login", "账号", "用户名", "帐户", "account"]);
    let c_pass = col(&["password", "pass", "pwd", "密码"]);
    let c_url = col(&["url", "website", "网址", "链接", "link"]);
    let c_note = col(&["note", "notes", "备注", "说明", "memo"]);
    let c_tags = col(&["tags", "tag", "标签", "分类", "folder"]);
    let c_fav = col(&["favorite", "fav", "收藏", "starred"]);
    let c_totp = col(&[
        "totp",
        "totp_secret",
        "otpauth",
        "验证码密钥",
        "totp密钥",
        "two_factor_secret",
    ]);

    if c_title.is_none() && c_pass.is_none() {
        return Err(VaultError::BadFormat(
            "表头里找不到 title / password 列，判断不出这是不是密码表".into(),
        ));
    }

    let mut out = Vec::new();
    for r in rows.iter().skip(1) {
        let cell = |c: Option<usize>| -> String {
            c.and_then(|i| r.get(i))
                .map(|s| s.trim().to_string())
                .unwrap_or_default()
        };
        let title = cell(c_title);
        let username = cell(c_user);
        let password = cell(c_pass);
        // 三列都空的行视为空行
        if title.is_empty() && username.is_empty() && password.is_empty() {
            continue;
        }
        let mut e = Entry::new(
            if title.is_empty() {
                "未命名条目".to_string()
            } else {
                title.clone()
            },
            username.as_str(),
            password.as_str(),
        );
        e.url = cell(c_url);
        e.note = cell(c_note);
        e.tags = cell(c_tags)
            .split('|')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        e.favorite = looks_true(&cell(c_fav));
        let totp = cell(c_totp);
        if !totp.is_empty() {
            e.totp_secret = Some(totp);
        }
        out.push(e);
    }

    if out.is_empty() {
        return Err(VaultError::BadFormat("表头之后没有任何可导入的行".into()));
    }
    Ok(out)
}

/* ------------------------------------------------------------------ */
/* 时间戳（导出文件名用，避免为一个格式化再引一个依赖）                 */
/* ------------------------------------------------------------------ */

/// `YYYYMMDD-HHmmss`，按北京时间（UTC+8）算。
pub fn stamp_bj(secs: u64) -> String {
    let t = secs as i64 + 8 * 3600;
    let days = t.div_euclid(86_400);
    let sod = t.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}{m:02}{d:02}-{:02}{:02}{:02}",
        sod / 3600,
        (sod % 3600) / 60,
        sod % 60
    )
}

/// Howard Hinnant 的 civil_from_days：把「1970-01-01 起的天数」还原成公历年月日。
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<Entry> {
        let mut a = Entry::new("GitHub", "dev@example.com", "p@ss,word\"x");
        a.url = "https://github.com".into();
        a.note = "第一行\n第二行, 带逗号".into();
        a.tags = vec!["开发".into(), "云 服务".into()];
        a.favorite = true;
        a.totp_secret = Some("JBSWY3DPEHPK3PXP".into());
        let b = Entry::new("路由器", "root", "admin");
        vec![a, b]
    }

    #[test]
    fn csv_roundtrip_keeps_quotes_newlines_and_tags() {
        let src = sample();
        let text = to_csv(&src, true);
        let back = parse_csv(&text).unwrap();
        assert_eq!(back.len(), 2);
        assert_eq!(back[0].title, "GitHub");
        assert_eq!(back[0].note, "第一行\n第二行, 带逗号");
        assert_eq!(back[0].tags, vec!["开发".to_string(), "云 服务".to_string()]);
        assert!(back[0].favorite);
        assert_eq!(back[1].password, "admin");
    }

    #[test]
    fn csv_export_can_omit_secrets() {
        let text = to_csv(&sample(), false);
        let back = parse_csv(&text).unwrap();
        assert_eq!(back[0].password, "");
        assert!(back[0].totp_secret.is_none());
        // 不带密码也仍然保留标题和账号，方便核对结构
        assert_eq!(back[0].username, "dev@example.com");
    }

    #[test]
    fn csv_accepts_chinese_headers_and_missing_columns() {
        let text = "标题,账号,密码,备注\r\n知乎,me@zhihu.com,pw123,备用\r\n";
        let back = parse_csv(text).unwrap();
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].title, "知乎");
        assert_eq!(back[0].note, "备用");
        assert!(back[0].tags.is_empty());
        assert!(!back[0].favorite);
    }

    #[test]
    fn csv_rejects_unrelated_file() {
        assert!(parse_csv("a,b,c\n1,2,3\n").is_err());
        assert!(parse_csv("").is_err());
    }

    #[test]
    fn json_export_respects_secret_flag() {
        let with = to_json(&sample(), true).unwrap();
        assert!(with.contains("p@ss"), "带密码时应有明文密码");
        let without = to_json(&sample(), false).unwrap();
        assert!(!without.contains("p@ss"), "不带密码时不能出现明文");
        assert!(without.contains("\"count\": 2"));
    }

    #[test]
    fn stamp_matches_known_epoch() {
        // 1970-01-01T00:00:00Z = 北京时间 08:00:00
        assert_eq!(stamp_bj(0), "19700101-080000");
        // 2026-12-06T00:00:00Z = 北京时间同日 08:00
        assert_eq!(stamp_bj(1_796_515_200), "20261206-080000");
    }
}