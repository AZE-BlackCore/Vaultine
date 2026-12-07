//! 极简 WebDAV 客户端。
//!
//! 只实现同步真正需要的四个动作：PROPFIND（看远端有没有 / 变没变）、GET、PUT、MKCOL。
//! 不引 dav 库、不解析完整 XML——服务器的响应里我们只要三个字段，抽字符串比挂一棵 DOM 树
//! 更不容易被各家服务器的命名空间怪癖绊住。

use crate::decision::RemoteStamp;
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use std::io::Read;
use std::time::Duration;

const PROPFIND_BODY: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<d:propfind xmlns:d="DAV:"><d:prop><d:getetag/><d:getcontentlength/><d:getlastmodified/></d:prop></d:propfind>"#;

#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    #[error("地址无效：{0}")]
    BadUrl(String),
    #[error("只支持 http / https，当前是：{0}")]
    BadScheme(String),
    #[error("远端要求 HTTPS。若这是内网自建服务，请在设置里显式允许明文 HTTP")]
    InsecureRejected,
    #[error("认证失败，请检查用户名与应用密码")]
    Auth,
    #[error("连不上远端：{0}")]
    Transport(String),
    #[error("服务端返回 {status}：{body}")]
    Status { status: u16, body: String },
}

pub type Result<T> = std::result::Result<T, SyncError>;

/// 一个已经绑定好凭据的远端目录。
pub struct WebDav {
    agent: ureq::Agent,
    base: String,
    auth: String,
}

impl WebDav {
    /// `base` 是目录地址（可以带或不带结尾斜杠）。
    pub fn new(base: &str, user: &str, password: &str) -> Result<Self> {
        let base = base.trim();
        let lower = base.to_ascii_lowercase();
        if !(lower.starts_with("http://") || lower.starts_with("https://")) {
            let scheme = base.split("://").next().unwrap_or(base);
            return Err(if base.contains("://") {
                SyncError::BadScheme(scheme.to_string())
            } else {
                SyncError::BadUrl(base.to_string())
            });
        }
        // ureq 2.x 不会自动启用任何 TLS 后端：不显式塞 connector，https 直接报
// "no TLS backend is configured"。用 native-tls 走 Windows 的 schannel，
// 既不引 OpenSSL，也不用 ring（mingw 下要额外配 cc 与汇编）。
let tls = native_tls::TlsConnector::builder()
    .build()
    .map_err(|e| SyncError::Transport(format!("初始化 TLS 失败：{e}")))?;
let agent = ureq::AgentBuilder::new()
            .tls_connector(std::sync::Arc::new(tls))
            .timeout_connect(Duration::from_secs(10))
            // 整请求 60 秒：坚果云这类服务在首次创建大文件时会慢，但也不能无限等
            .timeout(Duration::from_secs(60))
            .user_agent("Vaultine/0.1 (WebDAV sync)")
            .build();
        let auth = format!(
            "Basic {}",
            B64.encode(format!("{user}:{password}").as_bytes())
        );
        Ok(Self { agent, base: base.trim_end_matches('/').to_string(), auth })
    }

    fn url_for(&self, name: &str) -> String {
        if name.is_empty() {
            self.base.clone()
        } else {
            format!("{}/{}", self.base, encode_path(name.trim_start_matches('/')))
        }
    }

    fn map_err(e: ureq::Error) -> SyncError {
        match e {
            ureq::Error::Status(401 | 403, _) => SyncError::Auth,
            ureq::Error::Status(404, _) => SyncError::Status { status: 404, body: String::new() },
            ureq::Error::Status(code, resp) => {
                let body = resp.into_string().unwrap_or_default();
                SyncError::Status { status: code, body: truncate(&body, 200) }
            }
            ureq::Error::Transport(t) => SyncError::Transport(t.to_string()),
        }
    }

    /// 看某个文件在不在、多大、什么版本。`Ok(None)` 表示 404。
    pub fn stat(&self, name: &str) -> Result<Option<RemoteStamp>> {
        let resp = self
            .agent
            .request("PROPFIND", &self.url_for(name))
            .set("Depth", "0")
            .set("Authorization", &self.auth)
            .set("Content-Type", "application/xml; charset=utf-8")
            .send_string(PROPFIND_BODY);
        match resp {
            Ok(r) => {
                let body = r.into_string().map_err(|e| SyncError::Transport(e.to_string()))?;
                Ok(Some(parse_propfind(&body)))
            }
            Err(ureq::Error::Status(404, _)) => Ok(None),
            Err(e) => Err(Self::map_err(e)),
        }
    }

    pub fn get(&self, name: &str) -> Result<Vec<u8>> {
        let resp = self
            .agent
            .request("GET", &self.url_for(name))
            .set("Authorization", &self.auth)
            .call()
            .map_err(Self::map_err)?;
        let mut buf = Vec::new();
        resp.into_reader()
            .read_to_end(&mut buf)
            .map_err(|e| SyncError::Transport(e.to_string()))?;
        Ok(buf)
    }

    /// 上传后返回服务端此刻的戳，用来记进进度、避免下一次把自己刚传的东西当成远端改动。
    pub fn put(&self, name: &str, body: &[u8]) -> Result<RemoteStamp> {
        let resp = self
            .agent
            .request("PUT", &self.url_for(name))
            .set("Authorization", &self.auth)
            .set("Content-Type", "application/octet-stream")
            .send_bytes(body)
            .map_err(Self::map_err)?;

        // 很多服务器在 PUT 的响应里给 ETag；不给就再问一次（多一个往返，好过瞎猜）
        if let Some(etag) = resp.header("etag") {
            let modified = resp.header("last-modified").map(|s| s.to_string());
            return Ok(RemoteStamp {
                // 必须和 PROPFIND 的解析结果同一形态（去引号、去 W/），
                // 否则「刚传完」与「下次看一眼」会得到两个不相等的字符串，
                // 每次都误判成远端有更新，无限下载。
                etag: Some(normalize_etag(etag.trim().to_string())),
                len: body.len() as u64,
                modified,
            });
        }
        match self.stat(name)? {
            Some(s) => Ok(s),
            // 刚 PUT 成功却 PROPFIND 不到：可能是服务器延迟，先按「长度 + 无 ETag」记，
            // 下次同步会因为判不出而重新比对，不会误判成「没变化」
            None => Ok(RemoteStamp { etag: None, len: body.len() as u64, modified: None }),
        }
    }

    /// 建目录。已存在（405）视为成功；父目录不存在（409）时逐级补。
    pub fn ensure_collection(&self) -> Result<()> {
        let segments: Vec<&str> = self
            .base
            .split("://")
            .nth(1)
            .unwrap_or("")
            .split('/')
            .filter(|s| !s.is_empty())
            .collect();
        if segments.is_empty() {
            return Ok(());
        }
        let scheme = self.base.split("://").next().unwrap_or("https");
        let mut acc = format!("{scheme}://{}", segments[0]);
        for seg in segments.iter().skip(1) {
            acc.push('/');
            acc.push_str(&encode_path(seg));
            let resp = self
                .agent
                .request("MKCOL", &acc)
                .set("Authorization", &self.auth)
                .call();
            match resp {
                Ok(_) => {}
                // 405 = 已存在，409 = 父目录还没建（不会发生，因为我们从上往下建）
                Err(ureq::Error::Status(405, _)) | Err(ureq::Error::Status(409, _)) => {}
                Err(e) => return Err(Self::map_err(e)),
            }
        }
        Ok(())
    }

    /// 「能不能用」的一次性检查：目录可 PROPFIND，且凭据有效。
    pub fn probe(&self) -> Result<()> {
        self.stat("").map(|_| ())
    }
}

pub fn encode_path(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for b in name.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                out.push(*b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// 从 PROPFIND 的多路响应里抠出我们关心的三个字段。
///
/// 命名空间前缀在现实中五花八门（`D:`、`d:`、`lp1:`、无前缀），所以按「标签名」找，
/// 且要求前面紧跟 `<` 或 `:`，避免 `getlastmodified` 被 `getlastmodifiedfoo` 命中。
pub fn parse_propfind(body: &str) -> RemoteStamp {
    RemoteStamp {
        etag: extract(body, "getetag").map(normalize_etag),
        len: extract(body, "getcontentlength")
            .and_then(|s| s.trim().parse::<u64>().ok())
            .unwrap_or(0),
        modified: extract(body, "getlastmodified"),
    }
}

fn extract(body: &str, name: &str) -> Option<String> {
    let lower = body.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut from = 0usize;
    while let Some(rel) = lower[from..].find(name) {
        let start = from + rel;
        let prev_ok = start > 0 && matches!(bytes[start - 1], b'<' | b':');
        let after = start + name.len();
        if prev_ok && bytes.get(after) == Some(&b'>') {
            let value_start = after + 1;
            if let Some(end_rel) = lower[value_start..].find("</") {
                let raw = &body[value_start..value_start + end_rel];
                let t = raw.trim();
                if !t.is_empty() {
                    return Some(t.to_string());
                }
                return None;
            }
        }
        from = after;
    }
    None
}

/// ETag 的引号与 `W/` 前缀在不同服务器上不一致，统一去掉再比较。
fn normalize_etag(raw: String) -> String {
    let t = raw.trim();
    let t = t.strip_prefix("W/").or_else(|| t.strip_prefix("w/")).unwrap_or(t);
    t.trim().trim_matches('"').to_string()
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        s.chars().take(n).collect::<String>() + "…"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_namespaced_propfind() {
        let body = r#"<?xml version="1.0" encoding="utf-8"?>
<D:multistatus xmlns:D="DAV:">
  <D:response>
    <D:href>/dav/vaultine/personal.vault</D:href>
    <D:propstat>
      <D:prop>
        <D:getlastmodified>Wed, 21 Oct 2015 07:28:00 GMT</D:getlastmodified>
        <D:getcontentlength>760</D:getcontentlength>
        <D:getetag>"7b1a3c9d"</D:getetag>
      </D:prop>
    </D:propstat>
  </D:response>
</D:multistatus>"#;
        let s = parse_propfind(body);
        assert_eq!(s.len, 760);
        assert_eq!(s.etag.as_deref(), Some("7b1a3c9d"));
        assert_eq!(s.modified.as_deref(), Some("Wed, 21 Oct 2015 07:28:00 GMT"));
    }

    #[test]
    fn parses_unprefixed_and_weak_etag() {
        let body = r#"<multistatus xmlns="DAV:"><response><propstat><prop>
            <getcontentlength>1024</getcontentlength>
            <getetag>W/"abc123"</getetag>
        </prop></propstat></response></multistatus>"#;
        let s = parse_propfind(body);
        assert_eq!(s.len, 1024);
        assert_eq!(s.etag.as_deref(), Some("abc123"));
    }

    #[test]
    fn missing_fields_default_to_zero_and_none() {
        let s = parse_propfind("<multistatus></multistatus>");
        assert_eq!(s.len, 0);
        assert!(s.etag.is_none());
        assert!(s.modified.is_none());
    }

    #[test]
    fn tag_name_must_not_be_a_prefix_of_another() {
        // getlastmodifiedfoo 不该被当成 getlastmodified
        let body = "<getlastmodifiedfoo>x</getlastmodifiedfoo><getlastmodified>Mon</getlastmodified>";
        assert_eq!(parse_propfind(body).modified.as_deref(), Some("Mon"));
    }

    #[test]
    fn encodes_non_ascii_path() {
        assert_eq!(encode_path("个人/personal.vault"), "%E4%B8%AA%E4%BA%BA/personal.vault");
        assert_eq!(encode_path("a b.vault"), "a%20b.vault");
        // 已编码的不重复编码（% 会被再转义，这一条是已知限制：路径里别写 %）
        assert_eq!(encode_path("ok-1_2.3~4"), "ok-1_2.3~4");
    }

    #[test]
    fn rejects_non_http_scheme() {
        assert!(matches!(WebDav::new("ftp://x/y", "u", "p"), Err(SyncError::BadScheme(_))));
        assert!(matches!(WebDav::new("dav.jianguoyun.com", "u", "p"), Err(SyncError::BadUrl(_))));
    }

    #[test]
    fn builds_urls_without_double_slash() {
        let d = WebDav::new("https://x.com/dav/mine/", "u", "p").unwrap();
        assert_eq!(d.url_for("personal.vault"), "https://x.com/dav/mine/personal.vault");
        assert_eq!(d.url_for(""), "https://x.com/dav/mine");
    }
}