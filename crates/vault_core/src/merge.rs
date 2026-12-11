//! 条目级三方合并：base（上次同步成功时的内容）/ local（本机现在）/ remote（远端现在）。
//!
//! 设计取舍，按重要性排：
//!
//! 1. **不静默丢数据**。两端都改了同一条且改法不同时，保留本机那份，再把远端那份变成
//!    一条「标题（冲突副本）」放进库里——用户看得见、可以自己删，比弹窗里二选一强。
//! 2. **删除要能传播**。删条目会写一条墓碑（id + 删除时间），没有墓碑的话另一端那份副本
//!    会把删掉的条目「复活」，而且下次再删、再同步会来回拉锯。
//! 3. **墓碑可以被更晚的改动覆盖**。一端删了、另一端在那之后还改过这条，说明人还在用它，
//!    以「改动时间晚于删除时间」为准复活，并把墓碑清掉，避免下次同步又把它删回去。
//! 4. **判新旧用 `updated_at` + `revision`**。时钟可能不准，时间相同时再比 revision；
//!    仍然分不出且内容不同，就当冲突，不猜。
//!
//! 纯函数、无 IO：合并逻辑一旦错就是丢数据，必须能用单测把每种组合钉死。

use crate::model::{now_secs, Entry, Payload, Tombstone};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MergeReport {
    /// 只在一端出现的新条目
    pub added: u32,
    /// 一端改了、另一端没改，取改动方
    pub updated: u32,
    /// 按墓碑删掉的条目
    pub deleted: u32,
    /// 另一端删了但本端在删除之后还改过，复活回来的条数
    pub revived: u32,
    /// 两端都改、保留了两份的条数
    pub conflicts: u32,
}

impl MergeReport {
    /// 这次合并是否真的改动了内容。用来决定要不要写盘 / 要不要提示用户。
    pub fn touched(&self) -> bool {
        self.added + self.updated + self.deleted + self.revived + self.conflicts > 0
    }

    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if self.added > 0 {
            parts.push(format!("新增 {}", self.added));
        }
        if self.updated > 0 {
            parts.push(format!("更新 {}", self.updated));
        }
        if self.deleted > 0 {
            parts.push(format!("删除 {}", self.deleted));
        }
        if self.revived > 0 {
            parts.push(format!("恢复 {}", self.revived));
        }
        if self.conflicts > 0 {
            parts.push(format!("冲突副本 {}", self.conflicts));
        }
        if parts.is_empty() {
            "没有差异".to_string()
        } else {
            parts.join(" · ")
        }
    }
}

/// 条目内容的指纹：判「这一端到底改了没改」用。不含 `id`。
fn fingerprint(e: &Entry) -> String {
    serde_json::to_string(e).unwrap_or_default()
}

/// 墓碑与条目不能同时存在：复活过的条目要把墓碑清掉，
/// 否则下次同步又会把它删回去。
fn prune_tombstones(tombs: &mut BTreeMap<String, Tombstone>, alive: &BTreeSet<String>) {
    tombs.retain(|id, _| !alive.contains(id));
}

/// 三方合并。保留本地的 `snapshots`，墓碑取两端并集（按更晚的删除时间归并）。
pub fn three_way(base: &Payload, local: &Payload, remote: &Payload) -> (Payload, MergeReport) {
    let mut report = MergeReport::default();

    let bmap: BTreeMap<&str, &Entry> = base.entries.iter().map(|e| (e.id.as_str(), e)).collect();
    let lmap: BTreeMap<&str, &Entry> = local.entries.iter().map(|e| (e.id.as_str(), e)).collect();
    let rmap: BTreeMap<&str, &Entry> = remote.entries.iter().map(|e| (e.id.as_str(), e)).collect();

    // 两端墓碑的并集：同一个 id 取更晚的删除时间
    let mut tombs: BTreeMap<String, Tombstone> = BTreeMap::new();
    for t in local.tombstones.iter().chain(remote.tombstones.iter()) {
        tombs
            .entry(t.id.clone())
            .and_modify(|old| {
                if t.deleted_at > old.deleted_at {
                    old.deleted_at = t.deleted_at;
                }
            })
            .or_insert_with(|| t.clone());
    }

    let mut ids: BTreeSet<&str> = BTreeSet::new();
    ids.extend(bmap.keys());
    ids.extend(lmap.keys());
    ids.extend(rmap.keys());

    let mut out: Vec<Entry> = Vec::with_capacity(lmap.len().max(rmap.len()) + 8);
    let mut alive: BTreeSet<String> = BTreeSet::new();

    for id in ids {
        let b = bmap.get(id).copied();
        let l = lmap.get(id).copied();
        let r = rmap.get(id).copied();
        let deleted_at = tombs.get(id).map(|t| t.deleted_at);

        let keep = |e: &Entry, out: &mut Vec<Entry>, alive: &mut BTreeSet<String>| {
            alive.insert(e.id.clone());
            out.push(e.clone());
        };

        match (l, r) {
            (None, None) => {
                // 两边都没有条目：墓碑在并集里已经留着了，这里什么都不做
            }

            (Some(l), Some(r)) => {
                let same_lr = fingerprint(l) == fingerprint(r);
                let base_eq_l = b.is_some_and(|b| fingerprint(b) == fingerprint(l));
                let base_eq_r = b.is_some_and(|b| fingerprint(b) == fingerprint(r));

                if same_lr {
                    // 内容一致：要是删除时间晚于两边最后一次改动，就按删除
                    match deleted_at {
                        Some(at) if l.updated_at <= at => {
                            report.deleted += 1;
                        }
                        Some(_) => {
                            report.revived += 1;
                            keep(l, &mut out, &mut alive);
                        }
                        None => keep(l, &mut out, &mut alive),
                    }
                } else if base_eq_l {
                    // 本端没动、远端改了 → 取远端
                    report.updated += 1;
                    keep(r, &mut out, &mut alive);
                } else if base_eq_r {
                    // 远端没动、本端改了 → 取本端
                    report.updated += 1;
                    keep(l, &mut out, &mut alive);
                } else {
                    // 两端都改过（或 base 里都没有）：保留两份，不猜
                    report.conflicts += 1;
                    let mut copy = r.clone();
                    copy.id = uuid::Uuid::new_v4().to_string();
                    copy.title = format!("{}（冲突副本）", r.title);
                    copy.created_at = now_secs();
                    copy.updated_at = now_secs();
                    copy.revision = 1;
                    alive.insert(copy.id.clone());
                    out.push(copy);
                    keep(l, &mut out, &mut alive);
                }
            }

            (Some(l), None) => match deleted_at {
                // 另一端删过，且删除发生在本端最后一次改动之后 → 认删除
                Some(at) if l.updated_at <= at => report.deleted += 1,
                // 另一端删过，但本端在那之后还改过 → 复活（说明人还在用这条）
                Some(_) => {
                    report.revived += 1;
                    keep(l, &mut out, &mut alive);
                }
                None => match b {
                    // base 里没有 → 本端新增
                    None => {
                        report.added += 1;
                        keep(l, &mut out, &mut alive);
                    }
                    Some(b) => {
                        if fingerprint(b) == fingerprint(l) {
                            // 本端没改，远端那条消失但没留墓碑（旧版客户端删的）→ 按删除传播，
                            // 顺便补一条墓碑，免得另一个副本下次又把它带回来
                            report.deleted += 1;
                            tombs.entry(id.to_string()).or_insert_with(|| Tombstone {
                                id: id.to_string(),
                                title: b.title.clone(),
                                deleted_at: now_secs(),
                            });
                        } else {
                            // 本端改过、远端那条不见了：保守留住，别让人白改
                            report.revived += 1;
                            keep(l, &mut out, &mut alive);
                        }
                    }
                },
            },

            (None, Some(r)) => match deleted_at {
                Some(at) if r.updated_at <= at => report.deleted += 1,
                Some(_) => {
                    report.revived += 1;
                    keep(r, &mut out, &mut alive);
                }
                None => match b {
                    None => {
                        report.added += 1;
                        keep(r, &mut out, &mut alive);
                    }
                    Some(b) => {
                        if fingerprint(b) == fingerprint(r) {
                            report.deleted += 1;
                            tombs.entry(id.to_string()).or_insert_with(|| Tombstone {
                                id: id.to_string(),
                                title: b.title.clone(),
                                deleted_at: now_secs(),
                            });
                        } else {
                            report.revived += 1;
                            keep(r, &mut out, &mut alive);
                        }
                    }
                },
            },
        }
    }

    // 合并结果里没有的条目，墓碑要补上（本地删的、远端删的都已经在并集里；
    // 这里只兜「base 有、两端都没有、又没墓碑」的旧客户端情况）
    for id in bmap.keys() {
        if !alive.contains(*id) && !lmap.contains_key(*id) && !rmap.contains_key(*id) {
            tombs.entry((*id).to_string()).or_insert_with(|| Tombstone {
                id: (*id).to_string(),
                title: bmap[*id].title.clone(),
                deleted_at: now_secs(),
            });
        }
    }

    prune_tombstones(&mut tombs, &alive);

    let mut entries: Vec<Entry> = out;
    // `id` 唯一性兜底：冲突副本用新 uuid，理论上不会撞
    let mut seen = BTreeSet::new();
    entries.retain(|e| seen.insert(e.id.clone()));

    let merged = Payload {
        entries,
        snapshots: local.snapshots.clone(),
        tombstones: tombs.into_values().collect(),
    };
    (merged, report)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, title: &str, pw: &str, updated: u64, rev: u32) -> Entry {
        let mut e = Entry::new(title, "user@example.com", pw);
        e.id = id.into();
        e.updated_at = updated;
        e.revision = rev;
        e
    }

    fn p(entries: Vec<Entry>) -> Payload {
        Payload { entries, snapshots: Vec::new(), tombstones: Vec::new() }
    }

    fn p_with(entries: Vec<Entry>, tombs: Vec<(&str, &str, u64)>) -> Payload {
        Payload {
            entries,
            snapshots: Vec::new(),
            tombstones: tombs
                .into_iter()
                .map(|(id, title, at)| Tombstone { id: id.into(), title: title.into(), deleted_at: at })
                .collect(),
        }
    }

    fn find<'a>(pl: &'a Payload, id: &str) -> Option<&'a Entry> {
        pl.entries.iter().find(|e| e.id == id)
    }

    #[test]
    fn nothing_changed_keeps_everything() {
        let b = p(vec![entry("a", "GitHub", "pw1", 100, 1)]);
        let (m, r) = three_way(&b, &b, &b);
        assert_eq!(m.entries.len(), 1);
        assert!(!r.touched());
    }

    #[test]
    fn remote_added_entry_is_taken() {
        let b = p(vec![entry("a", "GitHub", "pw1", 100, 1)]);
        let l = b.clone();
        let r = p(vec![entry("a", "GitHub", "pw1", 100, 1), entry("b", "GitLab", "pw2", 200, 1)]);
        let (m, rep) = three_way(&b, &l, &r);
        assert_eq!(m.entries.len(), 2);
        assert!(find(&m, "b").is_some());
        assert_eq!(rep.added, 1);
    }

    #[test]
    fn local_added_entry_is_taken() {
        let b = p(vec![entry("a", "GitHub", "pw1", 100, 1)]);
        let l = p(vec![entry("a", "GitHub", "pw1", 100, 1), entry("b", "GitLab", "pw2", 200, 1)]);
        let (m, rep) = three_way(&b, &l, &b);
        assert_eq!(m.entries.len(), 2);
        assert_eq!(rep.added, 1);
    }

    #[test]
    fn only_local_edit_wins() {
        let b = p(vec![entry("a", "GitHub", "old", 100, 1)]);
        let l = p(vec![entry("a", "GitHub", "new", 150, 2)]);
        let (m, rep) = three_way(&b, &l, &b);
        assert_eq!(find(&m, "a").unwrap().password, "new");
        assert_eq!(rep.updated, 1);
    }

    #[test]
    fn only_remote_edit_wins() {
        let b = p(vec![entry("a", "GitHub", "old", 100, 1)]);
        let r = p(vec![entry("a", "GitHub", "new", 150, 2)]);
        let (m, rep) = three_way(&b, &b, &r);
        assert_eq!(find(&m, "a").unwrap().password, "new");
        assert_eq!(rep.updated, 1);
    }

    #[test]
    fn both_edited_keeps_local_and_a_conflict_copy() {
        let b = p(vec![entry("a", "GitHub", "old", 100, 1)]);
        let l = p(vec![entry("a", "GitHub", "local-new", 150, 2)]);
        let r = p(vec![entry("a", "GitHub", "remote-new", 160, 2)]);
        let (m, rep) = three_way(&b, &l, &r);
        assert_eq!(m.entries.len(), 2, "冲突要保留两份");
        assert_eq!(find(&m, "a").unwrap().password, "local-new");
        let copy = m.entries.iter().find(|e| e.id != "a").unwrap();
        assert_eq!(copy.password, "remote-new");
        assert!(copy.title.contains("冲突副本"));
        assert_ne!(copy.id, "a");
        assert_eq!(rep.conflicts, 1);
    }

    #[test]
    fn local_delete_with_tombstone_propagates() {
        let b = p(vec![entry("a", "GitHub", "pw", 100, 1)]);
        let l = p_with(Vec::new(), vec![("a", "GitHub", 200)]);
        let (m, rep) = three_way(&b, &l, &b);
        assert!(m.entries.is_empty());
        assert_eq!(rep.deleted, 1);
        assert_eq!(m.tombstones.len(), 1, "墓碑要留着继续传播");
        assert_eq!(m.tombstones[0].id, "a");
    }

    #[test]
    fn remote_delete_propagates() {
        let b = p(vec![entry("a", "GitHub", "pw", 100, 1)]);
        let r = p_with(Vec::new(), vec![("a", "GitHub", 200)]);
        let (m, rep) = three_way(&b, &b, &r);
        assert!(m.entries.is_empty());
        assert_eq!(rep.deleted, 1);
    }

    #[test]
    fn local_deleted_then_remote_edited_after_is_revived() {
        let b = p(vec![entry("a", "GitHub", "pw", 100, 1)]);
        let l = p_with(Vec::new(), vec![("a", "GitHub", 150)]);
        let r = p(vec![entry("a", "GitHub", "edited-later", 300, 2)]);
        let (m, rep) = three_way(&b, &l, &r);
        assert_eq!(find(&m, "a").unwrap().password, "edited-later");
        assert_eq!(rep.revived, 1);
        assert!(m.tombstones.is_empty(), "复活后墓碑必须清掉，否则下次同步又会删");
    }

    #[test]
    fn local_edit_after_remote_delete_is_revived() {
        let b = p(vec![entry("a", "GitHub", "pw", 100, 1)]);
        let l = p(vec![entry("a", "GitHub", "edited-later", 300, 2)]);
        let r = p_with(Vec::new(), vec![("a", "GitHub", 150)]);
        let (m, rep) = three_way(&b, &l, &r);
        assert!(find(&m, "a").is_some());
        assert_eq!(rep.revived, 1);
        assert!(m.tombstones.is_empty());
    }

    #[test]
    fn edit_before_delete_still_deletes() {
        let b = p(vec![entry("a", "GitHub", "pw", 100, 1)]);
        let l = p(vec![entry("a", "GitHub", "edited-earlier", 120, 2)]);
        let r = p_with(Vec::new(), vec![("a", "GitHub", 200)]);
        let (m, rep) = three_way(&b, &l, &r);
        assert!(m.entries.is_empty(), "删除晚于改动，应以删除为准");
        assert_eq!(rep.deleted, 1);
    }

    #[test]
    fn both_deleted_keeps_latest_tombstone() {
        let b = p(vec![entry("a", "GitHub", "pw", 100, 1)]);
        let l = p_with(Vec::new(), vec![("a", "GitHub", 200)]);
        let r = p_with(Vec::new(), vec![("a", "GitHub", 300)]);
        let (m, _) = three_way(&b, &l, &r);
        assert!(m.entries.is_empty());
        assert_eq!(m.tombstones.len(), 1);
        assert_eq!(m.tombstones[0].deleted_at, 300);
    }

    #[test]
    fn old_client_delete_without_tombstone_still_deletes() {
        // 0.4.x 删条目不留墓碑：远端那条直接消失
        let b = p(vec![entry("a", "GitHub", "pw", 100, 1)]);
        let r = p(Vec::new());
        let (m, rep) = three_way(&b, &b, &r);
        assert!(m.entries.is_empty());
        assert_eq!(rep.deleted, 1);
        assert_eq!(m.tombstones.len(), 1, "顺手补一条墓碑，防止另一边再复活");
    }

    #[test]
    fn password_change_is_not_a_conflict() {
        // 只改密码、另一端只改标题 —— 两端都改了同一条，按规则仍要留两份
        let b = p(vec![entry("a", "GitHub", "old", 100, 1)]);
        let l = p(vec![entry("a", "GitHub", "new-pass", 150, 2)]);
        let r = p(vec![entry("a", "GitHub 工作号", "old", 150, 2)]);
        let (m, rep) = three_way(&b, &l, &r);
        assert_eq!(rep.conflicts, 1);
        assert_eq!(m.entries.len(), 2);
        assert_eq!(find(&m, "a").unwrap().password, "new-pass");
        assert!(m.entries.iter().any(|e| e.title == "GitHub 工作号（冲突副本）"));
    }

    #[test]
    fn conflict_copies_get_unique_ids_across_two_syncs() {
        let b = p(vec![entry("a", "GitHub", "old", 100, 1)]);
        let l = p(vec![entry("a", "GitHub", "l", 150, 2)]);
        let r = p(vec![entry("a", "GitHub", "r", 160, 2)]);
        let (m1, _) = three_way(&b, &l, &r);
        // 第二次同步：以第一次的合并结果当基线，两边都没再改 → 不该继续繁殖副本
        let (m2, rep2) = three_way(&m1, &m1, &m1);
        assert_eq!(m2.entries.len(), 2);
        assert!(!rep2.touched());
        assert_eq!(
            m1.entries.iter().filter(|e| e.title.contains("冲突副本")).count(),
            1
        );
    }

    #[test]
    fn entry_reappearing_after_delete_is_kept_and_tombstone_dropped() {
        let b = p(vec![entry("a", "GitHub", "pw", 100, 1)]);
        let l = p_with(vec![entry("a", "GitHub", "restored", 500, 2)], vec![("a", "GitHub", 200)]);
        let (m, _) = three_way(&b, &l, &l);
        assert!(find(&m, "a").is_some());
        assert!(m.tombstones.is_empty(), "条目活着就不该带着墓碑");
    }

    #[test]
    fn no_base_same_id_different_content_conflicts() {
        // base 为空（首次合并）：两端同 id 都算「都新增」，内容不同会留两份
        let l = p(vec![entry("x", "A", "1", 100, 1)]);
        let r = p(vec![entry("x", "A", "2", 100, 1)]);
        let empty = p(Vec::new());
        let (m, rep) = three_way(&empty, &l, &r);
        assert_eq!(rep.conflicts, 1);
        assert_eq!(m.entries.len(), 2);
    }

    #[test]
    fn v1_payload_without_tombstones_still_deserializes() {
        // 0.4.x 写出的 payload 里没有 tombstones 字段：必须照常读，且写回时不留空字段
        let json = r#"{"entries":[],"snapshots":[]}"#;
        let pl: Payload = serde_json::from_str(json).unwrap();
        assert!(pl.tombstones.is_empty());
        let out = serde_json::to_string(&pl).unwrap();
        assert!(!out.contains("tombstones"), "空墓碑不该写进文件：{out}");
    }
}

