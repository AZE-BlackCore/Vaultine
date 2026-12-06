//! Vaultine 端侧密码学原语。
//!
//! 设计约束（安全边界）：
//! - 本 crate 只做纯密码学运算，不做任何 IO、不做任何序列化。
//! - 所有派生密钥、明文缓冲区都用 `zeroize` 包裹，离开作用域即擦除。
//! - 加密一律 AEAD：ChaCha20-Poly1305，nonce 随机 96 bit，AAD 绑定文件头，
//!   头部被篡改会直接解不开。

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

pub const SALT_LEN: usize = 16;
pub const NONCE_LEN: usize = 12;
pub const KEY_LEN: usize = 32;

/// Argon2id 参数（m_cost 单位为 KiB）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KdfParams {
    pub m_cost: u32,
    pub t_cost: u32,
    pub p: u32,
}

impl KdfParams {
    /// 桌面端默认：64 MiB / 3 轮 / 4 并行，约 0.2–0.4 s 派生时间。
    pub const fn desktop() -> Self {
        Self { m_cost: 65_536, t_cost: 3, p: 4 }
    }

    /// 测试与低性能设备用：8 MiB / 1 轮，仅供单测与 UI 演示。
    pub const fn light() -> Self {
        Self { m_cost: 8_192, t_cost: 1, p: 1 }
    }

    pub fn validate(&self) -> Result<(), CryptoError> {
        if self.m_cost < 8 || self.t_cost < 1 || self.p < 1 {
            return Err(CryptoError::BadParams);
        }
        // 上限既防「恶意 .vault 头把 m_cost 拉到 1 GiB 撑爆内存」，也给低配机留出生路；
        // 256 MiB 远高于默认 64 MiB，正常文件不受影响。
        if self.m_cost > 262_144 || self.t_cost > 32 || self.p > 64 {
            return Err(CryptoError::BadParams);
        }
        Ok(())
    }
}

#[derive(Debug, thiserror::Error)]
pub enum CryptoError {
    #[error("密钥派生参数非法")]
    BadParams,
    #[error("密钥派生失败")]
    Kdf,
    #[error("密钥长度非法")]
    BadKey,
    #[error("加密失败")]
    Encrypt,
    #[error("解密失败：主密码错误或文件已被篡改")]
    Decrypt,
    #[error("随机数源不可用")]
    Random,
    #[error("密文长度非法")]
    BadCiphertext,
}

/// 取密码学安全随机数。
pub fn random_bytes<const N: usize>() -> Result<[u8; N], CryptoError> {
    let mut buf = [0u8; N];
    getrandom::getrandom(&mut buf).map_err(|_| CryptoError::Random)?;
    Ok(buf)
}

/// 主密码 + salt -> 32 字节文件密钥（DEK）。返回的密钥在 drop 时自动擦除。
pub fn derive_key(
    password: &str,
    salt: &[u8; SALT_LEN],
    params: &KdfParams,
) -> Result<Zeroizing<[u8; KEY_LEN]>, CryptoError> {
    params.validate()?;
    let a2_params =
        argon2::Params::new(params.m_cost, params.t_cost, params.p, Some(KEY_LEN)).map_err(|_| CryptoError::BadParams)?;
    let argon = argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, a2_params);
    let mut key = Zeroizing::new([0u8; KEY_LEN]);
    argon
        .hash_password_into(password.as_bytes(), salt, key.as_mut())
        .map_err(|_| CryptoError::Kdf)?;
    Ok(key)
}

/// AEAD 加密，输出布局：`nonce(12) || ciphertext || tag(16)`。
pub fn encrypt(key: &[u8; KEY_LEN], aad: &[u8], plaintext: &[u8]) -> Result<Vec<u8>, CryptoError> {
    let cipher = ChaCha20Poly1305::new(Key::from_slice(key));
    let nonce_bytes: [u8; NONCE_LEN] = random_bytes()?;
    let nonce = Nonce::from_slice(&nonce_bytes);
    let ct = cipher
        .encrypt(nonce, Payload { msg: plaintext, aad })
        .map_err(|_| CryptoError::Encrypt)?;
    let mut out = Vec::with_capacity(NONCE_LEN + ct.len());
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ct);
    Ok(out)
}

/// 解密，入参布局同 [`encrypt`] 输出。AAD 不一致或密钥错误一律失败。
pub fn decrypt(key: &[u8; KEY_LEN], aad: &[u8], blob: &[u8]) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
    if blob.len() < NONCE_LEN + 16 {
        return Err(CryptoError::BadCiphertext);
    }
    let (nonce_bytes, rest) = blob.split_at(NONCE_LEN);
    let cipher = ChaCha20Poly1305::new(Key::from_slice(key));
    let pt = cipher
        .decrypt(Nonce::from_slice(nonce_bytes), Payload { msg: rest, aad })
        .map_err(|_| CryptoError::Decrypt)?;
    Ok(Zeroizing::new(pt))
}

/// 常量时间比较，避免通过比较耗时泄露信息。
pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derive_is_deterministic_and_salt_sensitive() {
        let salt_a = [7u8; SALT_LEN];
        let salt_b = [8u8; SALT_LEN];
        let k1 = derive_key("correct horse battery staple", &salt_a, &KdfParams::light()).unwrap();
        let k2 = derive_key("correct horse battery staple", &salt_a, &KdfParams::light()).unwrap();
        let k3 = derive_key("correct horse battery staple", &salt_b, &KdfParams::light()).unwrap();
        assert_eq!(&k1[..], &k2[..]);
        assert_ne!(&k1[..], &k3[..]);
    }

    #[test]
    fn key_is_password_sensitive() {
        let salt = [3u8; SALT_LEN];
        let k1 = derive_key("password-a", &salt, &KdfParams::light()).unwrap();
        let k2 = derive_key("password-b", &salt, &KdfParams::light()).unwrap();
        assert_ne!(&k1[..], &k2[..]);
    }

    #[test]
    fn encrypt_decrypt_roundtrip() {
        let key = [42u8; KEY_LEN];
        let aad = b"header-bytes";
        let msg = b"github / password / totp";
        let blob = encrypt(&key, aad, msg).unwrap();
        assert_ne!(&blob[..], &msg[..]);
        let back = decrypt(&key, aad, &blob).unwrap();
        assert_eq!(&back[..], &msg[..]);
    }

    #[test]
    fn tampered_ciphertext_rejected() {
        let key = [1u8; KEY_LEN];
        let mut blob = encrypt(&key, b"aad", b"secret").unwrap();
        let last = blob.len() - 1;
        blob[last] ^= 0x01;
        assert!(decrypt(&key, b"aad", &blob).is_err());
    }

    #[test]
    fn tampered_aad_rejected() {
        let key = [2u8; KEY_LEN];
        let blob = encrypt(&key, b"aad-v1", b"secret").unwrap();
        assert!(decrypt(&key, b"aad-v2", &blob).is_err());
    }

    #[test]
    fn nonce_is_unique_per_call() {
        let key = [9u8; KEY_LEN];
        let a = encrypt(&key, b"", b"same").unwrap();
        let b = encrypt(&key, b"", b"same").unwrap();
        assert_ne!(&a[..NONCE_LEN], &b[..NONCE_LEN]);
    }
}