//! 历史版本：每次写盘前，把上一份**完整加密文件**整份复制到同目录的 `history/`。
//!
//! 为什么不是 `Payload::snapshots`：那只是操作日志（`{id, time, summary, revision}`），
//! 不含任何数据内容，回滚不了。真能救命的只有上一版完整文件——误删条目、
//! 改坏条目、程序把数据写歪，都能整份退回去。
//!
//! 备份文件本身就是加密的 `.vault`，不重新加密，也不接触明文；
//! 回滚后如果主密码换过（salt 不同），旧的密钥解不开新文件，必须重新输入主密码。

use crate::model::EntryPreview;
use crate::vault::{read_header, Result, Vault, VaultError};
use std::fs;
use std::path::{Path, PathBuf};

/// 保留的历史版本份数（不含当前文件）
pub const KEEP_BACKUPS: usize = 5;
const HISTORY_DIR: &str = "history";

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct BackupInfo {
    pub name: String,
    pub revision: u64,
    pub updated_at: u64,
    pub size: u64,
}

pub fn history_dir(vault_path: &Path) -> PathBuf {
    vault_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(HISTORY_DIR)
}

/// 写盘前调用：把当前文件留一份。失败不阻塞主流程（调用方只打日志）。
pub fn backup_before_write(vault_path: &Path) -> Result<()> {
    if !vault_path.exists() {
        return Ok(());
    }
    let header = read_header(vault_path)?;
    let dir = history_dir(vault_path);
    fs::create_dir_all(&dir)?;
    // 名字里带 revision 与时间戳：零填充保证按名字排序就是按版本排序
    let dest = dir.join(format!("rev-{:05}-{}.vault", header.revision, header.updated_at));
    if !dest.exists() {
        fs::copy(vault_path, &dest)?;
    }
    prune(&dir)?;
    Ok(())
}

/// 超出上限的老备份直接删掉，避免 history 目录无限增长。
fn prune(dir: &Path) -> Result<()> {
    let mut names: Vec<String> = fs::read_dir(dir)?
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n.ends_with(".vault"))
        .collect();
    names.sort();
    if names.len() > KEEP_BACKUPS {
        for old in &names[..names.len() - KEEP_BACKUPS] {
            let _ = fs::remove_file(dir.join(old));
        }
    }
    Ok(())
}

/// 列出可用历史版本，最新的排前面。
pub fn list(vault_path: &Path) -> Result<Vec<BackupInfo>> {
    let dir = history_dir(vault_path);
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for entry in fs::read_dir(&dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.ends_with(".vault") {
            continue;
        }
        let path = entry.path();
        // 只读头部就够（明文头，不需要主密码）；损坏的半截文件跳过，别让它挡住列表
        if let Ok(header) = read_header(&path) {
            out.push(BackupInfo {
                name,
                revision: header.revision,
                updated_at: header.updated_at,
                size: entry.metadata().map(|m| m.len()).unwrap_or(0),
            });
        }
    }
    out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then(b.revision.cmp(&a.revision)));
    Ok(out)
}

/// 只读预览某个历史版本：用**当前**库的密钥解开一份备份，返回条目摘要（不含密码）。
///
/// 备份的 salt 与当前文件一致才能解开——换过主密码之后，旧备份属于旧盐，这里会返回
/// `WrongPassword`，界面据此提示「该版本用旧主密码加密，无法预览」。
/// 不能为了预览去问用户主密码：解锁过的会话里已经有文件密钥，问密码等于多一次暴露面。
pub fn preview(vault_path: &Path, name: &str, key: &[u8; 32]) -> Result<Vec<EntryPreview>> {
    let src = safe_backup_path(vault_path, name)?;
    let vault = Vault::open_with_key(&src, key)?;
    vault.previews()
}

/// 只接受 `history/` 下的纯文件名，挡住 `../` 之类的路径穿越。
fn safe_backup_path(vault_path: &Path, name: &str) -> Result<PathBuf> {
    if name.is_empty() || name.contains('/') || name.contains('\\') || name.contains("..") {
        return Err(VaultError::BadFormat("备份文件名非法".into()));
    }
    let src = history_dir(vault_path).join(name);
    if !src.exists() {
        return Err(VaultError::NotFound(name.to_string()));
    }
    Ok(src)
}

/// 用某个历史版本覆盖当前库。调用方负责先把内存里的密钥擦掉并强制重新解锁。
pub fn restore(vault_path: &Path, name: &str) -> Result<()> {
    let src = safe_backup_path(vault_path, name)?;
    // 先确认它确实是合法保险库，别把垃圾复制成主库
    read_header(&src)?;
    // 恢复前也把当前文件留一份：万一恢复错了（点错行），还能退回到刚才那个版本
    backup_before_write(vault_path)?;

    // 原子替换：写临时文件再改名，中途失败不会留下半个库
    let tmp = vault_path.with_extension("vault.restore");
    fs::copy(&src, &tmp)?;
    fs::rename(&tmp, vault_path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Entry;
    use crate::Vault;

    fn tmp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vaultine-backup-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn every_save_leaves_one_backup_and_keeps_five() {
        let dir = tmp_dir("keep5");
        let path = dir.join("v.vault");
        let mut v = Vault::create(&path, "pw-123456").unwrap();
        // 每次保存都会先把上一版复制进 history/，所以 10 次保存最多留 5 份
        for i in 0..10 {
            v.upsert(Entry::new(format!("E{i}"), "u", "p")).unwrap();
        }
        let backups = list(&path).unwrap();
        assert_eq!(backups.len(), KEEP_BACKUPS, "应只保留 {KEEP_BACKUPS} 份");
        // 最新的那份就是倒数第二次保存的内容
        assert!(backups[0].revision >= backups[backups.len() - 1].revision);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn restore_brings_back_old_content_and_needs_old_password() {
        let dir = tmp_dir("restore");
        let path = dir.join("v.vault");
        let mut v = Vault::create(&path, "pw-123456").unwrap();
        v.upsert(Entry::new("保留的条目", "u", "p")).unwrap();
        let keep_revision = v.meta().revision;
        v.upsert(Entry::new("后来加的", "u", "p")).unwrap();
        v.upsert(Entry::new("再多一条", "u", "p")).unwrap();
        assert_eq!(v.entries().unwrap().len(), 3);
        drop(v);

        let backups = list(&path).unwrap();
        let target = backups
            .iter()
            .find(|b| b.revision == keep_revision)
            .expect("应能找到含 1 条目的那份备份")
            .name
            .clone();
        restore(&path, &target).unwrap();

        // 回滚后的文件仍用原密码，条目数退回到备份时的状态
        let mut v = Vault::open(&path).unwrap();
        v.unlock("pw-123456").unwrap();
        assert_eq!(v.entries().unwrap().len(), 1, "应退回到只有 1 条目的版本");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn restore_rejects_path_traversal() {
        let dir = tmp_dir("traversal");
        let path = dir.join("v.vault");
        Vault::create(&path, "pw-123456").unwrap();
        assert!(matches!(restore(&path, "../v.vault"), Err(VaultError::BadFormat(_))));
        assert!(matches!(preview(&path, "../v.vault", &[0u8; 32]), Err(VaultError::BadFormat(_))));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn preview_shows_old_entries_and_refuses_after_password_change() {
        let dir = tmp_dir("preview");
        let path = dir.join("v.vault");
        let mut v = Vault::create(&path, "pw-123456").unwrap();
        v.upsert(Entry::new("旧版本里的条目", "old-user", "p")).unwrap();
        v.upsert(Entry::new("第二个", "u2", "p")).unwrap();
        let key = v.key_copy().unwrap();
        // 再存一次，history 里出现「只有 1 条」的那一版
        v.upsert(Entry::new("第三个", "u3", "p")).unwrap();
        drop(v);

        let backups = list(&path).unwrap();
        let names: Vec<String> = backups.iter().map(|b| b.name.clone()).collect();
        // 每份备份都应能读出来，且不含密码字段本身
        let mut counts = Vec::new();
        for n in &names {
            counts.push(preview(&path, n, &key).unwrap().len());
        }
        assert!(counts.iter().any(|c| *c == 2), "应能看到只有 2 条的那一版：{counts:?}");

        // 换主密码后 salt 变了，旧备份用新密钥解不开
        let mut v = Vault::open(&path).unwrap();
        v.unlock("pw-123456").unwrap();
        v.change_password("pw-123456", "pw-654321").unwrap();
        let new_key = v.key_copy().unwrap();
        drop(v);
        assert!(matches!(
            preview(&path, &names[0], &new_key),
            Err(VaultError::WrongPassword)
        ));
        let _ = fs::remove_dir_all(&dir);
    }
}