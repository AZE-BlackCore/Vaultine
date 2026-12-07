//! Vaultine 同步：整份加密 `.vault` 文件的 WebDAV 往返与冲突决策。
//!
//! 边界（刻意的）：
//! - **只传密文**。上传的是本地 `.vault` 文件原样字节，服务端拿到的和磁盘上一样，
//!   没有主密码就是一堆随机数据。因此同步**不需要**假定服务端可信。
//! - **不做条目级合并**。两边的库都是同一个格式的完整文件，合并要靠解密后按 id 归并，
//!   而「自动合并」在条目被删改过的情况下会凭空复活已删的密码。宁可停下来让用户选方向。
//! - **不删远端**。任何情况下都不对远端发 DELETE。

pub mod breach;
pub mod decision;
pub mod state;
pub mod webdav;

pub use breach::{check as check_breaches, parse_range, sha1_hex};
pub use decision::{decide, Action, ConflictKind, LocalStamp, RemoteStamp, SyncProgress};
pub use state::{SyncConfig, SyncFile};
pub use webdav::{SyncError, WebDav};

use sha2::{Digest, Sha256};

/// 整份文件的 SHA-256（小写 hex）。用来发现「revision 没变但内容变了」的改动。
pub fn digest_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// 读本地文件的指纹：头部的 revision / device_id 是明文，不用解密。
///
/// 文件不存在返回 `Ok(None)`——调用方据此决定「只拉不推」。
pub fn read_local_stamp(path: &std::path::Path) -> Result<Option<LocalStamp>, String> {
    if !path.is_file() {
        return Ok(None);
    }
    let raw = std::fs::read(path).map_err(|e| e.to_string())?;
    let header = vault_core::read_header(path).map_err(|e| e.to_string())?;
    Ok(Some(LocalStamp {
        revision: header.revision,
        device_id: header.device_id,
        digest: digest_hex(&raw),
        len: raw.len() as u64,
    }))
}

/// 从远端拿到的字节里读指纹，用于「下载后确认拉下来的是个合法保险库」。
///
/// 只校验格式与 magic，不解密——同步链路本来就没有主密码。
pub fn stamp_of_bytes(bytes: &[u8]) -> Result<LocalStamp, String> {
    if bytes.len() < 9 {
        return Err("文件过短，不是 Vaultine 保险库".into());
    }
    if &bytes[0..4] != b"VLTN" {
        return Err("magic 不匹配，远端文件不是 Vaultine 保险库".into());
    }
    let hdr_len = u32::from_le_bytes([bytes[5], bytes[6], bytes[7], bytes[8]]) as usize;
    if hdr_len == 0 || bytes.len() < 9 + hdr_len {
        return Err("头部长度非法".into());
    }
    let header: serde_json::Value =
        serde_json::from_slice(&bytes[9..9 + hdr_len]).map_err(|e| format!("头部 JSON 解析失败：{e}"))?;
    let revision = header.get("revision").and_then(|v| v.as_u64()).unwrap_or(0);
    let device_id = header
        .get("device_id")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    Ok(LocalStamp {
        revision,
        device_id,
        digest: digest_hex(bytes),
        len: bytes.len() as u64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digest_is_stable() {
        assert_eq!(
            digest_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn rejects_garbage() {
        assert!(stamp_of_bytes(b"short").is_err());
        let mut junk = vec![0u8; 40];
        junk[0..4].copy_from_slice(b"NOPE");
        assert!(stamp_of_bytes(&junk).is_err());
    }
}