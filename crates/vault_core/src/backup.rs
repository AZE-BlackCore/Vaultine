//! 历史版本：每次写盘前，把上一份**完整加密文件**整份复制到同目录的 `history/`。
//!
//! 为什么不是 `Payload::snapshots`：那只是操作日志（`{id, time, summary, revision}`），
//! 不含任何数据内容，回滚不了。真能救命的只有上一版完整文件——误删条目、
//! 改坏条目、程序把数据写歪，都能整份退回去。
//!
//! 备份文件本身就是加密的 `.vault`，不重新加密，也不接触明文；
//! 回滚后如果主密码换过（salt 不同），旧的密钥解不开新文件，必须重新输入主密码。

use crate::model::EntryPreview;
use crate::vault::{read_header, read_header_bytes, Result, Vault, VaultError};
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

/// 上传覆盖远端之前调用：把**远端当前那一份**存进 `history/`，命名带 `-remote` 后缀。
///
/// 为什么必须有：`PUT` 是整文件覆盖，本地一推，远端上一版就没了。以前遇到「同步把另一台
/// 机器的库覆盖掉」这种事故，只能靠对方机器本地的那份副本，没有就真丢了。现在覆盖前先留底，
/// 界面里的历史版本列表能直接看到、能回滚。
///
/// 名字里同样带 revision 与时间，和本地快照一起排序；`-remote` 后缀用来区分来源。
pub fn store_remote_snapshot(vault_path: &Path, bytes: &[u8]) -> Result<String> {
    let header = read_header_bytes(bytes)?;
    let dir = history_dir(vault_path);
    fs::create_dir_all(&dir)?;
    let name = format!("rev-{:05}-{}-remote.vault", header.revision, header.updated_at);
    let dest = dir.join(&name);
    if !dest.exists() {
        // tmp + rename：中途失败不会留下半截备份被列表当成可回滚版本
        let tmp = dir.join(format!("{name}.tmp"));
        fs::write(&tmp, bytes)?;
        fs::rename(&tmp, &dest)?;
    }
    prune(&dir)?;
    Ok(name)
}

/// 改主密码之后调用：把 `history/` 里还用旧盐加密的备份改成新主密码。
///
/// 不这么做的话，改密那一刻起所有旧备份都变成「打不开」——salt 变了，新密钥解不开旧文件，
/// 而旧密码用户往往当场就忘了。改密本来就要重写主库，顺手把这 5 份一起搬过去，
/// 代价是每次改密多几次 Argon2id（每份约 0.3–0.5 秒），换来的是改密后历史版本仍然可用。
///
/// 返回成功迁移的份数；单份失败只跳过（不阻断改密主流程），由调用方决定怎么提示。
pub fn rekey_all(vault_path: &Path, old_password: &str, new_password: &str) -> Result<usize> {
    let dir = history_dir(vault_path);
    if !dir.exists() {
        return Ok(0);
    }
    let mut done = 0usize;
    for entry in fs::read_dir(&dir)?.filter_map(|e| e.ok()) {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("vault") {
            continue;
        }
        // 逐份处理：解开 → 用新主密码重写。任何一份失败都不影响其它份。
        let Ok(mut v) = Vault::open(&path) else { continue };
        if v.unlock(old_password).is_err() {
            continue;
        }
        if v.change_password(old_password, new_password).is_ok() {
            done += 1;
        }
    }
    Ok(done)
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
    fn remote_snapshot_lands_in_history_and_is_listed() {
        let dir = tmp_dir("remote");
        let path = dir.join("v.vault");
        let mut v = Vault::create(&path, "pw-123456").unwrap();
        v.upsert(Entry::new("本地这条", "u", "p")).unwrap();
        drop(v);

        // 造一份「远端」字节：另起一个库，代表另一台机器上传的版本
        let remote_path = dir.join("remote-copy.vault");
        let mut r = Vault::create(&remote_path, "pw-123456").unwrap();
        r.upsert(Entry::new("远端那条", "u2", "p")).unwrap();
        drop(r);
        let bytes = fs::read(&remote_path).unwrap();

        let name = store_remote_snapshot(&path, &bytes).unwrap();
        assert!(name.ends_with("-remote.vault"), "命名应能区分来源：{name}");
        let backups = list(&path).unwrap();
        assert!(backups.iter().any(|b| b.name == name), "留底应出现在历史列表里");
        // 留底的内容就是远端那一份，按名字能回滚
        let restored = dir.join("restored.vault");
        fs::copy(history_dir(&path).join(&name), &restored).unwrap();
        let mut m = Vault::open(&restored).unwrap();
        m.unlock("pw-123456").unwrap();
        assert_eq!(m.entries().unwrap()[0].title, "远端那条");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rekey_all_keeps_old_backups_openable_after_password_change() {
        let dir = tmp_dir("rekey");
        let path = dir.join("v.vault");
        let mut v = Vault::create(&path, "pw-123456").unwrap();
        v.upsert(Entry::new("第一版", "u", "p")).unwrap();
        v.upsert(Entry::new("第二版", "u", "p")).unwrap();
        v.upsert(Entry::new("第三版", "u", "p")).unwrap();
        drop(v);
        let before = list(&path).unwrap();
        assert!(before.len() >= 2, "前置条件：至少有 2 份备份，实际 {}", before.len());

        let n = rekey_all(&path, "pw-123456", "pw-654321").unwrap();
        assert_eq!(n, before.len(), "每份备份都应重加密成功");

        // 用新主密码逐份打开：以前这里会全部 WrongPassword
        let mut opened = 0;
        let mut non_empty = 0;
        for b in &before {
            let restored = dir.join(format!("restored-{}.vault", b.name));
            fs::copy(history_dir(&path).join(&b.name), &restored).unwrap();
            let mut m = Vault::open(&restored).unwrap();
            m.unlock("pw-654321").unwrap();
            opened += 1;
            if !m.entries().unwrap().is_empty() {
                non_empty += 1;
            }
        }
        assert_eq!(opened, before.len());
        // 最早那份是「刚建库、还没有条目」的空库，所以只要求至少有一份能读出内容
        assert!(non_empty >= 1, "重加密后应仍能解出条目");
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