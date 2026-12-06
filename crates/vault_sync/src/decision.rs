//! 同步决策：给定「本地现在是什么」「远端现在是什么」「上次同步时两边是什么」，
//! 算出这次该做什么。
//!
//! 抽成纯函数是刻意的。同步这类功能出错的方式是**静默丢数据**——判断错了照样返回成功，
//! 用户下次打开才发现少了几条。把判断从 IO 里剥出来，才能把每种组合都钉死在单测里。

use serde::{Deserialize, Serialize};

/// 本地文件的指纹。
///
/// `revision` / `device_id` 来自明文头（不用解密就能读），`digest` 是整份文件的 SHA-256。
/// 为什么要 digest：`revision` 只能发现「走正常保存流程」的改动，用户手动把另一台机器的
/// 文件拷过来、或者备份工具还原了一次，都可能让 revision 恰好对得上而内容其实变了。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalStamp {
    pub revision: u64,
    pub device_id: String,
    pub digest: String,
    pub len: u64,
}

/// 远端文件的可见信息，只来自 PROPFIND，不需要把文件下载下来。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteStamp {
    pub etag: Option<String>,
    pub len: u64,
    pub modified: Option<String>,
}

impl RemoteStamp {
    /// 两次 PROPFIND 看到的是不是同一份文件。
    ///
    /// ETag 优先；服务器不给 ETag 时退到「长度 + 修改时间」。
    /// 两者都拿不到时返回 `false`——宁可多下一次，也不能因为判不出而漏掉远端改动。
    pub fn same_as(&self, other: &RemoteStamp) -> bool {
        if let (Some(a), Some(b)) = (&self.etag, &other.etag) {
            return a == b && a != "\"\"";
        }
        self.len == other.len && self.modified.is_some() && self.modified == other.modified
    }
}

/// 上一次同步成功时两边的状态。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncProgress {
    pub local: LocalStamp,
    pub remote: RemoteStamp,
    pub at: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictKind {
    /// 首次配置时就发现远端已有保险库，不知道该以哪边为准
    FirstLink,
    /// 上次同步之后两边都改过
    BothChanged,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Action {
    /// 两边都没动，不用发请求体
    UpToDate,
    /// 把本地推上去
    Upload { first_time: bool },
    /// 把远端拉下来
    Download,
    /// 两边都动了，覆盖任何一边都会丢数据，必须由用户选
    Conflict { kind: ConflictKind },
}

/// 决策。
///
/// `remote == None` 表示远端还没有这个文件（首次上传）。
/// `last == None` 表示以前没成功同步过（首次关联）。
pub fn decide(local: &LocalStamp, remote: Option<&RemoteStamp>, last: Option<&SyncProgress>) -> Action {
    let Some(remote) = remote else {
        return Action::Upload { first_time: true };
    };
    // 远端有文件但从没同步过：既不知道哪个新，也不该擅自覆盖任何一边。
    let Some(last) = last else {
        return Action::Conflict { kind: ConflictKind::FirstLink };
    };

    let local_same = local == &last.local;
    let remote_same = remote.same_as(&last.remote);

    match (local_same, remote_same) {
        (true, true) => Action::UpToDate,
        (false, true) => Action::Upload { first_time: false },
        (true, false) => Action::Download,
        (false, false) => Action::Conflict { kind: ConflictKind::BothChanged },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local(rev: u64, digest: &str) -> LocalStamp {
        LocalStamp {
            revision: rev,
            device_id: "dev-a".into(),
            digest: digest.into(),
            len: 760,
        }
    }

    fn remote(etag: &str) -> RemoteStamp {
        RemoteStamp { etag: Some(etag.into()), len: 760, modified: None }
    }

    fn progress(l: LocalStamp, r: RemoteStamp) -> SyncProgress {
        SyncProgress { local: l, remote: r, at: 1_700_000_000 }
    }

    #[test]
    fn first_upload_when_remote_missing() {
        let a = decide(&local(1, "aa"), None, None);
        assert_eq!(a, Action::Upload { first_time: true });
    }

    #[test]
    fn first_link_with_existing_remote_is_conflict_not_overwrite() {
        // 远端已经有库、本地从没同步过：绝不能默认覆盖任意一边
        let a = decide(&local(3, "aa"), Some(&remote("\"x\"")), None);
        assert_eq!(a, Action::Conflict { kind: ConflictKind::FirstLink });
    }

    #[test]
    fn nothing_changed() {
        let l = local(5, "aa");
        let r = remote("\"x\"");
        let last = progress(l.clone(), r.clone());
        assert_eq!(decide(&l, Some(&r), Some(&last)), Action::UpToDate);
    }

    #[test]
    fn only_local_changed_uploads() {
        let l0 = local(5, "aa");
        let r = remote("\"x\"");
        let last = progress(l0, r.clone());
        let a = decide(&local(6, "bb"), Some(&r), Some(&last));
        assert_eq!(a, Action::Upload { first_time: false });
    }

    #[test]
    fn only_remote_changed_downloads() {
        let l = local(5, "aa");
        let last = progress(l.clone(), remote("\"x\""));
        let a = decide(&l, Some(&remote("\"y\"")), Some(&last));
        assert_eq!(a, Action::Download);
    }

    #[test]
    fn both_changed_is_conflict() {
        let last = progress(local(5, "aa"), remote("\"x\""));
        let a = decide(&local(6, "bb"), Some(&remote("\"y\"")), Some(&last));
        assert_eq!(a, Action::Conflict { kind: ConflictKind::BothChanged });
    }

    #[test]
    fn same_revision_but_different_bytes_still_counts_as_local_change() {
        // 用备份工具还原 / 从别的机器拷文件，revision 可能恰好相同，digest 才是真相
        let l0 = local(5, "aa");
        let last = progress(l0, remote("\"x\""));
        let a = decide(&local(5, "cc"), Some(&remote("\"x\"")), Some(&last));
        assert_eq!(a, Action::Upload { first_time: false });
    }

    #[test]
    fn missing_etag_falls_back_to_len_and_mtime() {
        let no_etag = |m: &str| RemoteStamp { etag: None, len: 760, modified: Some(m.into()) };
        assert!(no_etag("Mon").same_as(&no_etag("Mon")));
        assert!(!no_etag("Mon").same_as(&no_etag("Tue")));
        // 长度为 0 且都没有 mtime：判不出，必须返回 false
        let empty = RemoteStamp { etag: None, len: 0, modified: None };
        assert!(!empty.same_as(&empty));
    }

    #[test]
    fn weak_etag_compared_as_string() {
        let a = RemoteStamp { etag: Some("W/\"1\"".into()), len: 1, modified: None };
        let b = RemoteStamp { etag: Some("W/\"2\"".into()), len: 1, modified: None };
        assert!(!a.same_as(&b));
    }
}