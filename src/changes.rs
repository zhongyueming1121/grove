//! Local evidence only. A remote tracking branch can move on fetch or push,
//! and a linked checkout can start from an already populated feature branch.
use crate::model::Tree;
use crate::{i18n::tr, tr_format};
use git2::{Oid, Repository, RepositoryOpenFlags, Status, StatusOptions};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Changes {
    pub pending: Option<usize>,
    pub committed: Option<bool>,
}

impl Changes {
    pub fn has_pending(self) -> bool {
        self.pending.is_some_and(|n| n > 0)
    }

    pub fn has_changes(self) -> bool {
        self.has_pending() || self.committed == Some(true)
    }

    pub fn badge(self) -> Option<&'static str> {
        if self.has_pending() {
            Some(tr("未提交"))
        } else if self.committed == Some(true) {
            Some(tr("已提交"))
        } else {
            None
        }
    }

    pub fn detail(self) -> String {
        let local = match self.pending {
            Some(0) => tr("工作区干净").to_owned(),
            Some(n) => tr_format!("{n} 项未提交", "{n} uncommitted"),
            None => tr("工作区状态未知").to_owned(),
        };
        match self.committed {
            Some(true) => tr_format!("已提交 · {local}", "Committed · {local}"),
            Some(false) => local,
            None => tr_format!("{local} · 提交记录未知", "{local} · History unknown"),
        }
    }
}

pub(crate) fn read(t: &Tree) -> Changes {
    let Ok(repo) = Repository::open_ext(
        &t.path,
        RepositoryOpenFlags::NO_SEARCH,
        std::iter::empty::<&std::path::Path>(),
    ) else {
        return Changes::default();
    };
    if dunce::canonicalize(repo.path()).as_ref().ok() != Some(&t.git)
        || repo.head().ok().and_then(|h| h.target()) != Oid::from_str(&t.sha).ok()
    {
        return Changes::default();
    }
    let mut options = StatusOptions::new();
    options
        .include_untracked(true)
        .recurse_untracked_dirs(true)
        .include_ignored(false)
        .update_index(false);
    let pending = repo.statuses(Some(&mut options)).ok().map(|entries| {
        entries
            .iter()
            .filter(|e| {
                // An untracked nested repository is its own worktree, not a file
                // edited in its enclosing workspace.
                !(e.status() == Status::WT_NEW && e.path_bytes().ends_with(b"/"))
            })
            .count()
    });
    let committed = if t.sha.is_empty() || (t.main && t.task_key().is_empty()) {
        // An unassigned long-lived clone has no task boundary.
        Some(false)
    } else {
        local_commits(&repo, t)
    };
    Changes { pending, committed }
}

fn local_commits(repo: &Repository, t: &Tree) -> Option<bool> {
    // libgit2 can create an empty reflog when reading a missing one.
    if !t.git.join("logs/HEAD").symlink_metadata().ok()?.is_file() {
        return None;
    }
    let log = repo.reflog("HEAD").ok()?;
    let tip = Oid::from_str(&t.sha).ok()?;
    if log.get(0)?.id_new() != tip {
        return None;
    }
    let mut base = None;
    let mut expected = tip;
    for entry in log.iter() {
        let Some(message) = entry.message_bytes() else {
            break;
        };
        let action = message.split(|b| *b == b':').next()?;
        if action == b"checkout" || action == b"clone" || entry.id_old().is_zero() {
            break;
        }
        if !matches!(
            action,
            b"commit"
                | b"commit (amend)"
                | b"cherry-pick"
                | b"revert"
                | b"rebase (pick)"
                | b"rebase (continue)"
                | b"rebase (reword)"
                | b"rebase (squash)"
        ) {
            continue;
        }
        let id = entry.id_new();
        // Discard abandoned history after reset/amend, and empty commits.
        // The normal sequence is a chain. Only walk the graph across a gap
        // (e.g. a reset or a fast-forward), not once per local commit.
        if id != expected && id != tip && !repo.graph_descendant_of(tip, id).ok()? {
            continue;
        }
        let commit = repo.find_commit(id).ok()?;
        let parent = commit.parent(0).ok()?;
        expected = parent.id();
        if commit.tree_id() != parent.tree_id() {
            base = Some(parent.tree_id());
        }
    }
    match base {
        Some(tree) => Some(repo.find_commit(tip).ok()?.tree_id() != tree),
        None => Some(false),
    }
}
