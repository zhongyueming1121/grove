//! Local maintenance is separate from discovery. An assessment is
//! informational; removal repeats every check against the current filesystem.
use crate::{
    config::{Map, Settings},
    delivery, launcher,
    model::{Tag, Tree},
};
use crate::{i18n::tr, tr_format};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, path::PathBuf, process::Stdio};
use walkdir::WalkDir;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct History {
    pub title: String,
    pub id: String,
    pub versions: BTreeSet<String>,
    pub stamp: Option<i64>,
    pub members: Map<String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub removed: BTreeSet<String>,
}
pub fn remember(s: &mut Settings, trees: &[Tree]) -> bool {
    let mut current = Map::<History>::new();
    for t in trees
        .iter()
        .filter(|t| !t.unverified && !t.task_identity.is_empty())
    {
        let record = current
            .entry(t.task_identity.clone())
            .or_insert_with(|| History {
                title: t.task_title.clone(),
                id: t.task.clone(),
                ..Default::default()
            });
        let it = t.iteration(s.prefix).0;
        if !it.is_empty() {
            record.versions.insert(it.into());
        }
        record.stamp = record.stamp.max(t.changed);
        record.members.insert(
            t.id(),
            format!("{} · {} · {}", t.repo_label(), t.revision(), t.short()),
        );
    }
    let mut changed = false;
    for (id, mut rec) in current {
        // Retain intentionally removed paths across partial cleanups, but
        // allow a fresh checkout at the same path to supersede its record.
        if let Some(previous) = s.history.get(&id) {
            for path in &previous.removed {
                if !rec.members.contains_key(path)
                    && let Some(role) = previous.members.get(path)
                {
                    rec.members.insert(path.clone(), role.clone());
                    rec.removed.insert(path.clone());
                }
            }
            if !rec.removed.is_empty() {
                rec.versions.extend(previous.versions.iter().cloned());
            }
            rec.stamp = rec.stamp.max(previous.stamp);
        }
        if s.history.get(&id) != Some(&rec) {
            s.history.insert(id, rec);
            changed = true;
        }
    }
    changed
}
pub fn size(bytes: u64) -> String {
    if bytes >= 1 << 30 {
        format!("{:.2} GiB", bytes as f64 / (1u64 << 30) as f64)
    } else if bytes >= 1 << 20 {
        format!("{:.1} MiB", bytes as f64 / 1048576.)
    } else if bytes >= 1024 {
        format!("{:.1} KiB", bytes as f64 / 1024.)
    } else {
        format!("{bytes} B")
    }
}
#[derive(Debug, Clone)]
pub struct Assessment {
    pub path: PathBuf,
    pub bytes: u64,
    pub complete: bool,
    pub reasons: Vec<String>,
    pub target: String,
    pub tree: Tree,
    label: Option<Vec<u8>>,
    verified: bool,
}
impl Assessment {
    pub fn eligible(&self) -> bool {
        self.verified && self.complete && self.reasons.is_empty()
    }
}

pub fn assess(t: &Tree, s: &Settings, target: &str, remote: bool) -> Assessment {
    let mut a = Assessment {
        path: t.path.clone(),
        bytes: 0,
        complete: true,
        reasons: vec![],
        target: delivery::target(t, s, target),
        tree: t.clone(),
        label: None,
        verified: false,
    };
    if t.unverified || launcher::validate(t, s).is_err() {
        a.complete = false;
        a.reasons.push(tr("需刷新工作树身份").into());
        return a;
    }
    let mut nested = false;
    let mut it = WalkDir::new(&t.path)
        .follow_links(false)
        .same_file_system(true)
        .into_iter();
    while let Some(entry) = it.next() {
        let Ok(item) = entry else {
            a.complete = false;
            continue;
        };
        if item.file_name() == ".git" {
            if item.file_type().is_dir() {
                it.skip_current_dir();
            }
            continue;
        }
        if item.file_type().is_dir()
            && item.depth() > 0
            && item.path().join(".git").symlink_metadata().is_ok()
        {
            nested = true;
            it.skip_current_dir();
            continue;
        }
        if item.file_type().is_file() {
            if let Ok(m) = item.metadata() {
                a.bytes = a.bytes.saturating_add(m.len());
            } else {
                a.complete = false;
            }
        }
    }
    if !a.complete {
        a.reasons.push(tr("部分文件不可读").into());
    }
    if nested {
        a.reasons.push(tr("包含子仓库，处理后请重新检查").into());
    }
    if t.main || t.git.parent() != Some(t.common.join("worktrees").as_path()) {
        a.reasons.push(tr("主工作树或独立克隆").into());
    }
    if t.git.join("locked").try_exists().unwrap_or(true) {
        a.reasons.push(tr("工作树已锁定").into());
    }
    if s.roots.iter().any(|r| r.path.starts_with(&t.path)) {
        a.reasons.push(tr("包含扫描根目录").into());
    }
    if a.reasons.is_empty() {
        match clean(t) {
            Ok(label) => a.label = label,
            Err(e) => a.reasons.push(e.to_string()),
        }
    }
    if remote && a.reasons.is_empty() {
        match delivery::verify_cleanup(t, &a.target) {
            Ok(()) => a.verified = true,
            Err(e) => a.reasons.push(e.to_string()),
        }
    }
    a
}
fn clean(t: &Tree) -> Result<Option<Vec<u8>>> {
    let repo = git2::Repository::open(&t.path)?;
    let marker = t.path.join(".git");
    ensure!(
        repo.is_worktree() && marker.symlink_metadata()?.is_file(),
        tr("工作树登记异常")
    );
    let backlink = std::fs::read_to_string(t.git.join("gitdir"))?;
    ensure!(
        dunce::canonicalize(t.git.join(backlink.trim_end_matches(['\r', '\n'])))? == marker,
        tr("Git 登记指向其他位置")
    );
    ensure!(!t.git.join("locked").try_exists()?, tr("工作树已锁定"));
    ensure!(
        repo.state() == git2::RepositoryState::Clean,
        tr("仓库有未完成的操作")
    );
    ensure!(
        repo.head()?.target() == Some(git2::Oid::from_str(&t.sha)?),
        tr("当前提交有变化")
    );
    ensure!(repo.submodules()?.is_empty(), tr("包含子模块"));
    ensure!(
        !repo.index()?.iter().any(
            |entry| entry.flags & git2::IndexEntryFlag::VALID.bits() != 0
                || entry.flags_extended & git2::IndexEntryExtendedFlag::SKIP_WORKTREE.bits() != 0
        ),
        tr("索引含跳过检查的文件")
    );
    let mut opts = git2::StatusOptions::new();
    opts.include_ignored(true)
        .include_untracked(true)
        .recurse_untracked_dirs(true)
        .update_index(false);
    let entries = repo.statuses(Some(&mut opts))?;
    if let Some(item) = entries.get(0) {
        let reason = if item.status().is_ignored() {
            tr("有忽略文件")
        } else if item.status().is_wt_new() {
            tr("有未跟踪文件")
        } else {
            tr("有未提交修改")
        };
        let path = item.path().unwrap_or(tr("本地文件"));
        if entries.len() == 1 {
            anyhow::bail!("{reason} · {path}");
        }
        anyhow::bail!(tr_format!(
            "{reason} · {path} 等 {} 项",
            "{reason} · {path} and others ({} total)",
            entries.len()
        ));
    }
    let raw = match Tag::read_raw(&t.git) {
        Ok(bytes) => Some(bytes),
        Err(std::io::ErrorKind::NotFound) => None,
        Err(_) => anyhow::bail!(tr("无法核对工作树标签")),
    };
    let current = raw
        .as_deref()
        .map(|bytes| {
            Tag::parse(
                bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes),
                &t.reference(),
            )
        })
        .unwrap_or_default();
    ensure!(current == t.tag, tr("工作树标签已变化，请刷新"));
    Ok(raw)
}
pub fn remove(review: &Assessment, s: &Settings) -> Result<()> {
    ensure!(review.eligible(), tr("未通过清理检查"));
    let t = &review.tree;
    ensure!(t.path == review.path, tr("工作树信息失效"));
    let actual = assess(t, s, &review.target, true);
    ensure!(actual.eligible(), "{}", actual.reasons.join(" · "));
    ensure!(
        actual.bytes == review.bytes && actual.label == review.label,
        tr("文件或标签已变化，请重新检查")
    );
    launcher::validate(t, s)?;
    ensure!(clean(t)? == review.label, tr("工作树标签已变化"));
    let out = launcher::background_cli("git")?
        .current_dir(&t.common)
        .args(["worktree", "remove", "--"])
        .arg(&t.path)
        .stdin(Stdio::null())
        .output()?;
    ensure!(
        out.status.success() && !t.path.try_exists()?,
        tr("Git 未移除工作树，请刷新检查")
    );
    Ok(())
}

/// Only take items from the confirmed snapshot. A change to one checkout
/// must not widen the selection or prevent unrelated checkouts from finishing.
pub fn remove_selected(
    rows: &[Assessment],
    s: &Settings,
    mut proceed: impl FnMut(usize) -> bool,
) -> Vec<Result<()>> {
    let mut seen = BTreeSet::new();
    let valid = rows.iter().all(|r| r.eligible() && seen.insert(&r.path));
    let mut stopped = false;
    rows.iter()
        .enumerate()
        .map(|(i, r)| {
            ensure!(valid, tr("清理范围发生变化，请重新检查"));
            stopped = stopped || !proceed(i);
            ensure!(!stopped, tr("已停止后续清理"));
            remove(r, s)
        })
        .collect()
}
