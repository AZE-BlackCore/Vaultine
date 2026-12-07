//! 泄露检测：Have I Been Pwned 的 Pwned Passwords Range API。
//!
//! 走 k-anonymity：本地算 SHA-1，只把**摘要的前 5 个十六进制字符**发出去，
//! 服务端回这个前缀下约 800 个后缀与各自出现次数，本地再比对。
//! 完整密码、完整摘要都不出本机，服务端也无法从 5 个字符反推任何具体密码。
//!
//! 只在这一层做网络请求：`vault_core` 保持纯离线，方便单独测试与复用。

use sha1::{Digest, Sha1};
use std::collections::HashMap;
use std::time::Duration;

const API: &str = "https://api.pwnedpasswords.com/range/";
const UA: &str = "Vaultine/0.1.0 (+https://gitcode.com/AZE-BlackCore/Vaultine)";

/// 大写十六进制 SHA-1，与 HIBP 的格式一致。
pub fn sha1_hex(pwd: &str) -> String {
    let mut h = Sha1::new();
    h.update(pwd.as_bytes());
    let digest = h.finalize();
    let mut out = String::with_capacity(40);
    for b in digest {
        out.push_str(&format!("{b:02X}"));
    }
    out
}

/// 从 range 响应里取指定后缀的出现次数；0 表示该密码没出现在已泄露数据集里。
///
/// 响应每行形如 `0018A45C4D1DEF81644B54AB7F969B88D65:1`，大小写不敏感。
pub fn parse_range(body: &str, suffix: &str) -> u32 {
    for line in body.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((hashed, count)) = line.split_once(':') else {
            continue;
        };
        if hashed.trim().eq_ignore_ascii_case(suffix) {
            return count.trim().parse().unwrap_or(0);
        }
    }
    0
}

/// 批量检查：返回 `(entry_id, 出现次数)`，只包含真的命中过的条目，按次数降序。
///
/// 相同前缀只请求一次——同一批密码常常共用前缀与否并不重要，
/// 但去重能避免一条库几十个条目时打几十个请求。
pub fn check(items: &[(String, String)]) -> Result<Vec<(String, u32)>, String> {
    let mut groups: HashMap<String, Vec<(usize, String)>> = HashMap::new();
    for (i, (_, pwd)) in items.iter().enumerate() {
        if pwd.is_empty() {
            continue;
        }
        let digest = sha1_hex(pwd);
        groups
            .entry(digest[..5].to_string())
            .or_default()
            .push((i, digest[5..].to_string()));
    }
    if groups.is_empty() {
        return Ok(Vec::new());
    }

    // 同一处 TLS 约定：ureq 2.x 不会自动启用后端，必须显式传 connector
    let tls = native_tls::TlsConnector::builder()
        .build()
        .map_err(|e| format!("初始化 TLS 失败：{e}"))?;
    let agent = ureq::AgentBuilder::new()
        .tls_connector(std::sync::Arc::new(tls))
        .timeout_connect(Duration::from_secs(8))
        .timeout(Duration::from_secs(20))
        .user_agent(UA)
        .build();

    let mut hits = Vec::new();
    for (prefix, list) in groups {
        let body = agent
            .get(&format!("{API}{prefix}"))
            .call()
            .map_err(|e| match e {
                ureq::Error::Status(code, _) => format!("泄露库返回 HTTP {code}"),
                ureq::Error::Transport(t) => format!("连不上泄露库：{t}"),
            })?
            .into_string()
            .map_err(|e| format!("读取泄露库响应失败：{e}"))?;

        for (idx, suffix) in list {
            let count = parse_range(&body, &suffix);
            if count > 0 {
                hits.push((items[idx].0.clone(), count));
            }
        }
    }

    hits.sort_by(|a, b| b.1.cmp(&a.1));
    Ok(hits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha1_matches_known_vector() {
        // SHA-1("password") 的公开测试向量
        assert_eq!(sha1_hex("password"), "5BAA61E4C9B93F3F0682250B6CF8331B7EE68FD8");
        assert_eq!(sha1_hex("").len(), 40);
    }

    #[test]
    fn parse_range_handles_case_and_noise() {
        let body = "0018A45C4D1DEF81644B54AB7F969B88D65:1\r\n\
                    00D4F6E8FA6EECAD2A3AA415EEC418D38EC:0\r\n\
                    011053FD0102E94D6AE2F8B83D76FAF94F6:42\r\n";
        assert_eq!(parse_range(body, "011053FD0102E94D6AE2F8B83D76FAF94F6"), 42);
        // 小写也要能命中
        assert_eq!(parse_range(body, "0018a45c4d1def81644b54ab7f969b88d65"), 1);
        assert_eq!(parse_range(body, "FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF"), 0);
        assert_eq!(parse_range("", "ABC"), 0);
    }

    #[test]
    fn empty_passwords_are_skipped_without_network() {
        // 没有密码时不能发请求，也不能报错
        let items = vec![("a".to_string(), String::new())];
        assert!(check(&items).unwrap().is_empty());
    }
}