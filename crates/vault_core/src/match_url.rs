//! 网址匹配：判断「哪个条目属于当前页面」。
//!
//! 这里唯一重要的事是**别把别人的站点判成自己家**。所以匹配基于 Public Suffix List 算出的
//! registrable domain（eTLD+1），不用「字符串包含」或「后缀相同」这类启发式：
//!
//! - `https://github.com.evil.com/login` 的 registrable domain 是 `evil.com`，
//!   因此不会被 `github.com` 的条目匹配到（`contains("github.com")` 就会，这是标准钓鱼放大器）；
//! - `a.example.co.uk` 与 `b.example.co.uk` 同属 `example.co.uk`（同一站），
//!   而 `foo.co.uk` 与 `bar.co.uk` 不是——只有后缀表知道 `co.uk` 是公共后缀。
//!
//! 匹配分两级：host 完全相同为 `exact`，仅 registrable domain 相同（子域差异）为 `sibling`。
//! `sibling` 不自动填，交给界面让用户确认——同一站点不同子域可能是完全不同的系统。

use serde::Serialize;

use crate::model::Entry;

/// 页面地址解析结果。只在内部使用，不对外序列化。
#[derive(Debug, Clone, PartialEq)]
pub struct Site {
    pub host: String,
    /// registrable domain；IP 地址或无法判定的 host 为 `None`
    pub domain: Option<String>,
    /// 页面是否未加密。`http` 页面仍允许匹配（用户已明确要求允许），
    /// 但要把这件事传到界面上，不能静默。
    pub insecure: bool,
}

/// 匹配等级。序列化成小写字符串，前端直接判断。
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum MatchLevel {
    /// host 完全相同：可以直接提供一键填充
    Exact,
    /// 只是同一个 registrable domain 下的不同子域
    Sibling,
}

/// 返回给浏览器插件的条目摘要。**不含密码**——密码只有 `fill` 那一步才给。
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct SiteMatch {
    pub id: String,
    pub title: String,
    pub username: String,
    pub has_totp: bool,
    pub favorite: bool,
    pub level: MatchLevel,
}

/// 判断 host 是否是 IP 字面量。
///
/// 必须判：`psl::domain_str` 不认识 IP，`192.168.1.10` 会被它算成 `1.10`——
/// 于是所有 `x.x.1.10` 形式的地址都会互相「同站」，这是纯错误的匹配。
fn is_ip_literal(host: &str) -> bool {
    if host.starts_with('[') {
        return true; // IPv6 方括号形态
    }
    let parts: Vec<&str> = host.split('.').collect();
    parts.len() == 4
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.len() <= 3 && p.chars().all(|c| c.is_ascii_digit()))
        && parts.iter().all(|p| p.parse::<u16>().map(|n| n <= 255).unwrap_or(false))
}

/// 解析页面地址。只认 `http` / `https`；其余协议（`file:`、`data:`、`chrome-extension:` 等）返回 `None`。
///
/// 手写解析而不引 `url` crate：这里只需要 host 与协议，而且必须对「带 userinfo」这类
/// 可疑形态保持警惕（`https://github.com@evil.com` 的真实 host 是 `evil.com`）。
pub fn parse_site(input: &str) -> Option<Site> {
    let raw = input.trim();
    let (scheme, rest) = match raw.split_once("://") {
        Some((s, r)) => (s.to_ascii_lowercase(), r),
        None => {
            // 没有协议头时按 https 处理，插件传裸域名也能用。
            // 但含冒号的一律拒绝：`data:`、`javascript:`、`mailto:` 都落在这一支，
            // 把 `data:text/html,...` 当域名会让它匹配到同名条目。
            if raw.contains(':') || raw.contains(' ') || raw.contains('<') || raw.contains('>') {
                return None;
            }
            ("https".to_string(), raw)
        }
    };
    if scheme != "http" && scheme != "https" {
        return None;
    }

    // authority 到第一个 '/'、'?'、'#' 为止
    let authority = rest
        .split(|c| c == '/' || c == '?' || c == '#')
        .next()
        .unwrap_or("");
    // 去掉 userinfo：最后一段 '@' 之后才是 host，`https://a@b@evil.com` 的 host 是 evil.com
    let host_port = authority.rsplit_once('@').map(|(_, h)| h).unwrap_or(authority);
    // 去掉端口：IPv6 放在方括号里，这里只处理常规形态
    let host = if host_port.starts_with('[') {
        host_port.split(']').next().map(|s| format!("{s}]")).unwrap_or_default()
    } else {
        host_port.split(':').next().unwrap_or("").to_string()
    };

    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host).to_string();
    if host.is_empty() {
        return None;
    }

    let domain = if is_ip_literal(&host) {
        None
    } else {
        psl::domain_str(&host).map(|d| d.to_string())
    };
    Some(Site { host, domain, insecure: scheme == "http" })
}

/// 单个条目与页面地址的匹配等级，取该条目所有入口里最强的一个。
pub fn match_entry(entry: &Entry, site: &Site) -> Option<MatchLevel> {
    let mut best: Option<MatchLevel> = None;
    for candidate in entry.all_urls() {
        let Some(target) = parse_site(&candidate) else { continue };
        let level = if target.host == site.host {
            Some(MatchLevel::Exact)
        } else {
            match (&target.domain, &site.domain) {
                (Some(a), Some(b)) if a == b => Some(MatchLevel::Sibling),
                _ => None,
            }
        };
        match level {
            Some(l) => {
                // Exact < Sibling 的排序由 enum 顺序保证，取更强者
                best = Some(match best {
                    Some(prev) if prev <= l => prev,
                    _ => l,
                });
            }
            None => continue,
        }
    }
    best
}

/// 列出该页面对应的条目。`exact` 在前，同级按「收藏优先、标题字典序」排。
pub fn match_entries(entries: &[Entry], page_url: &str) -> Vec<SiteMatch> {
    let Some(site) = parse_site(page_url) else { return Vec::new() };

    let mut hits: Vec<SiteMatch> = entries
        .iter()
        .filter_map(|e| {
            let level = match_entry(e, &site)?;
            Some(SiteMatch {
                id: e.id.clone(),
                title: e.title.clone(),
                username: e.username.clone(),
                has_totp: e.totp_secret.as_deref().map(|s| !s.is_empty()).unwrap_or(false),
                favorite: e.favorite,
                level,
            })
        })
        .collect();

    hits.sort_by(|a, b| {
        a.level
            .cmp(&b.level)
            .then_with(|| b.favorite.cmp(&a.favorite))
            .then_with(|| a.title.cmp(&b.title))
    });
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(url: &str) -> Entry {
        let mut e = Entry::new("站点", "user", "pass");
        e.url = url.to_string();
        e
    }

    #[test]
    fn exact_host_matches() {
        let site = parse_site("https://github.com/login?x=1").unwrap();
        assert_eq!(site.host, "github.com");
        assert_eq!(match_entry(&entry("https://github.com"), &site), Some(MatchLevel::Exact));
    }

    #[test]
    fn phishing_subdomain_is_not_matched() {
        // 关键用例：github.com.evil.com 属于 evil.com，不能匹配 github.com 的条目
        let site = parse_site("https://github.com.evil.com/login").unwrap();
        assert_eq!(site.domain.as_deref(), Some("evil.com"));
        assert_eq!(match_entry(&entry("https://github.com"), &site), None);
    }

    #[test]
    fn sibling_subdomain_matches_weakly() {
        let site = parse_site("https://gist.github.com/abc").unwrap();
        assert_eq!(match_entry(&entry("https://github.com"), &site), Some(MatchLevel::Sibling));
    }

    #[test]
    fn public_suffix_is_respected() {
        // co.uk 是公共后缀：两个不同站点，不能互相匹配
        let a = parse_site("https://a.example.co.uk").unwrap();
        let b = parse_site("https://b.example.co.uk").unwrap();
        assert_eq!(a.domain.as_deref(), Some("example.co.uk"));
        assert_eq!(match_entry(&entry("https://foo.co.uk"), &a), None);
        assert_eq!(match_entry(&entry("https://b.example.co.uk"), &a), Some(MatchLevel::Sibling));
        assert_eq!(match_entry(&entry("https://foo.bar.co.uk"), &b), None);
    }

    #[test]
    fn different_sites_do_not_match() {
        let site = parse_site("https://gitlab.com").unwrap();
        assert_eq!(match_entry(&entry("https://github.com"), &site), None);
    }

    #[test]
    fn www_prefix_is_normalized() {
        let site = parse_site("https://www.github.com").unwrap();
        assert_eq!(site.host, "github.com");
        assert_eq!(match_entry(&entry("https://github.com"), &site), Some(MatchLevel::Exact));
    }

    #[test]
    fn http_page_matches_but_is_flagged_insecure() {
        let site = parse_site("http://example.com/login").unwrap();
        assert!(site.insecure);
        assert_eq!(match_entry(&entry("https://example.com"), &site), Some(MatchLevel::Exact));
    }

    #[test]
    fn port_is_ignored() {
        let site = parse_site("https://example.com:8443/x").unwrap();
        assert_eq!(site.host, "example.com");
        assert_eq!(match_entry(&entry("https://example.com"), &site), Some(MatchLevel::Exact));
    }

    #[test]
    fn userinfo_cannot_spoof_host() {
        // 真实 host 是 evil.com，不是 github.com
        let site = parse_site("https://github.com@evil.com/").unwrap();
        assert_eq!(site.host, "evil.com");
        assert_eq!(match_entry(&entry("https://github.com"), &site), None);
    }

    #[test]
    fn unsupported_schemes_are_rejected() {
        assert!(parse_site("file:///C:/secret.html").is_none());
        assert!(parse_site("chrome-extension://abc/popup.html").is_none());
        assert!(parse_site("data:text/html,<h1>x").is_none());
    }

    #[test]
    fn ip_address_matches_exactly_only() {
        let site = parse_site("http://192.168.1.10:8080/admin").unwrap();
        assert_eq!(site.host, "192.168.1.10");
        assert_eq!(site.domain, None);
        assert_eq!(match_entry(&entry("http://192.168.1.10"), &site), Some(MatchLevel::Exact));
        assert_eq!(match_entry(&entry("http://192.168.1.11"), &site), None);
    }

    #[test]
    fn extra_urls_are_used_for_matching() {
        let mut e = entry("https://console.aws.amazon.com");
        e.urls = vec!["https://signin.aws.amazon.com".into()];
        let site = parse_site("https://signin.aws.amazon.com/v2").unwrap();
        assert_eq!(match_entry(&e, &site), Some(MatchLevel::Exact));
        assert_eq!(e.all_urls().len(), 2);
    }

    #[test]
    fn results_are_sorted_and_deduplicated() {
        let mut exact = entry("https://example.com");
        exact.title = "B 站".to_string();
        let mut sib = entry("https://example.com");
        sib.title = "A 站".to_string();
        sib.url = "https://sub.example.com".into();
        let site = "https://example.com";
        let hits = match_entries(&[sib, exact], site);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].level, MatchLevel::Exact);
        assert_eq!(hits[1].level, MatchLevel::Sibling);
    }
}