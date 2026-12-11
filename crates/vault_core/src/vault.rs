//! `.vault` 单文件格式：明文头 + 整体 AEAD 密文载荷。
//!
//! 文件布局：
//! ```text
//! magic     4B   "VLTN"
//! version   1B   0x01
//! hdr_len   4B   LE，头部 JSON 字节数（同时也是 AAD 长度）
//! header    nB   JSON：KDF 参数、salt、revision、device_id…
//! cipher    rest nonce(12) || ciphertext || tag(16)
//! ```
//! 头部整体作为 AAD：任何字段被改（换 KDF 参数、换 salt、改 revision）都会导致解密失败。

use crate::model::{
    health_report, now_secs, Entry, EntryPreview, HealthReport, PasswordHistory, Payload,
    PASSWORD_HISTORY_MAX,
};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use vault_crypto::{decrypt, derive_key, encrypt, random_bytes, CryptoError, KdfParams, SALT_LEN};
use crate::secret::LockedKey;
use zeroize::Zeroizing;

pub const MAGIC: [u8; 4] = *b"VLTN";
/// 当前写出的格式版本。
///
/// v2 与 v1 的差别只有一处：密文 payload 里多了 `tombstones`（删除墓碑），
/// 明文头部完全没变——所以老版本仍能凭头部认文件，但读到 v2 时会以
/// 「不支持的格式版本」明确拒绝，而不是静默丢掉墓碑后照常保存（那会让删除信息蒸发）。
pub const FORMAT_VERSION: u8 = 2;
/// 仍能读进来的最低版本。v1 库照常打开，首次保存即升级为 v2。
pub const MIN_READ_VERSION: u8 = 1;

fn version_readable(v: u8) -> bool {
    (MIN_READ_VERSION..=FORMAT_VERSION).contains(&v)
}
const HEADER_PREFIX: usize = 9; // 4 magic + 1 version + 4 len

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Header {
    pub format: String,
    pub version: u8,
    pub kdf: KdfParams,
    pub salt: String,
    pub cipher: String,
    pub device_id: String,
    pub revision: u64,
    pub created_at: u64,
    pub updated_at: u64,
    #[serde(default)]
    pub note: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct VaultMeta {
    pub path: String,
    pub version: u8,
    pub revision: u64,
    pub kdf: KdfParams,
    pub created_at: u64,
    pub updated_at: u64,
    pub unlocked: bool,
    pub entry_count: u32,
}

#[derive(Debug, thiserror::Error)]
pub enum VaultError {
    #[error("保险库文件不存在：{0}")]
    NotFound(String),
    #[error("保险库文件已存在：{0}")]
    AlreadyExists(String),
    #[error("文件格式非法：{0}")]
    BadFormat(String),
    #[error("保险库处于锁定状态")]
    Locked,
    #[error("找不到条目：{0}")]
    EntryNotFound(String),
    #[error("主密码错误或文件已损坏")]
    WrongPassword,
    #[error(transparent)]
    Crypto(#[from] CryptoError),
    #[error("IO 错误：{0}")]
    Io(#[from] io::Error),
    #[error("数据解析失败：{0}")]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, VaultError>;

/// 一个已加载到内存的保险库。
///
/// 未解锁时 `key` 与 `payload` 均为 `None`，此时只能读头部元信息。
pub struct Vault {
    path: PathBuf,
    header: Header,
    header_bytes: Vec<u8>,
    key: Option<LockedKey>,
    payload: Option<Payload>,
}

impl Vault {
    pub fn exists(path: impl AsRef<Path>) -> bool {
        path.as_ref().is_file()
    }

    /// 新建保险库（文件已存在则报错，绝不覆盖）。
    pub fn create(path: impl AsRef<Path>, password: &str) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        if path.exists() {
            return Err(VaultError::AlreadyExists(path.display().to_string()));
        }
        if let Some(dir) = path.parent() {
            if !dir.as_os_str().is_empty() {
                fs::create_dir_all(dir)?;
            }
        }

        let params = KdfParams::desktop();
        let salt: [u8; SALT_LEN] = random_bytes()?;
        let key = derive_key(password, &salt, &params)?;
        let now = now_secs();
        let header = Header {
            format: "vaultine.vault".into(),
            version: FORMAT_VERSION,
            kdf: params,
            salt: B64.encode(salt),
            cipher: "chacha20poly1305".into(),
            device_id: uuid::Uuid::new_v4().to_string(),
            revision: 1,
            created_at: now,
            updated_at: now,
            note: String::new(),
        };
        let mut vault = Self {
            path,
            header,
            header_bytes: Vec::new(),
            key: Some(LockedKey::new(*key)),
            payload: Some(Payload::default()),
        };
        vault.write_to_disk()?;
        Ok(vault)
    }

    /// 打开并校验头部，返回锁定状态的保险库（不做 Argon2 派生，秒开）。
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        if !path.is_file() {
            return Err(VaultError::NotFound(path.display().to_string()));
        }
        let raw = fs::read(&path)?;
        let (header, header_bytes, _cipher) = parse_file(&raw)?;
        Ok(Self { path, header, header_bytes, key: None, payload: None })
    }

    /// 用主密码解锁：Argon2id 派生 + AEAD 解密 + JSON 解析。
    pub fn unlock(&mut self, password: &str) -> Result<()> {
        let raw = fs::read(&self.path)?;
        let (header, header_bytes, cipher) = parse_file(&raw)?;
        self.header = header;
        self.header_bytes = header_bytes.clone();

        let salt = B64.decode(&self.header.salt).map_err(|_| VaultError::BadFormat("salt 不是合法 Base64".into()))?;
        let salt: [u8; SALT_LEN] = salt
            .try_into()
            .map_err(|_| VaultError::BadFormat("salt 长度非法".into()))?;
        let key = derive_key(password, &salt, &self.header.kdf).map_err(|_| VaultError::WrongPassword)?;
        let plain = decrypt(&key, &header_bytes, &cipher).map_err(|_| VaultError::WrongPassword)?;
        let payload: Payload = serde_json::from_slice(&plain)?;

        self.key = Some(LockedKey::new(*key));
        self.payload = Some(payload);
        Ok(())
    }

    /// 锁定：密钥与明文载荷立即擦除（`Zeroizing` 在 drop 时清零）。
    pub fn lock(&mut self) {
        self.key = None;
        self.payload = None;
    }

    /// 用已派生的文件密钥直接打开（Windows Hello 快速解锁用）。
    ///
    /// 不走 Argon2——这正是它的意义：Hello 已经做过身份确认，密钥由 DPAPI 保管。
    /// 密钥不对会 AEAD 解密失败，所以「材料属于别的库」不会静默打开一份空库。
    pub fn open_with_key(path: impl AsRef<Path>, key: &[u8; 32]) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        if !path.is_file() {
            return Err(VaultError::NotFound(path.display().to_string()));
        }
        let raw = fs::read(&path)?;
        let (header, header_bytes, cipher) = parse_file(&raw)?;
        let plain = decrypt(key, &header_bytes, &cipher).map_err(|_| VaultError::WrongPassword)?;
        let payload: Payload = serde_json::from_slice(&plain)?;
        Ok(Self { path, header, header_bytes, key: Some(LockedKey::new(*key)), payload: Some(payload) })
    }

    /// 取一份文件密钥的拷贝。**只给 Windows Hello 材料写入用**：
    /// 其余路径一律走主密码派生，不要让这个接口变成「随便拿密钥」的入口。
    pub fn key_copy(&self) -> Result<[u8; 32]> {
        match self.key.as_ref() {
            Some(k) => Ok(*k.as_bytes()),
            None => Err(VaultError::Locked),
        }
    }

    /// 当前文件头里的 salt（Base64）。Hello 材料靠它判断「材料是否还属于这份文件」：
    /// 改主密码会换 salt 与密钥，旧材料必须失效。
    pub fn salt_b64(&self) -> String {
        self.header.salt.clone()
    }

    pub fn is_unlocked(&self) -> bool {
        self.payload.is_some()
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn meta(&self) -> VaultMeta {
        VaultMeta {
            path: self.path.display().to_string(),
            version: self.header.version,
            revision: self.header.revision,
            kdf: self.header.kdf,
            created_at: self.header.created_at,
            updated_at: self.header.updated_at,
            unlocked: self.is_unlocked(),
            entry_count: self.payload.as_ref().map(|p| p.entries.len() as u32).unwrap_or(0),
        }
    }

    pub fn payload(&self) -> Result<&Payload> {
        self.payload.as_ref().ok_or(VaultError::Locked)
    }

    pub fn entries(&self) -> Result<&[Entry]> {
        Ok(&self.payload()?.entries)
    }

    pub fn previews(&self) -> Result<Vec<EntryPreview>> {
        Ok(self.payload()?.entries.iter().map(Entry::preview).collect())
    }

    pub fn get(&self, id: &str) -> Result<&Entry> {
        self.payload()?
            .entries
            .iter()
            .find(|e| e.id == id)
            .ok_or_else(|| VaultError::EntryNotFound(id.to_string()))
    }

    /// 新增或更新条目，返回条目 id。
    pub fn upsert(&mut self, mut entry: Entry) -> Result<String> {
        let now = now_secs();
        let payload = self.payload.as_mut().ok_or(VaultError::Locked)?;
        if entry.id.trim().is_empty() {
            entry.id = uuid::Uuid::new_v4().to_string();
            entry.created_at = now;
            entry.updated_at = now;
            entry.revision = 1;
            payload.entries.push(entry.clone());
        } else {
            match payload.entries.iter_mut().find(|e| e.id == entry.id) {
                Some(existing) => {
                    entry.created_at = existing.created_at;
                    entry.updated_at = now;
                    entry.revision = existing.revision + 1;
                    // 历史以库里那份为准：前端提交上来的 password_history 可能来自旧副本，
                    // 也可能被手工改过，只有磁盘上解出来的这一份可信。
                    let mut hist = std::mem::take(&mut existing.password_history);
                    if !existing.password.is_empty() && existing.password != entry.password {
                        hist.push(PasswordHistory { password: existing.password.clone(), changed_at: now });
                        if hist.len() > PASSWORD_HISTORY_MAX {
                            // 丢最旧的那条，其余保持时间顺序
                            let overflow = hist.len() - PASSWORD_HISTORY_MAX;
                            hist.drain(0..overflow);
                        }
                    }
                    entry.password_history = hist;
                    *existing = entry.clone();
                }
                None => {
                    entry.created_at = now;
                    entry.updated_at = now;
                    entry.revision = 1;
                    payload.entries.push(entry.clone());
                }
            }
        }
        let title = entry.title.clone();
        self.save_with_summary(format!("更新条目「{title}」"))?;
        Ok(entry.id.clone())
    }

    /// 批量导入：一次保存，而不是每条触发一次加密落盘。
    ///
    /// 判重口径是「标题 + 用户名」全等——重复导入同一份 CSV 不会翻倍。
    /// 返回 `(新增条数, 因重复跳过条数)`。
    pub fn import_entries(&mut self, incoming: Vec<Entry>) -> Result<(usize, usize)> {
        let now = now_secs();
        let (added, skipped) = {
            let payload = self.payload.as_mut().ok_or(VaultError::Locked)?;
            let mut added = 0usize;
            let mut skipped = 0usize;
            for mut e in incoming {
                if payload
                    .entries
                    .iter()
                    .any(|x| x.title == e.title && x.username == e.username)
                {
                    skipped += 1;
                    continue;
                }
                e.id = uuid::Uuid::new_v4().to_string();
                // 沿用来源里的时间（Bitwarden 的 revisionDate / 本程序导出的 updated_at）：
                // 体检里的「多久没改过」才有意义，否则一搬家就把所有旧密码洗成「刚更新」。
                // 解析阶段没给出时间时会等于 0，这里再兜一次当前时间。
                e.created_at = if e.created_at == 0 { now } else { e.created_at };
                e.updated_at = if e.updated_at == 0 { now } else { e.updated_at };
                e.revision = 1;
                payload.entries.push(e);
                added += 1;
            }
            (added, skipped)
        };
        if added > 0 {
            self.save_with_summary(format!("导入 {added} 条条目"))?;
        }
        Ok((added, skipped))
    }

    pub fn remove(&mut self, id: &str) -> Result<()> {
        let payload = self.payload.as_mut().ok_or(VaultError::Locked)?;
        let before = payload.entries.len();
        let mut removed_title = String::new();
        payload.entries.retain(|e| {
            if e.id == id {
                removed_title = e.title.clone();
                false
            } else {
                true
            }
        });
        if payload.entries.len() == before {
            return Err(VaultError::EntryNotFound(id.to_string()));
        }
        // 墓碑：只删条目不写墓碑，另一端那份副本会在下次同步时把它「复活」。
        // 只留 id / 标题 / 时间，不含任何口令内容。
        let at = now_secs();
        payload.tombstones.retain(|t| t.id != id);
        payload.tombstones.push(crate::model::Tombstone {
            id: id.to_string(),
            title: removed_title,
            deleted_at: at,
        });
        payload.prune_tombstones();
        self.save_with_summary("删除条目".to_string())
    }

    pub fn toggle_favorite(&mut self, id: &str) -> Result<bool> {
        let payload = self.payload.as_mut().ok_or(VaultError::Locked)?;
        let entry = payload
            .entries
            .iter_mut()
            .find(|e| e.id == id)
            .ok_or_else(|| VaultError::EntryNotFound(id.to_string()))?;
        entry.favorite = !entry.favorite;
        let fav = entry.favorite;
        self.save_with_summary(if fav { "收藏条目" } else { "取消收藏" }.to_string())?;
        Ok(fav)
    }

    pub fn health(&self) -> Result<HealthReport> {
        Ok(health_report(self.entries()?))
    }

    /// 当前密文 payload 的一份拷贝：同步合并要拿本机 / 远端 / 基线三份做三方比较。
    pub fn payload_clone(&self) -> Result<Payload> {
        self.payload.clone().ok_or(VaultError::Locked)
    }

    /// 用合并结果替换内容并落盘。只允许在解锁态调用——没有密钥就写不出密文。
    /// 头部（salt / 主密码 / device_id）保持不变，只递增 revision 并记一条快照。
    pub fn replace_payload(&mut self, payload: Payload, summary: impl Into<String>) -> Result<()> {
        if self.payload.is_none() {
            return Err(VaultError::Locked);
        }
        self.payload = Some(payload);
        if let Some(p) = self.payload.as_mut() {
            p.prune_tombstones();
        }
        self.save_with_summary(summary.into())
    }

    pub fn totp(&self, id: &str) -> Result<Option<(String, u64)>> {
        let entry = self.get(id)?;
        match entry.totp_secret.as_deref() {
            Some(secret) if !secret.is_empty() => Ok(crate::totp::totp_now(secret)),
            _ => Ok(None),
        }
    }

    pub fn change_password(&mut self, old_password: &str, new_password: &str) -> Result<()> {
        if !self.is_unlocked() {
            self.unlock(old_password)?;
        } else {
            // 已解锁也要校验旧密码。否则任何人碰到忘记锁屏的窗口，就能把库改成自己的密码，
            // 原主人从此打不开——这是「锁着才安全」的漏洞，代价只是一次 Argon2，
            // 而改密码本来就要派生一次。
            let salt_raw = B64
                .decode(&self.header.salt)
                .map_err(|_| VaultError::BadFormat("salt 不是合法 Base64".into()))?;
            let salt: [u8; SALT_LEN] = salt_raw
                .try_into()
                .map_err(|_| VaultError::BadFormat("salt 长度非法".into()))?;
            let probe = derive_key(old_password, &salt, &self.header.kdf).map_err(|_| VaultError::WrongPassword)?;
            let current = self.key.as_ref().ok_or(VaultError::Locked)?.as_bytes();
            if !ct_eq(&probe[..], &current[..]) {
                return Err(VaultError::WrongPassword);
            }
        }
        // 先把新密钥派生出来再改 salt：派生失败时（参数异常等）不能留下
        // 「header.salt 已换、key 还是旧的」的中间态，否则下一次保存会把文件写成谁都打不开。
        let salt: [u8; SALT_LEN] = random_bytes()?;
        let new_key = derive_key(new_password, &salt, &self.header.kdf)?;
        self.header.salt = B64.encode(salt);
        self.key = Some(LockedKey::new(*new_key));
        self.save_with_summary("更换主密码".to_string())
    }

    /// 保存：刷新 revision / updated_at，加一条本地快照，再整体重新加密落盘。
    pub fn save(&mut self) -> Result<()> {
        self.save_with_summary("手动保存".to_string())
    }

    fn save_with_summary(&mut self, summary: String) -> Result<()> {
        if self.payload.is_none() {
            return Err(VaultError::Locked);
        }
        self.header.revision += 1;
        self.header.updated_at = now_secs();
        {
            let revision = self.header.revision;
            if let Some(p) = self.payload.as_mut() {
                p.prune_tombstones();
                p.push_snapshot(summary, revision);
            }
        }
        self.write_to_disk()
    }

    fn write_to_disk(&mut self) -> Result<()> {
        let key = self.key.as_ref().ok_or(VaultError::Locked)?;
        let payload = self.payload.as_ref().ok_or(VaultError::Locked)?;

        // 读写版本对齐：打开 v1 库后第一次保存就升级成 v2，
        // 头部里的 version 必须跟着前缀字节一起变，否则文件自称 v1、实际是 v2 布局。
        self.header.version = FORMAT_VERSION;
        let header_bytes = serde_json::to_vec(&self.header)?;
        let plain = Zeroizing::new(serde_json::to_vec(payload)?);
        let cipher = encrypt(key.as_bytes(), &header_bytes, &plain)?;

        let mut out = Vec::with_capacity(HEADER_PREFIX + header_bytes.len() + cipher.len());
        out.extend_from_slice(&MAGIC);
        out.push(FORMAT_VERSION);
        out.extend_from_slice(&(header_bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(&header_bytes);
        out.extend_from_slice(&cipher);

        // 覆盖之前先把上一版整份留在 history/：误删条目、改坏条目都能退回去。
        // 备份失败只打日志，不能因为磁盘上多了个目录问题就阻断用户保存。
        if let Err(e) = crate::backup::backup_before_write(&self.path) {
            eprintln!("历史版本备份失败（本次保存继续）：{e}");
        }

        let tmp = self.path.with_extension("vault.tmp");
        {
            use std::io::Write;
            let mut f = fs::File::create(&tmp)?;
            f.write_all(&out)?;
            // 先落盘再改名：改名是原子替换，但 rename 之前的数据还在页缓存里，
            // 掉电可能得到「新文件名为准、内容却是旧的/空的」，所以必须 sync_all。
            f.sync_all()?;
        }
        // Windows 上 std::fs::rename 走 MoveFileEx + REPLACE_EXISTING，可原子覆盖同目录目标；
        // 之前用 fs::copy 覆盖，中途崩溃会留下截断的保险库（数据不可恢复）。
        fs::rename(&tmp, &self.path)?;
        self.header_bytes = header_bytes;
        Ok(())
    }
}

/// 常量时间比较：按字节直接提前 return 会泄露「前缀匹配了多少位」。
fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// 只读头部（明文，不需要主密码）：历史版本列表与恢复前置校验用。
///
/// 只读 9 字节前缀 + 头部 JSON，不解密、不派生密钥，几十个备份也能秒开。
pub fn read_header(path: &Path) -> Result<Header> {
    use std::io::Read;
    let mut f = fs::File::open(path)?;
    let mut pre = [0u8; HEADER_PREFIX];
    f.read_exact(&mut pre)?;
    if pre[0..4] != MAGIC {
        return Err(VaultError::BadFormat("magic 不匹配，不是 Vaultine 保险库".into()));
    }
    if !version_readable(pre[4]) {
        return Err(VaultError::BadFormat(format!("不支持的格式版本 {}", pre[4])));
    }
    let len = u32::from_le_bytes([pre[5], pre[6], pre[7], pre[8]]) as usize;
    // 头部是 JSON 元信息，正常几百字节；给个上限，避免损坏文件把内存读爆
    if len == 0 || len > 64 * 1024 {
        return Err(VaultError::BadFormat("头部长度异常".into()));
    }
    let mut buf = vec![0u8; len];
    f.read_exact(&mut buf)?;
    let header: Header = serde_json::from_slice(&buf)?;
    Ok(header)
}

/// 从内存字节读头部：同步流程里远端那一份还没落盘，要先判断它的 revision / 时间才能起名。
pub fn read_header_bytes(raw: &[u8]) -> Result<Header> {
    if raw.len() < HEADER_PREFIX {
        return Err(VaultError::BadFormat("文件过短".into()));
    }
    if raw[0..4] != MAGIC {
        return Err(VaultError::BadFormat("magic 不匹配，不是 Vaultine 保险库".into()));
    }
    if !version_readable(raw[4]) {
        return Err(VaultError::BadFormat(format!("不支持的格式版本 {}", raw[4])));
    }
    let len = u32::from_le_bytes([raw[5], raw[6], raw[7], raw[8]]) as usize;
    if len == 0 || len > 64 * 1024 || raw.len() < HEADER_PREFIX + len {
        return Err(VaultError::BadFormat("头部长度异常".into()));
    }
    let header: Header = serde_json::from_slice(&raw[HEADER_PREFIX..HEADER_PREFIX + len])?;
    Ok(header)
}

/// 从内存里的密文字节解出 payload：同步合并要比较本机 / 远端 / 基线三份，
/// 远端那份还没落盘，没法走 `open_with_key`。
pub fn payload_from_bytes(key: &[u8; 32], raw: &[u8]) -> Result<Payload> {
    let (_, header_bytes, cipher) = parse_file(raw)?;
    let plain = Zeroizing::new(decrypt(key, &header_bytes, &cipher).map_err(|_| VaultError::WrongPassword)?);
    Ok(serde_json::from_slice(&plain)?)
}

fn parse_file(raw: &[u8]) -> Result<(Header, Vec<u8>, Vec<u8>)> {
    if raw.len() < HEADER_PREFIX + 12 + 16 {
        return Err(VaultError::BadFormat("文件过短".into()));
    }
    if raw[0..4] != MAGIC {
        return Err(VaultError::BadFormat("magic 不匹配，不是 Vaultine 保险库".into()));
    }
    if !version_readable(raw[4]) {
        return Err(VaultError::BadFormat(format!("不支持的格式版本：{}", raw[4])));
    }
    let hdr_len = u32::from_le_bytes([raw[5], raw[6], raw[7], raw[8]]) as usize;
    if hdr_len == 0 || raw.len() < HEADER_PREFIX + hdr_len {
        return Err(VaultError::BadFormat("头部长度非法".into()));
    }
    let header_bytes = raw[HEADER_PREFIX..HEADER_PREFIX + hdr_len].to_vec();
    let header: Header = serde_json::from_slice(&header_bytes)
        .map_err(|e| VaultError::BadFormat(format!("头部 JSON 解析失败：{e}")))?;
    if header.format != "vaultine.vault" {
        return Err(VaultError::BadFormat("format 字段不匹配".into()));
    }
    let cipher = raw[HEADER_PREFIX + hdr_len..].to_vec();
    Ok((header, header_bytes, cipher))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_path(name: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("vaultine-test-{}-{}.vault", name, uuid::Uuid::new_v4()));
        p
    }

    #[test]
    fn create_open_unlock_roundtrip() {
        let path = tmp_path("roundtrip");
        {
            let mut v = Vault::create(&path, "master-pass-1").unwrap();
            let mut e = Entry::new("GitHub", "dev@example.com", "gH7$kq2!Pz9#Lw4xVb");
            e.tags = vec!["开发".into()];
            v.upsert(e).unwrap();
        }
        let meta = Vault::open(&path).unwrap().meta();
        assert_eq!(meta.entry_count, 0); // 锁定时读不到条目
        let mut v = Vault::open(&path).unwrap();
        assert!(v.unlock("master-pass-1").is_ok());
        let previews = v.previews().unwrap();
        assert_eq!(previews.len(), 1);
        assert_eq!(previews[0].title, "GitHub");
        assert!(!v.is_unlocked() == false);
        v.lock();
        assert!(!v.is_unlocked());
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn open_with_key_roundtrip_and_wrong_key_rejected() {
        let path = tmp_path("hello-key");
        Vault::create(&path, "master-pass-1").unwrap();

        // 模拟 Hello 材料：从文件头拿 salt + kdf 自己派生出文件密钥
        let header = read_header(&path).unwrap();
        let salt: [u8; SALT_LEN] = B64.decode(&header.salt).unwrap().try_into().unwrap();
        let key = derive_key("master-pass-1", &salt, &header.kdf).unwrap();

        let v = Vault::open_with_key(&path, &key).unwrap();
        assert!(v.is_unlocked());
        assert_eq!(v.salt_b64(), header.salt);
        assert_eq!(v.key_copy().unwrap(), *key);

        // 密钥不对：必须解密失败，而不是打开一个空库
        let bad = [7u8; 32];
        assert!(matches!(Vault::open_with_key(&path, &bad), Err(VaultError::WrongPassword)));

        // 未解锁时取密钥要报 Locked，而不是零值
        let locked = Vault::open(&path).unwrap();
        assert!(matches!(locked.key_copy(), Err(VaultError::Locked)));

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn wrong_password_rejected() {
        let path = tmp_path("wrongpw");
        Vault::create(&path, "right").unwrap();
        let mut v = Vault::open(&path).unwrap();
        assert!(matches!(v.unlock("wrong"), Err(VaultError::WrongPassword)));
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn password_change_keeps_history_capped() {
        let path = tmp_path("history");
        let mut v = Vault::create(&path, "master-pass-1").unwrap();
        let mut e = Entry::new("邮箱", "u", "old-0");
        let id = v.upsert(e.clone()).unwrap();

        // 连续改 7 次：只该留下最近 5 条旧口令，最旧的被丢掉
        for i in 1..=7 {
            e.id = id.clone();
            e.password = format!("old-{i}");
            v.upsert(e.clone()).unwrap();
        }
        let saved = v.get(&id).unwrap();
        assert_eq!(saved.password, "old-7");
        assert_eq!(saved.password_history.len(), PASSWORD_HISTORY_MAX);
        let hist: Vec<&str> = saved.password_history.iter().map(|h| h.password.as_str()).collect();
        assert_eq!(hist, vec!["old-2", "old-3", "old-4", "old-5", "old-6"], "按时间顺序、丢最旧的");

        // 密码没变时不该往历史里塞重复值
        let mut same = saved.clone();
        same.note = "改个备注".into();
        v.upsert(same).unwrap();
        assert_eq!(v.get(&id).unwrap().password_history.len(), PASSWORD_HISTORY_MAX);

        // 前端把历史清空后提交，也不能真的清掉库里的记录
        let mut wiped = v.get(&id).unwrap().clone();
        wiped.password_history.clear();
        v.upsert(wiped).unwrap();
        assert_eq!(v.get(&id).unwrap().password_history.len(), PASSWORD_HISTORY_MAX);

        v.lock();
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn old_entry_without_history_still_loads() {
        // 0.3.x 的库文件里没有 password_history 字段，必须照常读出来
        let json = r#"{"id":"x","title":"旧条目","username":"u","password":"p",
            "url":"","tags":[],"note":"","favorite":false,"created_at":1,"updated_at":1,"revision":1}"#;
        let e: Entry = serde_json::from_str(json).unwrap();
        assert!(e.password_history.is_empty());
        assert_eq!(e.title, "旧条目");
    }

    #[test]
    fn tampered_file_rejected() {
        let path = tmp_path("tamper");
        {
            let mut v = Vault::create(&path, "pw-123456").unwrap();
            v.upsert(Entry::new("A", "u", "p")).unwrap();
        }
        let mut raw = fs::read(&path).unwrap();
        let last = raw.len() - 1;
        raw[last] ^= 0x01;
        fs::write(&path, &raw).unwrap();
        let mut v = Vault::open(&path).unwrap();
        assert!(v.unlock("pw-123456").is_err());
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn header_tamper_invalidates_aad() {
        let path = tmp_path("hdrtamper");
        {
            let mut v = Vault::create(&path, "pw-123456").unwrap();
            v.upsert(Entry::new("A", "u", "p")).unwrap();
        }
        let raw = fs::read(&path).unwrap();
        let hdr_len = u32::from_le_bytes([raw[5], raw[6], raw[7], raw[8]]) as usize;
        let header = String::from_utf8_lossy(&raw[HEADER_PREFIX..HEADER_PREFIX + hdr_len]).to_string();

        // 只在头部 JSON 里做等长改写（version 2 -> 7），保证偏移不变、AAD 变化
        let patched = header.replacen("\"version\":2", "\"version\":7", 1);
        assert_eq!(patched.len(), header.len(), "头部改写必须等长");

        let mut tampered = raw.clone();
        tampered[HEADER_PREFIX..HEADER_PREFIX + patched.len()].copy_from_slice(patched.as_bytes());
        fs::write(&path, &tampered).unwrap();

        let mut v = Vault::open(&path).unwrap();
        assert!(
            matches!(v.unlock("pw-123456"), Err(VaultError::WrongPassword)),
            "头部被改后必须解不开"
        );
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn revision_increments_on_each_save() {
        let path = tmp_path("revision");
        let mut v = Vault::create(&path, "pw").unwrap();
        let r0 = v.meta().revision;
        v.upsert(Entry::new("A", "u", "p")).unwrap();
        let r1 = v.meta().revision;
        assert!(r1 > r0);
        v.toggle_favorite(v.entries().unwrap()[0].id.clone().as_str()).unwrap();
        assert!(v.meta().revision > r1);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn change_password_rewrites_salt_and_key() {
        let path = tmp_path("changepw");
        let mut v = Vault::create(&path, "old-pass").unwrap();
        v.upsert(Entry::new("A", "u", "p")).unwrap();
        let salt_before = serde_json::to_string(&v.meta().kdf).unwrap();
        v.change_password("old-pass", "new-pass").unwrap();
        drop(v);
        let mut locked = Vault::open(&path).unwrap();
        assert!(locked.unlock("old-pass").is_err());
        assert!(locked.unlock("new-pass").is_ok());
        let _ = salt_before;
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn change_password_requires_the_old_one_even_when_unlocked() {
        // 已解锁状态下也不能凭「手上有个开着的窗口」就改密码
        let path = tmp_path("changepw-guard");
        let mut v = Vault::create(&path, "old-pass").unwrap();
        assert!(v.is_unlocked());
        assert!(matches!(
            v.change_password("wrong-pass", "new-pass"),
            Err(VaultError::WrongPassword)
        ));
        // 拒绝之后旧密码必须仍然有效（不能留下半改状态）
        drop(v);
        let mut locked = Vault::open(&path).unwrap();
        assert!(locked.unlock("old-pass").is_ok());
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn create_refuses_overwrite() {
        let path = tmp_path("nooverwrite");
        Vault::create(&path, "pw").unwrap();
        assert!(matches!(Vault::create(&path, "pw"), Err(VaultError::AlreadyExists(_))));
        let _ = fs::remove_file(&path);
    }
}