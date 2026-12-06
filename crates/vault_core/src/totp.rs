//! TOTP（RFC 6238）/ HOTP（RFC 4226）最小实现，避免额外依赖 Totp App。

use hmac::{Hmac, Mac};
use sha1::Sha1;

type HmacSha1 = Hmac<Sha1>;

pub const DEFAULT_PERIOD: u64 = 30;
pub const DEFAULT_DIGITS: u32 = 6;

/// Base32 解码（RFC 4648，容忍空格、连字符、小写、无填充）。
pub fn decode_base32(secret: &str) -> Option<Vec<u8>> {
    let cleaned: String = secret
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-' && *c != '=')
        .collect::<String>()
        .to_uppercase();
    if cleaned.is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(cleaned.len() * 5 / 8);
    let mut buffer: u32 = 0;
    let mut bits: u32 = 0;
    for ch in cleaned.chars() {
        let val = match ch {
            'A'..='Z' => ch as u32 - 'A' as u32,
            '2'..='7' => ch as u32 - '2' as u32 + 26,
            _ => return None,
        };
        buffer = (buffer << 5) | val;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push(((buffer >> bits) & 0xFF) as u8);
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

/// HOTP：counter 为 8 字节大端计数器。
pub fn hotp(key: &[u8], counter: u64, digits: u32) -> Option<u32> {
    // digits 超过 9 时 10u32.pow() 会溢出（debug 直接 panic），这里显式挡住。
    if !(1..=9).contains(&digits) {
        return None;
    }
    let mut mac = HmacSha1::new_from_slice(key).ok()?;
    mac.update(&counter.to_be_bytes());
    let digest = mac.finalize().into_bytes();
    let offset = (digest[19] & 0x0F) as usize;
    let code = ((digest[offset] as u32 & 0x7F) << 24)
        | ((digest[offset + 1] as u32) << 16)
        | ((digest[offset + 2] as u32) << 8)
        | (digest[offset + 3] as u32);
    Some(code % 10u32.pow(digits))
}

/// 指定时间点的 TOTP 码。
pub fn totp_at(secret_base32: &str, unix_secs: u64, period: u64, digits: u32) -> Option<String> {
    let key = decode_base32(secret_base32)?;
    let counter = unix_secs / period.max(1);
    let code = hotp(&key, counter, digits)?;
    Some(format!("{:0width$}", code, width = digits as usize))
}

/// 当前 TOTP 码与剩余秒数。
pub fn totp_now(secret_base32: &str) -> Option<(String, u64)> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    let code = totp_at(secret_base32, now, DEFAULT_PERIOD, DEFAULT_DIGITS)?;
    let remaining = DEFAULT_PERIOD - (now % DEFAULT_PERIOD);
    Some((code, remaining))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base32_decodes_rfc_sample() {
        // "12345678901234567890" 的 Base32
        let raw = decode_base32("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ").unwrap();
        assert_eq!(raw, b"12345678901234567890".to_vec());
    }

    #[test]
    fn totp_matches_rfc6238_vector() {
        // RFC 6238 附录 B：T=59s，8 位码 94287082
        let secret = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
        assert_eq!(totp_at(secret, 59, 30, 8).unwrap(), "94287082");
        assert_eq!(totp_at(secret, 1111111109, 30, 8).unwrap(), "07081804");
    }

    #[test]
    fn six_digit_code_is_zero_padded() {
        let secret = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
        let code = totp_at(secret, 59, 30, 6).unwrap();
        assert_eq!(code.len(), 6);
        assert_eq!(code, "287082");
    }

    #[test]
    fn invalid_secret_returns_none() {
        assert!(totp_at("!!!!", 0, 30, 6).is_none());
    }

    #[test]
    fn digits_out_of_range_returns_none() {
        // 10u32.pow(10) 会溢出，必须被挡在门外而不是 panic
        assert!(hotp(b"key", 0, 0).is_none());
        assert!(hotp(b"key", 0, 10).is_none());
        assert!(hotp(b"key", 0, 6).is_some());
    }
}