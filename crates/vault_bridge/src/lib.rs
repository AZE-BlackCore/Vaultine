//! Vaultine 浏览器桥的共享协议。
//!
//! 两条链路，格式不同、目的不同：
//!
//! ```text
//! 浏览器扩展 ──stdin/stdout（4 字节小端长度前缀 + JSON）──> vaultine-bridge.exe
//! vaultine-bridge.exe ──命名管道（一行 JSON）──> vaultine.exe 主进程
//! ```
//!
//! 为什么中间要隔着 bridge 而不是让主进程直接当 native host：主进程的 stdin/stdout 被窗口
//! 和 WebView2 子进程占用，拿不到独占的长度前缀读写。bridge 只做协议转换，不碰密钥、不落盘。
//!
//! 管道那一层还带一个启动时随机生成的 token（同一用户可读的小文件）：命名管道的默认
//! 安全描述符允许本机其他用户连接，光靠管道名挡不住同机的其他账户。

use std::io::{self, Read, Write};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// 协议版本。桌面端与 bridge 版本不匹配时拒绝服务，而不是猜字段。
pub const PROTO_VERSION: u32 = 1;

/// 命名管道的名字。带版本号，将来改协议可以并行跑新旧两个。
pub const SOCKET_NAME: &str = "vaultine-bridge-v1";

/// 单条消息上限 1 MiB。native messaging 自己的上限是 1 MB，这里对齐，
/// 避免 bridge 成了放大器（否则一个超大帧能把进程内存吃穿）。
pub const MAX_FRAME: u32 = 1024 * 1024;

/// 扩展发来的请求。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    /// 存活探测，不碰保险库
    Ping,
    /// 保险库状态：是否解锁、条目数、是否需要用户去桌面端解锁
    Status,
    /// 当前网址对应的条目摘要（不含密码）
    Match { url: String },
    /// 填充：唯一会把密码明文交出去的调用
    Fill { url: String, entry_id: String },
    /// 取验证码，同样要求 origin 匹配
    Totp { url: String, entry_id: String },
    /// 保存新凭据：不走自动写入，进桌面端确认队列
    Save { url: String, username: String, password: String, title: Option<String> },
    /// 生成一个新密码。注册 / 改密页上要用，因此**不要求保险库解锁**：
    /// 它不读库里任何东西，只调用 CSPRNG，锁定状态下也能用。
    ///
    /// 各字段都是可选的：缺省沿用桌面端的默认值（20 位、四类全开），
    /// 让「不传参数」也有确定行为，而不是让扩展自己抄一份默认值。
    /// `url` 只用于限速与日志对照，可以是任意页面（含 `chrome://` 之外的空值）。
    Generate {
        #[serde(default)]
        url: Option<String>,
        #[serde(default)]
        length: Option<usize>,
        #[serde(default)]
        upper: Option<bool>,
        #[serde(default)]
        lower: Option<bool>,
        #[serde(default)]
        digits: Option<bool>,
        #[serde(default)]
        symbols: Option<bool>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Request {
    /// 请求 id，由扩展生成，原样回传，用于多标签页并发时对号
    pub id: String,
    #[serde(flatten)]
    pub op: Op,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorBody {
    /// 机器可读的错误码，前端据此分支（如 `locked` 触发解锁引导）
    pub code: String,
    /// 给人看的中文说明
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Response {
    pub v: u32,
    pub id: String,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorBody>,
}

impl Response {
    pub fn ok(id: impl Into<String>, data: serde_json::Value) -> Self {
        Self { v: PROTO_VERSION, id: id.into(), ok: true, data: Some(data), error: None }
    }

    pub fn err(id: impl Into<String>, code: &str, message: impl Into<String>) -> Self {
        Self {
            v: PROTO_VERSION,
            id: id.into(),
            ok: false,
            data: None,
            error: Some(ErrorBody { code: code.to_string(), message: message.into() }),
        }
    }
}

/// bridge → 主进程的信封：token 用于证明「我是本用户启动的 bridge」。
#[derive(Debug, Serialize, Deserialize)]
pub struct Envelope {
    pub token: String,
    pub req: Request,
}

/// 从流里读一条 native messaging 消息；流正常结束时返回 `Ok(None)`。
///
/// 长度前缀按 native messaging 规范是小端 u32。超限直接报错而不是截断：
/// 截断后的 JSON 解析失败会变成「协议错」，掩盖真实原因。
pub fn read_message<R: Read>(reader: &mut R) -> io::Result<Option<Vec<u8>>> {
    let mut len_buf = [0u8; 4];
    match reader.read_exact(&mut len_buf) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let len = u32::from_le_bytes(len_buf);
    if len == 0 {
        return Ok(None);
    }
    if len > MAX_FRAME {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("消息长度 {len} 超过上限 {MAX_FRAME}"),
        ));
    }
    let mut body = vec![0u8; len as usize];
    reader.read_exact(&mut body)?;
    Ok(Some(body))
}

/// 写一条 native messaging 消息。写完必须 flush，否则浏览器那边会一直等。
pub fn write_message<W: Write>(writer: &mut W, body: &[u8]) -> io::Result<()> {
    let len = u32::try_from(body.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "消息过长"))?;
    writer.write_all(&len.to_le_bytes())?;
    writer.write_all(body)?;
    writer.flush()
}

/// 管道 token 文件的位置：`%LOCALAPPDATA%\Vaultine\bridge.token`。
pub fn token_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(base).join("Vaultine").join("bridge.token"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_roundtrip() {
        let body = br#"{"id":"1","op":"ping"}"#;
        let mut buf = Vec::new();
        write_message(&mut buf, body).unwrap();
        assert_eq!(buf.len(), 4 + body.len());
        let mut cursor = std::io::Cursor::new(buf);
        let got = read_message(&mut cursor).unwrap().unwrap();
        assert_eq!(got, body);
    }

    #[test]
    fn eof_is_none() {
        let mut cursor = std::io::Cursor::new(Vec::new());
        assert!(read_message(&mut cursor).unwrap().is_none());
    }

    #[test]
    fn oversize_frame_is_rejected() {
        let mut buf = Vec::new();
        buf.extend_from_slice(&(MAX_FRAME + 1).to_le_bytes());
        let mut cursor = std::io::Cursor::new(buf);
        assert!(read_message(&mut cursor).is_err());
    }

    #[test]
    fn op_is_flattened_into_request() {
        let raw = r#"{"id":"a","op":"match","url":"https://example.com"}"#;
        let req: Request = serde_json::from_str(raw).unwrap();
        assert_eq!(req.id, "a");
        assert!(matches!(req.op, Op::Match { ref url } if url == "https://example.com"));
    }

    #[test]
    fn error_response_has_no_data() {
        let r = Response::err("x", "locked", "保险库已锁定");
        let s = serde_json::to_string(&r).unwrap();
        assert!(s.contains("\"ok\":false"));
        assert!(!s.contains("data"));
    }

    #[test]
    fn generate_accepts_empty_and_full_payload() {
        let bare: Request = serde_json::from_str(r#"{"id":"g","op":"generate"}"#).unwrap();
        match bare.op {
            Op::Generate { url, length, upper, lower, digits, symbols } => {
                assert!(url.is_none() && length.is_none() && upper.is_none());
                assert!(lower.is_none() && digits.is_none() && symbols.is_none());
            }
            _ => panic!("op 解析错了"),
        }

        let full: Request = serde_json::from_str(
            r#"{"id":"g2","op":"generate","url":"https://a.com","length":32,"upper":true,"lower":false,"digits":true,"symbols":false}"#,
        )
        .unwrap();
        match full.op {
            Op::Generate { length, lower, symbols, .. } => {
                assert_eq!(length, Some(32));
                assert_eq!(lower, Some(false));
                assert_eq!(symbols, Some(false));
            }
            _ => panic!("op 解析错了"),
        }
    }
}