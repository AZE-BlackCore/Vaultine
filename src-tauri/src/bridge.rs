//! 浏览器桥：命名管道服务端，是浏览器扩展能碰到的唯一入口。
//!
//! 三条不可让步的规则写在这个文件里：
//!
//! 1. **每个请求先验 token**。命名管道的默认安全描述符对本机其他用户也是开放的，
//!    光靠管道名挡不住同机另一个账户；token 只在当前用户可读的小文件里，且每次启动更换。
//! 2. **`fill` 与 `totp` 必须重新校验 origin**。扩展报上来的 `entry_id` 不能信——
//!    它可能被页面脚本喂了一个任意 id，那正是「钓鱼页把整库导走」的路径。
//! 3. **`save` 不直接写库**。它只把请求排进确认队列，由用户在桌面端窗口里点确认才落库。
//!    否则任何页面都能往库里塞一条伪造的「你的 xx 账号」，把真条目挤掉。

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use interprocess::local_socket::{prelude::*, GenericNamespaced, ListenerOptions};
use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};
use vault_bridge::{Envelope, Op, Request, Response, SOCKET_NAME};
use vault_core::match_url::{match_entries, match_entry, parse_site};
use vault_core::{Entry, Vault};

use crate::AppState;

/// 同一 origin 每分钟允许的取密码 / 取验证码次数。
/// 定 10 而不是 60：正常用户一分钟手动填两次已经算多，被脚本刷时这个闸能立刻看出来。
const RATE_LIMIT_PER_MINUTE: usize = 10;

/// 生成密码的配额，比取密码宽得多。理由：生成不返回任何已存秘密，被刷的代价只是
/// 几十微秒的 CSPRNG；而用户在注册页连点「换一个」十几次是正常行为，
/// 用 10 次/分钟的闸会让人以为功能坏了。
const GENERATE_PER_MINUTE: usize = 60;

/// 保存确认的等待上限。超过就放弃，让扩展显示「桌面端没有响应」，
/// 而不是把请求一直挂在内存里等一个可能永远不来的点击。
const SAVE_CONFIRM_TIMEOUT: Duration = Duration::from_secs(60);

/// 待确认的保存请求。一次只允许一个：两个请求同时弹两个框，用户根本分不清哪个是哪来的。
pub struct BridgeState {
    pending: Mutex<Option<PendingSave>>,
    signal: Condvar,
    /// origin → 最近一分钟内的调用时间点，用于限速
    hits: Mutex<HashMap<String, Vec<Instant>>>,
}

struct PendingSave {
    rid: String,
    answer: Option<bool>,
}

impl BridgeState {
    fn new() -> Self {
        Self {
            pending: Mutex::new(None),
            signal: Condvar::new(),
            hits: Mutex::new(HashMap::new()),
        }
    }

    /// 记一次敏感调用，超限返回 false。窗口按滑动 60 秒算。
    fn allow(&self, origin: &str) -> bool {
        self.allow_n(origin, RATE_LIMIT_PER_MINUTE)
    }

    /// 同上，但配额可指定。生成密码走自己的配额，不占用填充的额度——
    /// 两条路径的敏感度差一个数量级，共用一个桶会让「生成一次再填一次」互相挤。
    fn allow_n(&self, key: &str, limit: usize) -> bool {
        let Ok(mut map) = self.hits.lock() else { return false };
        let now = Instant::now();
        let list = map.entry(key.to_string()).or_default();
        list.retain(|t| now.duration_since(*t) < Duration::from_secs(60));
        if list.len() >= limit {
            return false;
        }
        list.push(now);
        true
    }

    /// 前端确认后回填结果。
    pub fn confirm(&self, rid: &str, accept: bool) -> bool {
        let Ok(mut guard) = self.pending.lock() else { return false };
        match guard.as_mut() {
            Some(p) if p.rid == rid => {
                p.answer = Some(accept);
                self.signal.notify_all();
                true
            }
            _ => false,
        }
    }
}

#[derive(Serialize, Clone)]
struct SavePrompt {
    rid: String,
    host: String,
    url: String,
    username: String,
    title: String,
    /// 同站点同账号已存在时给出它的 id 与标题，前端据此显示「将更新」而不是「将新建」
    existing_id: Option<String>,
    existing_title: Option<String>,
}

/// 启动监听。失败只打日志：浏览器集成是可选能力，不能因为它起不来就让整个应用崩掉。
///
/// 注意：`write_token` 里的 `restrict_token_acl` 会同步起一个 `icacls` 子进程，
/// 实测 ~600ms。之前它在 `setup` 里同步跑，直接把这 600ms 加在首帧之前；
/// 现在整段挪进工作线程，token 与监听都就绪后扩展才连得上，语义不变。
pub fn start(app: AppHandle) {
    app.manage(BridgeState::new());

    std::thread::spawn(move || {
        if let Err(e) = write_token() {
            eprintln!("浏览器桥未启动：写 token 失败：{e}");
            return;
        }
        let name = match SOCKET_NAME.to_ns_name::<GenericNamespaced>() {
            Ok(n) => n,
            Err(e) => {
                eprintln!("管道名非法：{e}");
                return;
            }
        };
        let listener = match ListenerOptions::new().name(name).create_sync() {
            Ok(l) => l,
            Err(e) => {
                eprintln!("浏览器桥监听失败：{e}");
                return;
            }
        };
        for conn in listener.incoming() {
            match conn {
                Ok(stream) => {
                    let app = app.clone();
                    std::thread::spawn(move || {
                        if let Err(e) = serve(stream, &app) {
                            eprintln!("桥连接结束：{e}");
                        }
                    });
                }
                Err(e) => eprintln!("接受桥连接失败：{e}"),
            }
        }
    });
}

/// 生成并落盘 token。每次启动重新生成，旧文件直接覆盖——
/// 上一进程的 token 在新进程里没有任何用处。
fn write_token() -> Result<(), String> {
    let path = vault_bridge::token_path().ok_or("找不到 LOCALAPPDATA")?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let raw = vault_crypto::random_bytes::<32>().map_err(|e| e.to_string())?;
    let hex: String = raw.iter().map(|b| format!("{b:02x}")).collect();
    std::fs::write(&path, hex).map_err(|e| e.to_string())?;
    restrict_token_acl(&path);
    Ok(())
}

#[cfg(windows)]
fn restrict_token_acl(path: &std::path::Path) {
    use std::os::windows::process::CommandExt;
    let Some(user) = std::env::var("USERNAME").ok().filter(|s| !s.is_empty()) else { return };
    let _ = std::process::Command::new("icacls")
        .arg(path)
        .arg("/inheritance:r")
        .arg("/grant:r")
        .arg(format!("{user}:F"))
        .creation_flags(0x0800_0000)
        .status();
}

#[cfg(not(windows))]
fn restrict_token_acl(_path: &std::path::Path) {}

fn serve(stream: interprocess::local_socket::Stream, app: &AppHandle) -> Result<(), String> {
    // `&Stream` 本身就实现了 Read + Write，不必 split（split 已废弃且不保证半关闭语义）
    let mut reader = BufReader::new(&stream);
    let mut line = String::new();
    let n = reader.read_line(&mut line).map_err(|e| e.to_string())?;
    if n == 0 {
        return Ok(());
    }

    let resp = match serde_json::from_str::<Envelope>(&line) {
        Ok(env) => {
            if !token_matches(&env.token) {
                Response::err(env.req.id, "bad_token", "凭据不匹配，请重启桌面端后重试")
            } else {
                dispatch(app, env.req)
            }
        }
        Err(e) => Response::err("", "bad_request", format!("请求无法解析：{e}")),
    };

    let mut body = serde_json::to_string(&resp).map_err(|e| e.to_string())?;
    body.push('\n');
    let mut out = &stream;
    out.write_all(body.as_bytes()).map_err(|e| e.to_string())?;
    out.flush().map_err(|e| e.to_string())
}

fn token_matches(given: &str) -> bool {
    let Some(path) = vault_bridge::token_path() else { return false };
    let Ok(expected) = std::fs::read_to_string(path) else { return false };
    let expected = expected.trim();
    if expected.is_empty() || given.len() != expected.len() {
        return false;
    }
    // 常量时间比较：token 泄漏的代价是这个用户整库，别给它留计时侧信道
    let mut diff = 0u8;
    for (a, b) in expected.as_bytes().iter().zip(given.as_bytes()) {
        diff |= a ^ b;
    }
    diff == 0
}

fn dispatch(app: &AppHandle, req: Request) -> Response {
    let id = req.id.clone();
    match req.op {
        Op::Ping => Response::ok(id, json!({ "pong": true, "version": vault_bridge::PROTO_VERSION })),
        Op::Status => match status(app) {
            Ok(v) => Response::ok(id, v),
            Err((code, msg)) => Response::err(id, &code, msg),
        },
        Op::Match { url } => match do_match(app, &url) {
            Ok(v) => Response::ok(id, v),
            Err((code, msg)) => Response::err(id, &code, msg),
        },
        Op::Fill { url, entry_id } => match do_fill(app, &url, &entry_id) {
            Ok(v) => Response::ok(id, v),
            Err((code, msg)) => Response::err(id, &code, msg),
        },
        Op::Totp { url, entry_id } => match do_totp(app, &url, &entry_id) {
            Ok(v) => Response::ok(id, v),
            Err((code, msg)) => Response::err(id, &code, msg),
        },
        Op::Save { url, username, password, title } => {
            match do_save(app, &url, &username, &password, title.as_deref()) {
                Ok(v) => Response::ok(id, v),
                Err((code, msg)) => Response::err(id, &code, msg),
            }
        }
        Op::Generate { url, length, upper, lower, digits, symbols } => {
            let spec = vault_core::GenSpec {
                length: length.unwrap_or(vault_core::generator::DEFAULT_LEN),
                upper: upper.unwrap_or(true),
                lower: lower.unwrap_or(true),
                digits: digits.unwrap_or(true),
                symbols: symbols.unwrap_or(true),
            };
            match do_generate(app, url.as_deref(), &spec) {
                Ok(v) => Response::ok(id, v),
                Err((code, msg)) => Response::err(id, &code, msg),
            }
        }
    }
}

type Fail = (String, String);

fn fail(code: &str, msg: impl Into<String>) -> Fail {
    (code.to_string(), msg.into())
}

/// 统一入口：解析出站点，未解锁就返回 `locked`（扩展据此显示「去桌面端解锁」）。
fn with_unlocked<T>(
    app: &AppHandle,
    url: &str,
    f: impl FnOnce(&Vault, vault_core::Site) -> Result<T, Fail>,
) -> Result<T, Fail> {
    let site = parse_site(url).ok_or_else(|| fail("bad_url", "只支持 http / https 页面"))?;
    let state = app.state::<AppState>();
    let guard = state.vault.lock().map_err(|_| fail("internal", "状态锁失效"))?;
    let vault = guard.as_ref().ok_or_else(|| fail("locked", "保险库尚未加载"))?;
    if !vault.meta().unlocked {
        return Err(fail("locked", "保险库已锁定，请在 Vaultine 桌面端解锁"));
    }
    f(vault, site)
}

fn status(app: &AppHandle) -> Result<serde_json::Value, Fail> {
    let state = app.state::<AppState>();
    let guard = state.vault.lock().map_err(|_| fail("internal", "状态锁失效"))?;
    let exists = Vault::exists(&state.vault_path);
    let (unlocked, count) = match guard.as_ref() {
        Some(v) => {
            let m = v.meta();
            (m.unlocked, m.entry_count)
        }
        None => (false, 0),
    };
    Ok(json!({
        "exists": exists,
        "unlocked": unlocked,
        "count": count,
        "version": env!("CARGO_PKG_VERSION"),
    }))
}

fn do_match(app: &AppHandle, url: &str) -> Result<serde_json::Value, Fail> {
    with_unlocked(app, url, |vault, site| {
        let entries = vault.entries().map_err(|e| fail("internal", e.to_string()))?;
        let hits = match_entries(entries, url);
        Ok(json!({
            "host": site.host,
            // 未加密页面上仍给结果（用户已明确要求允许），但这个标记必须传到界面上
            "insecure": site.insecure,
            "matches": hits,
        }))
    })
}

fn do_fill(app: &AppHandle, url: &str, entry_id: &str) -> Result<serde_json::Value, Fail> {
    // 限速放在 origin 校验之前：否则一个钓鱼页可以拿随机 id 无限试，试出存在性
    let state = app.state::<BridgeState>();
    let origin = parse_site(url).map(|s| s.host).ok_or_else(|| fail("bad_url", "只支持 http / https 页面"))?;
    if !state.allow(&origin) {
        return Err(fail("rate_limited", "该站点请求过于频繁，请稍后再试"));
    }

    with_unlocked(app, url, |vault, site| {
        let entry = vault.get(entry_id).map_err(|_| fail("not_found", "条目不存在"))?;
        let level = match_entry(entry, &site)
            .ok_or_else(|| fail("origin_mismatch", "该条目不属于当前网站，已拒绝填充"))?;
        Ok(json!({
            "username": entry.username,
            "password": entry.password,
            "has_totp": entry.totp_secret.as_deref().map(|s| !s.is_empty()).unwrap_or(false),
            "level": level,
            "insecure": site.insecure,
        }))
    })
}

fn do_totp(app: &AppHandle, url: &str, entry_id: &str) -> Result<serde_json::Value, Fail> {
    let state = app.state::<BridgeState>();
    let origin = parse_site(url).map(|s| s.host).ok_or_else(|| fail("bad_url", "只支持 http / https 页面"))?;
    if !state.allow(&origin) {
        return Err(fail("rate_limited", "该站点请求过于频繁，请稍后再试"));
    }

    with_unlocked(app, url, |vault, site| {
        let entry = vault.get(entry_id).map_err(|_| fail("not_found", "条目不存在"))?;
        match_entry(entry, &site).ok_or_else(|| fail("origin_mismatch", "该条目不属于当前网站"))?;
        match vault.totp(entry_id).map_err(|e| fail("internal", e.to_string()))? {
            Some((code, remaining)) => Ok(json!({ "code": code, "remaining": remaining })),
            None => Err(fail("no_totp", "该条目没有配置验证码")),
        }
    })
}

/// 生成密码。**不检查解锁状态**：这里不碰保险库，只调 CSPRNG，
/// 锁定（用户离开座位）时不给生成没有任何安全收益，却会让注册流程卡住。
///
/// 关键点是返回值里只有「刚生成的这一串」，没有任何库里已有的东西——
/// 所以即使被恶意页面刷，它也拿不到比自己在本地 random 更多的东西。
fn do_generate(app: &AppHandle, url: Option<&str>, spec: &vault_core::GenSpec) -> Result<serde_json::Value, Fail> {
    let host = url.and_then(parse_site).map(|s| s.host).unwrap_or_else(|| "unknown".to_string());
    let state = app.state::<BridgeState>();
    if !state.allow_n(&format!("gen:{host}"), GENERATE_PER_MINUTE) {
        return Err(fail("rate_limited", "生成过于频繁，请稍后再试"));
    }
    let password = vault_core::generate(spec).map_err(|e| fail("internal", e.to_string()))?;
    Ok(json!({
        "password": password,
        "length": password.chars().count(),
        "pool": spec.pool_len(),
        // 界面用它显示「约 xx bit」，只是个相对参考，不是安全承诺
        "bits": spec.bits().round() as i64,
        "host": host,
    }))
}

fn do_save(
    app: &AppHandle,
    url: &str,
    username: &str,
    password: &str,
    title: Option<&str>,
) -> Result<serde_json::Value, Fail> {
    if password.is_empty() {
        return Err(fail("bad_request", "密码为空，未提交保存"));
    }
    let site = parse_site(url).ok_or_else(|| fail("bad_url", "只支持 http / https 页面"))?;

    // 先查有没有同一站点 + 同一账号的条目，让用户在确认框里看到「将更新」而不是「将新建」
    let (existing_id, existing_title, title_to_use) = {
        let state = app.state::<AppState>();
        let guard = state.vault.lock().map_err(|_| fail("internal", "状态锁失效"))?;
        let vault = guard.as_ref().ok_or_else(|| fail("locked", "保险库尚未加载"))?;
        if !vault.meta().unlocked {
            return Err(fail("locked", "保险库已锁定，请在 Vaultine 桌面端解锁"));
        }
        let entries = vault.entries().map_err(|e| fail("internal", e.to_string()))?;
        let hit = entries.iter().find(|e| {
            e.username == username && match_entry(e, &site).is_some()
        });
        (
            hit.map(|e| e.id.clone()),
            hit.map(|e| e.title.clone()),
            title.map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).unwrap_or_else(|| site.host.clone()),
        )
    };

    let bridgestate = app.state::<BridgeState>();
    let rid = uuid::Uuid::new_v4().to_string();
    {
        let mut guard = bridgestate.pending.lock().map_err(|_| fail("internal", "状态锁失效"))?;
        if guard.is_some() {
            return Err(fail("busy", "已有一个保存请求正在桌面端等待确认"));
        }
        *guard = Some(PendingSave { rid: rid.clone(), answer: None });
    }

    let prompt = SavePrompt {
        rid: rid.clone(),
        host: site.host.clone(),
        url: url.to_string(),
        username: username.to_string(),
        title: title_to_use,
        existing_id: existing_id.clone(),
        existing_title,
    };
    // 事件发不出去（窗口不在）就别等了
    if app.emit("bridge-save-request", prompt).is_err() {
        clear_pending(&bridgestate);
        return Err(fail("no_window", "桌面端窗口不可用，无法确认保存"));
    }
    // 把窗口顶出来：用户在浏览器里点保存，得能看见确认框
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }

    let accepted = {
        let mut guard = bridgestate.pending.lock().map_err(|_| fail("internal", "状态锁失效"))?;
        let deadline = Instant::now() + SAVE_CONFIRM_TIMEOUT;
        loop {
            match guard.as_ref().and_then(|p| p.answer) {
                Some(a) => break Some(a),
                None => {
                    let now = Instant::now();
                    if now >= deadline {
                        break None;
                    }
                    let (g, timeout) = bridgestate
                        .signal
                        .wait_timeout(guard, deadline - now)
                        .map_err(|_| fail("internal", "等待确认失败"))?;
                    guard = g;
                    if timeout.timed_out() && guard.as_ref().and_then(|p| p.answer).is_none() {
                        break None;
                    }
                }
            }
        }
    };
    clear_pending(&bridgestate);

    match accepted {
        Some(true) => {}
        Some(false) => return Err(fail("cancelled", "用户取消了保存")),
        None => return Err(fail("timeout", "等待确认超时，请重新在浏览器里点保存")),
    }

    // 用户确认后才动库。密码以扩展传来的为准（那是用户刚在网页里输入的）
    let state = app.state::<AppState>();
    let mut guard = state.vault.lock().map_err(|_| fail("internal", "状态锁失效"))?;
    let vault = guard.as_mut().ok_or_else(|| fail("locked", "保险库已锁定"))?;

    let saved_id = match existing_id {
        Some(id) => {
            let mut entry = vault.get(&id).cloned().map_err(|e| fail("internal", e.to_string()))?;
            entry.password = password.to_string();
            entry.revision = entry.revision.saturating_add(1);
            entry.updated_at = vault_core::now_secs();
            let id = vault.upsert(entry).map_err(|e| fail("internal", e.to_string()))?;
            json!({ "updated": true, "id": id })
        }
        None => {
            let mut entry = Entry::new(site.host.clone(), username, password);
            entry.url = format!("{}://{}", if site.insecure { "http" } else { "https" }, site.host);
            let id = vault.upsert(entry).map_err(|e| fail("internal", e.to_string()))?;
            json!({ "updated": false, "id": id })
        }
    };

    // 让界面立刻反映新增/更新的条目
    let _ = app.emit("vault-changed", json!({ "source": "browser-bridge" }));
    Ok(saved_id)
}

fn clear_pending(state: &BridgeState) {
    if let Ok(mut g) = state.pending.lock() {
        *g = None;
    }
}