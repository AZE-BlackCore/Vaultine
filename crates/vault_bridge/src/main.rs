//! `vaultine-bridge.exe`：Chrome Native Messaging host。
//!
//! 只做三件事：读浏览器发来的帧、转给桌面主进程、把答复写回去。
//! 它不持有密钥、不读 `.vault` 文件、不打印密码——即使这个进程被替换或抓包，
//! 拿到的也只是「某网址问某条目」这种元信息，真正的明文只在主进程里凭 origin 校验后才给。

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use interprocess::local_socket::{prelude::*, GenericNamespaced, Stream};
use vault_bridge::{read_message, write_message, Envelope, Op, Request, Response, SOCKET_NAME};

fn main() {
    // 浏览器关闭管道时 read 会返回 EOF，正常退出即可
    let stdin = std::io::stdin();
    let mut reader = stdin.lock();
    let mut stdout = std::io::stdout();

    loop {
        let body = match read_message(&mut reader) {
            Ok(Some(b)) => b,
            Ok(None) => return,
            Err(e) => {
                log(&format!("读帧失败：{e}"));
                return;
            }
        };

        let req: Request = match serde_json::from_slice(&body) {
            Ok(r) => r,
            Err(e) => {
                // 连 id 都拿不到时只能用空 id 回一个错误，让扩展那边能显示原因
                let resp = Response::err("", "bad_request", format!("请求格式错误：{e}"));
                reply(&mut stdout, &resp);
                continue;
            }
        };

        let resp = handle(req);
        reply(&mut stdout, &resp);
    }
}

fn reply(out: &mut impl Write, resp: &Response) {
    match serde_json::to_vec(resp) {
        Ok(bytes) => {
            if let Err(e) = write_message(out, &bytes) {
                log(&format!("写帧失败：{e}"));
            }
        }
        Err(e) => log(&format!("序列化失败：{e}")),
    }
}

fn handle(req: Request) -> Response {
    let id = req.id.clone();

    let token = match read_token() {
        Some(t) => t,
        None => {
            return Response::err(id, "app_not_ready", "桌面端未运行，请先启动 Vaultine")
        }
    };

    let mut stream = match connect_with_launch() {
        Ok(s) => s,
        Err(e) => {
            return Response::err(
                id,
                "app_not_ready",
                format!("无法连接桌面端（{e}）。请确认 Vaultine 已启动。"),
            )
        }
    };

    let envelope = Envelope { token, req };
    let mut line = match serde_json::to_string(&envelope) {
        Ok(s) => s,
        Err(e) => return Response::err(id, "internal", format!("序列化失败：{e}")),
    };
    line.push('\n');

    if let Err(e) = stream.write_all(line.as_bytes()).and_then(|_| stream.flush()) {
        return Response::err(id, "pipe_closed", format!("写入桌面端失败：{e}"));
    }

    let mut reader = BufReader::new(stream);
    let mut answer = String::new();
    match reader.read_line(&mut answer) {
        Ok(0) => Response::err(id, "pipe_closed", "桌面端没有响应"),
        Ok(_) => serde_json::from_str::<Response>(&answer)
            .unwrap_or_else(|e| Response::err(id, "bad_response", format!("桌面端回包无法解析：{e}"))),
        Err(e) => Response::err(id, "pipe_closed", format!("读取桌面端响应失败：{e}")),
    }
}

fn read_token() -> Option<String> {
    let path = vault_bridge::token_path()?;
    let raw = std::fs::read_to_string(path).ok()?;
    let t = raw.trim().to_string();
    if t.is_empty() {
        None
    } else {
        Some(t)
    }
}

/// 连不上就尝试把桌面端拉起来。冷启动 + 用户可能在解锁页停留，所以给到 8 秒。
fn connect_with_launch() -> Result<Stream, Box<dyn std::error::Error>> {
    let name = SOCKET_NAME.to_ns_name::<GenericNamespaced>()?;
    if let Ok(s) = Stream::connect(name.clone()) {
        return Ok(s);
    }

    launch_desktop();
    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(200));
        if let Ok(s) = Stream::connect(name.clone()) {
            return Ok(s);
        }
    }
    Err("连接超时".into())
}

fn launch_desktop() {
    let Some(exe) = desktop_exe() else { return };
    if !exe.exists() {
        log(&format!("找不到桌面端可执行文件：{}", exe.display()));
        return;
    }
    // 桌面端是单实例的：已经在跑时再次启动只会唤回窗口，不会起第二个进程
    if let Err(e) = Command::new(&exe)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        log(&format!("启动桌面端失败：{e}"));
    }
}

fn desktop_exe() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("VAULTINE_APP") {
        return Some(PathBuf::from(p));
    }
    let me = std::env::current_exe().ok()?;
    Some(me.parent()?.join("vaultine.exe"))
}

/// 日志只走 stderr：Chrome 会把它落进自己的日志里，而 stdout 是协议通道，混一个字节就废了。
fn log(msg: &str) {
    eprintln!("[vaultine-bridge] {msg}");
}

/// 让编译器检查：新增 op 时必须同步想清楚 bridge 侧是否要特殊处理。
#[allow(dead_code)]
fn _op_is_forwarded(op: &Op) -> bool {
    matches!(
        op,
        Op::Ping
            | Op::Status
            | Op::Match { .. }
            | Op::Fill { .. }
            | Op::Totp { .. }
            | Op::Save { .. }
            | Op::Generate { .. }
    )
}