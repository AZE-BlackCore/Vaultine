//! 从别家密码管理器搬家：识别、解析、映射到本程序的 `Entry`。
//!
//! 支持三种输入，靠内容而不是扩展名判断（用户改过后缀名、从下载目录拖过来的情况很常见）：
//!
//! | 输入 | 判断依据 | 说明 |
//! |---|---|---|
//! | 本程序导出的 JSON | `"format": "vaultine-export"` | 直接按 `Entry` 反序列化 |
//! | Bitwarden 未加密 JSON | 顶层有 `items` 数组 | 字段最全，保真度最高 |
//! | Bitwarden CSV | 表头含 `login_username` / `login_password` / `login_uri` | 扁平淡化，够用 |
//! | 通用 CSV | 其他带 `title` / `password` 之类表头 | 交给 [`crate::portable::parse_csv`] |
//!
//! 三条边界：
//! 1. **不吃加密导出**。Bitwarden 的「.json（加密）」是账号密钥 + 主密码派生的，别处解不开，
//!    与其猜，不如直接告诉用户去导未加密的那份。
//! 2. **不丢条目**。卡片、身份、安全笔记这些本程序没有对应类型的数据，落到备注里而不是丢掉；
//!    丢弃数量会回给界面，让人知道「少了什么」。
//! 3. **不覆盖既有条目**。判重仍在 [`crate::vault::Vault::import_entries`]，这里只管解析。

use crate::model::{now_secs, Entry};
use crate::vault::{Result, VaultError};
use std::collections::HashMap;

/// 一次导入的条目上限：挡住「把整个数据库当密码表拖进来」这类误操作
pub const MAX_IMPORT_ITEMS: usize = 20_000;

/// 解析结果的来源，给界面显示「这份文件被当成什么处理了」。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Source {
    VaultineJson,
    BitwardenJson,
    BitwardenCsv,
    Csv,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Source::VaultineJson => "Vaultine JSON",
            Source::BitwardenJson => "Bitwarden JSON",
            Source::BitwardenCsv => "Bitwarden CSV",
            Source::Csv => "CSV",
        }
    }
}

#[derive(Debug)]
pub struct Outcome {
    pub entries: Vec<Entry>,
    pub source: Source,
    /// 认出来但没落成条目的行数（空行、只有标题的占位等）
    pub dropped: usize,
}

/// 按内容判断格式并解析。`text` 必须是 UTF-8。
pub fn parse(text: &str) -> Result<Outcome> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text).trim_start();
    if text.is_empty() {
        return Err(VaultError::BadFormat("文件是空的".into()));
    }
    if text.starts_with('{') || text.starts_with('[') {
        parse_json(text)
    } else if is_bitwarden_csv(text) {
        let entries = parse_bitwarden_csv(text)?;
        Ok(Outcome { entries, source: Source::BitwardenCsv, dropped: 0 })
    } else {
        let entries = crate::portable::parse_csv(text)?;
        Ok(Outcome { entries, source: Source::Csv, dropped: 0 })
    }
}

/* ------------------------------------------------------------------ */
/* JSON                                                               */
/* ------------------------------------------------------------------ */

fn parse_json(text: &str) -> Result<Outcome> {
    let doc: serde_json::Value = serde_json::from_str(text)
        .map_err(|e| VaultError::BadFormat(format!("这个 JSON 读不动：{e}")))?;

    // 本程序自己的导出
    if doc.get("format").and_then(|v| v.as_str()) == Some("vaultine-export") {
        #[derive(serde::Deserialize)]
        struct Doc {
            entries: Vec<Entry>,
        }
        let parsed: Doc = serde_json::from_value(doc)
            .map_err(|e| VaultError::BadFormat(format!("entries 结构和预期不符：{e}")))?;
        if parsed.entries.len() > MAX_IMPORT_ITEMS {
            return Err(VaultError::BadFormat(format!(
                "一次最多导入 {MAX_IMPORT_ITEMS} 条，这份文件有 {} 条",
                parsed.entries.len()
            )));
        }
        if parsed.entries.is_empty() {
            return Err(VaultError::BadFormat("这份导出里没有条目".into()));
        }
        return Ok(Outcome { entries: parsed.entries, source: Source::VaultineJson, dropped: 0 });
    }

    if doc.get("encrypted").and_then(|v| v.as_bool()) == Some(true) {
        return Err(VaultError::BadFormat(
            "这是加密过的导出文件（Bitwarden 的「.json（加密）」或本程序的 .vault），\
             换一份未加密的导出再来：Bitwarden 里选「.json」或「.csv」的那个按钮，不要选带密码保护的那个。"
                .into(),
        ));
    }

    let items = doc
        .get("items")
        .and_then(|v| v.as_array())
        .ok_or_else(|| {
            VaultError::BadFormat(
                "JSON 里既没有 format=vaultine-export，也没有 Bitwarden 的 items 数组".into(),
            )
        })?;
    if items.len() > MAX_IMPORT_ITEMS {
        return Err(VaultError::BadFormat(format!(
            "一次最多导入 {MAX_IMPORT_ITEMS} 条，这份文件有 {} 条",
            items.len()
        )));
    }

    // folderId → 文件夹名；Bitwarden 的「文件夹」在本程序里落成标签
    let mut folders: HashMap<String, String> = HashMap::new();
    if let Some(list) = doc.get("folders").and_then(|v| v.as_array()) {
        for f in list {
            if let (Some(id), Some(name)) = (s(f, "id"), s(f, "name")) {
                if !id.is_empty() && !name.is_empty() {
                    folders.insert(id, name);
                }
            }
        }
    }

    let mut out = Vec::with_capacity(items.len());
    let mut dropped = 0usize;
    for it in items {
        match from_item(it, &folders) {
            Some(e) => out.push(e),
            None => dropped += 1,
        }
    }

    if out.is_empty() {
        return Err(VaultError::BadFormat("文件里的条目都是空的，没有可导入的内容".into()));
    }
    Ok(Outcome { entries: out, source: Source::BitwardenJson, dropped })
}

fn s(v: &serde_json::Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(|x| x.as_str())
        .map(|x| x.trim().to_string())
        .filter(|x| !x.is_empty())
}

fn num(v: &serde_json::Value, key: &str) -> Option<u64> {
    v.get(key).and_then(|x| x.as_u64())
}

/// 一条 Bitwarden item → 本程序的条目。标题都空才返回 `None`（整条没有可识别内容）。
fn from_item(it: &serde_json::Value, folders: &HashMap<String, String>) -> Option<Entry> {
    let title = s(it, "name").unwrap_or_else(|| "未命名条目".to_string());
    let ty = num(it, "type").unwrap_or(1);
    let login = it.get("login");
    let login_field = |k: &str| login.and_then(|l| s(l, k)).unwrap_or_default();

    let mut e = Entry::new(
        title,
        login_field("username"),
        login_field("password"),
    );

    // 主网址 + 额外入口
    if let Some(uris) = login.and_then(|l| l.get("uris")).and_then(|u| u.as_array()) {
        let mut all: Vec<String> = Vec::new();
        for u in uris {
            if let Some(uri) = s(u, "uri") {
                if !all.contains(&uri) {
                    all.push(uri);
                }
            }
        }
        if let Some(first) = all.first() {
            e.url = first.clone();
            e.urls = all.into_iter().skip(1).collect();
        }
    }

    if let Some(secret) = login.and_then(|l| s(l, "totp")).and_then(|t| totp_secret(&t)) {
        e.totp_secret = Some(secret);
    }

    e.favorite = it.get("favorite").and_then(|v| v.as_bool()).unwrap_or(false);

    let mut note = s(it, "notes").unwrap_or_default();
    append_fields(&mut note, it.get("fields"));

    match ty {
        1 => {}
        2 => {
            e.tags.push("安全笔记".into());
        }
        3 => {
            // 卡片：本程序没有卡片类型。持卡人放账号、卡号放密码，其余进备注——
            // 都比丢掉强，而且卡号仍然落在「密码」这一列，列表里不会明文显示。
            e.tags.push("银行卡".into());
            let card = it.get("card");
            if let Some(card) = card {
                if e.username.is_empty() {
                    e.username = s(card, "cardholderName").unwrap_or_default();
                }
                if let Some(n) = s(card, "number") {
                    e.password = n;
                }
                for (label, key) in [
                    ("品牌", "brand"),
                    ("有效期", "expMonth"),
                    ("年份", "expYear"),
                    ("CVV", "code"),
                ] {
                    if let Some(v) = s(card, key) {
                        push_line(&mut note, &format!("{label}: {v}"));
                    }
                }
            }
        }
        4 => {
            e.tags.push("身份信息".into());
            let id = it.get("identity");
            if let Some(id) = id {
                if e.username.is_empty() {
                    let name = [s(id, "firstName"), s(id, "middleName"), s(id, "lastName")]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>()
                        .join(" ");
                    e.username = if name.is_empty() { s(id, "email").unwrap_or_default() } else { name };
                }
                for (label, key) in [
                    ("邮箱", "email"),
                    ("电话", "phone"),
                    ("公司", "company"),
                    ("地址", "address1"),
                    ("城市", "city"),
                    ("省/州", "state"),
                    ("邮编", "postalCode"),
                    ("国家", "country"),
                ] {
                    if let Some(v) = s(id, key) {
                        push_line(&mut note, &format!("{label}: {v}"));
                    }
                }
            }
        }
        other => {
            e.tags.push(format!("类型{other}"));
        }
    }

    if let Some(folder) = s(it, "folderId").and_then(|id| folders.get(&id).cloned()) {
        e.tags.push(folder);
    }
    e.note = note;

    // 沿用原库的时间：体检里的「多久没改过」才有意义
    let created = s(it, "creationDate");
    let revised = s(it, "revisionDate");
    apply_times(&mut e, created.as_deref(), revised.as_deref());

    // 卡片 / 身份 / 笔记三类即使没有账号密码也是有效数据，不能按「全空」丢掉
    let empty = e.title == "未命名条目"
        && e.username.is_empty()
        && e.password.is_empty()
        && e.note.is_empty()
        && e.url.is_empty();
    if empty {
        return None;
    }
    Some(e)
}

fn push_line(note: &mut String, line: &str) {
    if !note.is_empty() {
        note.push('\n');
    }
    note.push_str(line);
}

/// Bitwarden 的自定义字段（`fields: [{name, value, type}]`）并进备注。
/// `type == 1` 是隐藏字段，标注一下，免得以后看不出哪个是密码级别的。
fn append_fields(note: &mut String, fields: Option<&serde_json::Value>) {
    let Some(list) = fields.and_then(|f| f.as_array()) else { return };
    for f in list {
        let Some(value) = s(f, "value") else { continue };
        let name = s(f, "name").unwrap_or_else(|| "字段".into());
        let hidden = num(f, "type") == Some(1);
        let line = if hidden {
            format!("{name}（隐藏字段）: {value}")
        } else {
            format!("{name}: {value}")
        };
        push_line(note, &line);
    }
}

/* ------------------------------------------------------------------ */
/* CSV                                                                */
/* ------------------------------------------------------------------ */

fn is_bitwarden_csv(text: &str) -> bool {
    let first = text.lines().next().unwrap_or("").to_lowercase();
    !first.is_empty()
        && (first.contains("login_username")
            || first.contains("login_password")
            || first.contains("login_uri"))
}

/// Bitwarden CSV：`folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp`
///
/// 通用 CSV 解析器认的是 `title` / `username`，对这份表头会一条账号都读不出来，
/// 所以这里单独走一遍——扁平格式丢了文件夹 ID 和自定义字段结构，但主要字段都在。
fn parse_bitwarden_csv(text: &str) -> Result<Vec<Entry>> {
    let rows = crate::portable::parse_rows(text);
    if rows.len() < 2 {
        return Err(VaultError::BadFormat("CSV 只有表头，没有数据行".into()));
    }
    if rows.len() - 1 > MAX_IMPORT_ITEMS {
        return Err(VaultError::BadFormat(format!(
            "一次最多导入 {MAX_IMPORT_ITEMS} 条，这份文件有 {} 行",
            rows.len() - 1
        )));
    }
    let header: Vec<String> = rows[0].iter().map(|h| h.trim().to_lowercase()).collect();
    let col = |name: &str| header.iter().position(|h| h == name);
    let (c_title, c_user, c_pass, c_url) = (
        col("name"),
        col("login_username"),
        col("login_password"),
        col("login_uri"),
    );
    let (c_note, c_folder, c_fav, c_totp, c_type) = (
        col("notes"),
        col("folder"),
        col("favorite"),
        col("login_totp"),
        col("type"),
    );

    let mut out = Vec::new();
    for r in rows.iter().skip(1) {
        let cell = |c: Option<usize>| -> String {
            c.and_then(|i| r.get(i)).map(|x| x.trim().to_string()).unwrap_or_default()
        };
        let title = cell(c_title);
        let username = cell(c_user);
        let password = cell(c_pass);
        let note = cell(c_note);
        if title.is_empty() && username.is_empty() && password.is_empty() && note.is_empty() {
            continue;
        }
        let mut e = Entry::new(
            if title.is_empty() { "未命名条目".to_string() } else { title },
            username.as_str(),
            password.as_str(),
        );

        // 多个入口在 CSV 里被压成一段文本，按常见分隔符拆开
        let uris: Vec<String> = cell(c_url)
            .split(['\n', '\r', ',', ' ', ';'])
            .map(|x| x.trim().to_string())
            .filter(|x| x.starts_with("http://") || x.starts_with("https://"))
            .fold(Vec::new(), |mut acc: Vec<String>, u| {
                if !acc.contains(&u) {
                    acc.push(u);
                }
                acc
            });
        if let Some(first) = uris.first() {
            e.url = first.clone();
            e.urls = uris.into_iter().skip(1).collect();
        }

        e.note = note;
        let folder = cell(c_folder);
        if !folder.is_empty() {
            e.tags.push(folder);
        }
        let ty = cell(c_type).to_lowercase();
        match ty.as_str() {
            "note" => e.tags.push("安全笔记".into()),
            "card" => e.tags.push("银行卡".into()),
            "identity" => e.tags.push("身份信息".into()),
            _ => {}
        }
        e.favorite = matches!(cell(c_fav).to_lowercase().as_str(), "1" | "true" | "yes");
        if let Some(secret) = totp_secret(&cell(c_totp)) {
            e.totp_secret = Some(secret);
        }
        out.push(e);
    }
    if out.is_empty() {
        return Err(VaultError::BadFormat("表头之后没有任何可导入的行".into()));
    }
    Ok(out)
}

/* ------------------------------------------------------------------ */
/* 小工具：OTP 与时间                                                  */
/* ------------------------------------------------------------------ */

/// Bitwarden 的 `login.totp` 既可能是裸 secret，也可能是完整的 `otpauth://` URI。
/// 本程序只存 secret，所以把 URI 里的 `secret=` 取出来。
fn totp_secret(raw: &str) -> Option<String> {
    let t = raw.trim();
    if t.is_empty() {
        return None;
    }
    if !t.to_lowercase().starts_with("otpauth://") {
        return Some(t.to_string());
    }
    let query = t.split_once('?')?.1;
    for part in query.split('&') {
        let (k, v) = part.split_once('=')?;
        if k.eq_ignore_ascii_case("secret") {
            let v = url_decode(v);
            if !v.is_empty() {
                return Some(v);
            }
        }
    }
    None
}

fn url_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let hex = std::str::from_utf8(&b[i + 1..i + 3]).ok();
            if let Some(v) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).trim().to_string()
}

/// `2024-01-31T12:34:56.789Z` / `+08:00` → Unix 秒。认不出就 `None`（调用方退回当前时间）。
fn parse_iso8601(s: &str) -> Option<u64> {
    let b = s.as_bytes();
    if b.len() < 19 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let n = |a: usize, l: usize| -> Option<i64> { s.get(a..a + l)?.parse().ok() };
    let (y, mo, d) = (n(0, 4)?, n(5, 2)?, n(8, 2)?);
    let (h, mi, se) = (n(11, 2)?, n(14, 2)?, n(17, 2)?);
    let mut epoch = days_from_civil(y, mo as u32, d as u32) * 86_400 + h * 3600 + mi * 60 + se;
    // 尾部时区：Z 或无标记视为 UTC，±HH:MM 按偏移修正
    if let Some(tail) = s.get(19..) {
        if let Some(pos) = tail.find(['+', '-']) {
            if let Some((oh, om)) = tail[pos + 1..].split_once(':') {
                if let (Ok(oh), Ok(om)) = (oh.parse::<i64>(), om.parse::<i64>()) {
                    let off = oh * 3600 + om * 60;
                    epoch -= if tail.as_bytes()[pos] == b'+' { off } else { -off };
                }
            }
        }
    }
    if epoch < 0 {
        None
    } else {
        Some(epoch as u64)
    }
}

/// Howard Hinnant 的 days_from_civil：公历年月日 → 1970-01-01 起的天数。
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 } as i64;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// 让「更新时间」沿用原库的时间，体检里的「多久没改过」才有意义。
pub fn apply_times(e: &mut Entry, created: Option<&str>, revised: Option<&str>) {
    let now = now_secs();
    if let Some(t) = revised.and_then(parse_iso8601) {
        e.updated_at = t;
    }
    if let Some(t) = created.and_then(parse_iso8601) {
        e.created_at = t;
    }
    if e.created_at == 0 {
        e.created_at = e.updated_at;
    }
    if e.updated_at == 0 {
        e.updated_at = now;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BW_JSON: &str = r#"{
      "encrypted": false,
      "folders": [{ "id": "f1", "name": "工作" }],
      "items": [
        {
          "id": "i1", "folderId": "f1", "type": 1, "name": "GitHub", "favorite": true,
          "notes": "备用账号",
          "fields": [{ "name": "恢复码", "value": "AAA-BBB", "type": 1 }],
          "login": {
            "uris": [{ "uri": "https://github.com" }, { "uri": "https://gist.github.com" }],
            "username": "dev@example.com",
            "password": "S3cret-Value-1!",
            "totp": "otpauth://totp/GitHub:dev?secret=JBSWY3DPEHPK3PXP&issuer=GitHub"
          },
          "creationDate": "2023-05-01T10:00:00.000Z",
          "revisionDate": "2026-01-15T08:30:00.000Z"
        },
        {
          "id": "i2", "type": 2, "name": "路由器说明", "notes": "管理口 192.168.1.1"
        },
        {
          "id": "i3", "type": 3, "name": "招行卡",
          "card": { "cardholderName": "张三", "brand": "Visa", "number": "4111111111111111",
                    "expMonth": "09", "expYear": "2028", "code": "123" }
        },
        { "id": "i4", "type": 4, "name": "身份证信息",
          "identity": { "firstName": "三", "lastName": "张", "email": "z@example.com" } }
      ]
    }"#;

    #[test]
    fn bitwarden_json_keeps_urls_totp_and_folder() {
        let out = parse(BW_JSON).unwrap();
        assert_eq!(out.source, Source::BitwardenJson);
        assert_eq!(out.entries.len(), 4);
        let gh = &out.entries[0];
        assert_eq!(gh.title, "GitHub");
        assert_eq!(gh.username, "dev@example.com");
        assert_eq!(gh.password, "S3cret-Value-1!");
        assert_eq!(gh.url, "https://github.com");
        assert_eq!(gh.urls, vec!["https://gist.github.com".to_string()]);
        assert!(gh.favorite);
        assert_eq!(gh.tags, vec!["工作".to_string()]);
        assert_eq!(gh.totp_secret.as_deref(), Some("JBSWY3DPEHPK3PXP"));
        assert!(gh.note.contains("恢复码（隐藏字段）: AAA-BBB"));
        assert!(gh.all_urls().len() >= 2);
        // 沿用原库的 revisionDate：2026-01-15T08:30:00Z
        assert_eq!(gh.updated_at, 1_768_465_800);
        assert_eq!(gh.created_at, 1_682_935_200); // 2023-05-01T10:00:00Z
    }

    #[test]
    fn non_login_types_are_kept_not_dropped() {
        let out = parse(BW_JSON).unwrap();
        let note = out.entries.iter().find(|e| e.title == "路由器说明").unwrap();
        assert_eq!(note.tags, vec!["安全笔记".to_string()]);
        assert!(note.note.contains("192.168.1.1"));

        let card = out.entries.iter().find(|e| e.title == "招行卡").unwrap();
        assert_eq!(card.username, "张三");
        assert_eq!(card.password, "4111111111111111");
        assert!(card.note.contains("Visa") && card.note.contains("123"));

        let id = out.entries.iter().find(|e| e.title == "身份证信息").unwrap();
        assert_eq!(id.username, "三 张");
    }

    #[test]
    fn encrypted_export_is_refused_with_a_useful_message() {
        let err = parse(r#"{"encrypted": true, "data": "xxxx"}"#).unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("未加密"), "报错要告诉用户去导未加密的那份：{msg}");
    }

    #[test]
    fn bitwarden_csv_reads_login_columns() {
        let csv = "folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp\n\
                   工作,1,login,GitHub,备用,\"\",0,https://github.com,dev@example.com,S3cret-Value-1!,JBSWY3DPEHPK3PXP\n\
                   个人,0,note,笔记,一段话,,0,,,,\n";
        let out = parse(csv).unwrap();
        assert_eq!(out.source, Source::BitwardenCsv);
        assert_eq!(out.entries.len(), 2);
        let gh = &out.entries[0];
        assert_eq!(gh.url, "https://github.com");
        assert_eq!(gh.username, "dev@example.com");
        assert_eq!(gh.password, "S3cret-Value-1!");
        assert_eq!(gh.tags, vec!["工作".to_string()]);
        assert!(gh.favorite);
        assert_eq!(gh.totp_secret.as_deref(), Some("JBSWY3DPEHPK3PXP"));
        assert_eq!(out.entries[1].tags, vec!["个人".to_string(), "安全笔记".to_string()]);
    }

    #[test]
    fn plain_csv_still_goes_through_the_generic_parser() {
        let out = parse("标题,账号,密码\r\n知乎,me@zhihu.com,pw123\r\n").unwrap();
        assert_eq!(out.source, Source::Csv);
        assert_eq!(out.entries[0].title, "知乎");
    }

    #[test]
    fn vaultine_own_export_round_trips() {
        let mut e = Entry::new("示例", "u", "p");
        e.note = "备注".into();
        let text = crate::portable::to_json(&[e], true).unwrap();
        let out = parse(&text).unwrap();
        assert_eq!(out.source, Source::VaultineJson);
        assert_eq!(out.entries.len(), 1);
        assert_eq!(out.entries[0].password, "p");
    }

    #[test]
    fn iso_time_is_parsed_with_timezone() {
        assert_eq!(parse_iso8601("1970-01-01T00:00:00Z"), Some(0));
        // +08:00 的 08:00 等于 UTC 的 00:00
        assert_eq!(parse_iso8601("1970-01-01T08:00:00+08:00"), Some(0));
        assert_eq!(parse_iso8601("2026-01-15T08:30:00.000Z"), Some(1_768_465_800));
        assert_eq!(parse_iso8601("不是时间"), None);
    }

    #[test]
    fn otpauth_uri_is_reduced_to_secret() {
        assert_eq!(totp_secret("JBSWY3DPEHPK3PXP").as_deref(), Some("JBSWY3DPEHPK3PXP"));
        assert_eq!(
            totp_secret("otpauth://totp/A?secret=ABC234&issuer=x").as_deref(),
            Some("ABC234")
        );
        assert_eq!(totp_secret("   "), None);
    }
}