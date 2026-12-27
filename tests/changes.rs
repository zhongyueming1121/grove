use grove::{changes::Changes, config::Settings, model::Tree, scan::scan};
use std::{fs, path::Path, process::Command, sync::atomic::AtomicBool};

fn git(root: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args([
            "-c",
            "user.name=Grove",
            "-c",
            "user.email=grove@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.autocrlf=false",
        ])
        .args(args)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn setup() -> tempfile::TempDir {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    git(root, &["init", "-b", "main", "base"]);
    let base = root.join("base");
    fs::write(base.join(".gitignore"), "ignored/\n").unwrap();
    fs::write(base.join("file"), "start").unwrap();
    git(&base, &["add", "."]);
    git(&base, &["commit", "-m", "baseline"]);
    git(&base, &["worktree", "add", "-b", "task/demo", "../业务 A"]);
    git(&base, &["worktree", "add", "--detach", "../reference"]);
    temp
}

fn read(root: &Path) -> Vec<Tree> {
    let mut s = Settings::default();
    s.add_root(root).unwrap();
    s.linked = true;
    let result = scan(&s, &AtomicBool::new(false), |_| {});
    assert!(result.errors.is_empty(), "{:?}", result.errors);
    result.trees
}

fn status(trees: &[Tree], name: &str) -> Changes {
    trees
        .iter()
        .find(|t| t.path.ends_with(name))
        .unwrap()
        .changes
}

#[test]
fn cleanup_rechecks_files_locks_and_merge_and_preserves_branch() {
    use grove::maintenance::{assess, remember, remove};
    use grove::query::{Filter, HISTORY};
    let d = setup();
    let root = d.path();
    let base = root.join("base");
    let work = root.join("业务 A");
    let remote = root.join("origin.git");
    git(root, &["clone", "--bare", "base", remote.to_str().unwrap()]);
    git(
        &base,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    let mut s = Settings::default();
    s.add_root(&base).unwrap();
    let trees = read(&base);
    let t = trees.iter().find(|t| t.path.ends_with("业务 A")).unwrap();
    assert!(remember(&mut s, &trees));
    assert!(!remember(&mut s, &trees));
    assert!(assess(t, &s, "main", true).eligible());
    let info = s.task_info.entry(t.task_identity.clone()).or_default();
    info.note = "保留验收材料".into();
    assert!(!assess(t, &s, "main", false).eligible());
    assert!(!assess(t, &s, "missing", true).eligible());
    assert!(!assess(trees.iter().find(|r| r.main).unwrap(), &s, "main", true).eligible());
    let review = assess(t, &s, "main", true);
    assert!(review.eligible(), "{:?}", review.reasons);
    assert!(review.bytes > 0);
    fs::write(work.join("user-note"), "private").unwrap();
    assert!(remove(&review, &s).is_err());
    assert!(work.join("user-note").exists());
    fs::remove_file(work.join("user-note")).unwrap();
    fs::create_dir(work.join("ignored")).unwrap();
    fs::write(work.join("ignored/cache"), "tmp").unwrap();
    assert!(!assess(t, &s, "main", true).eligible());
    fs::remove_file(work.join("ignored/cache")).unwrap();
    fs::remove_dir(work.join("ignored")).unwrap();
    git(&work, &["update-index", "--assume-unchanged", "file"]);
    assert!(!assess(t, &s, "main", true).eligible());
    git(&work, &["update-index", "--no-assume-unchanged", "file"]);
    git(&work, &["update-index", "--skip-worktree", "file"]);
    assert!(!assess(t, &s, "main", true).eligible());
    git(&work, &["update-index", "--no-skip-worktree", "file"]);
    git(&base, &["worktree", "lock", "../业务 A"]);
    assert!(!assess(t, &s, "main", true).eligible());
    git(&base, &["worktree", "unlock", "../业务 A"]);
    remove(&review, &s).unwrap();
    assert!(!work.exists() && base.join("file").exists());
    git(&base, &["show-ref", "--verify", "refs/heads/task/demo"]);
    {
        let f = Filter {
            scope: HISTORY,
            query: "保留验收".into(),
            ..Default::default()
        };
        let result = f.run(&[], &s, chrono::Local::now());
        assert_eq!(result.task_count, 1);
        assert!(result.visible.is_empty());
    }
    assert_eq!(
        Filter {
            scope: HISTORY,
            ..Default::default()
        }
        .run(&trees, &s, chrono::Local::now())
        .task_count,
        0
    );
}
#[test]
fn cleanup_preserves_unmerged_detached_commits_and_rechecks_nested_roots_and_tags() {
    use grove::maintenance::{assess, remove_selected};
    let d = setup();
    let base = d.path().join("base");
    let work = d.path().join("业务 A");
    let reference = d.path().join("reference");
    let remote = d.path().join("remote.git");
    git(
        d.path(),
        &["clone", "--bare", "base", remote.to_str().unwrap()],
    );
    git(
        &base,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    let mut s = Settings::default();
    s.add_root(&base).unwrap();
    let trees = read(&base);
    let get = |name: &str| trees.iter().find(|t| t.path.ends_with(name)).unwrap();
    let a = assess(get("业务 A"), &s, "main", true);
    let b = assess(get("reference"), &s, "main", true);
    assert!(a.eligible() && b.eligible());
    assert!(
        remove_selected(&[a.clone(), a.clone()], &s, |_| true)
            .iter()
            .all(Result::is_err)
    );
    let stopped = remove_selected(&[a.clone(), b.clone()], &s, |i| i > 0);
    assert!(stopped.iter().all(Result::is_err));
    assert!(work.is_dir() && reference.is_dir());
    git(&work, &["init", "nested"]);
    assert!(!assess(get("业务 A"), &s, "main", true).eligible());
    git(
        &reference,
        &["commit", "--allow-empty", "-m", "unpublished"],
    );
    let results = remove_selected(&[a, b], &s, |_| true);
    assert!(results.iter().all(Result::is_err));
    assert!(work.join("nested/.git").exists() && reference.is_dir());
    let updated = read(&base);
    let t = updated
        .iter()
        .find(|t| t.path.ends_with("reference"))
        .unwrap();
    assert!(!assess(t, &s, "main", true).eligible());
    git(&reference, &["push", "origin", "HEAD:refs/heads/main"]);
    let review = assess(t, &s, "main", true);
    assert!(review.eligible());
    fs::write(
        t.git.join("worktree-label.json"),
        format!(r#"{{"version":1,"ref":"{}","iteration":"123"}}"#, t.sha),
    )
    .unwrap();
    assert!(remove_selected(&[review], &s, |_| true)[0].is_err());
    assert!(reference.is_dir());
}

#[test]
fn delivery_verifies_local_remote_without_fetch_or_push() {
    use grove::delivery::{Mode, check, checklist};
    let d = setup();
    let base = d.path().join("base");
    let work = d.path().join("业务 A");
    let remote = d.path().join("remote.git");
    git(
        d.path(),
        &["clone", "--bare", "base", remote.to_str().unwrap()],
    );
    git(
        &base,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    fs::write(work.join("file"), "work").unwrap();
    git(&work, &["commit", "-am", "change"]);
    let mut s = Settings::default();
    s.add_root(&base).unwrap();
    let trees = read(&base);
    let t = trees.iter().find(|t| t.path.ends_with("业务 A")).unwrap();
    let inspect = || check(t, &s, "main", Mode::Remote);
    let c = inspect();
    assert_eq!(c.push, "待推送", "{c:?}");
    assert!(!c.verified_merge);
    assert_eq!(check(t, &s, "main", Mode::Local).push, "推送未知");
    git(&work, &["push", "origin", "HEAD:refs/heads/task/demo"]);
    assert_eq!(inspect().push, "已推送");
    git(&work, &["push", "origin", "HEAD:refs/heads/main"]);
    let c = inspect();
    assert!(c.verified_merge);
    assert!(checklist(&[c]).contains("已合入"));
    assert!(!check(t, &s, "task/demo", Mode::Remote).verified_merge);
    assert!(!check(t, &s, "missing", Mode::Remote).verified_merge);
    fs::write(work.join("file"), "more").unwrap();
    git(&work, &["commit", "-am", "more"]);
    assert!(!inspect().verified_merge);
}
#[test]
fn staged_unstaged_untracked_ignored_and_committed_are_local_to_each_tree() {
    let temp = setup();
    let base = temp.path().join("base");
    let a = temp.path().join("业务 A");
    fs::create_dir(a.join("ignored")).unwrap();
    fs::write(a.join("ignored/cache"), "build").unwrap();
    assert_eq!(status(&read(&base), "业务 A").badge(), None);
    fs::write(a.join("file"), "edited").unwrap();
    assert_eq!(status(&read(&base), "业务 A").pending, Some(1));
    git(&a, &["add", "file"]);
    assert_eq!(status(&read(&base), "业务 A").badge(), Some("未提交"));
    git(&a, &["commit", "-m", "implement"]);
    let trees = read(&base);
    assert_eq!(trees.len(), 3);
    assert_eq!(
        status(&trees, "业务 A"),
        Changes {
            pending: Some(0),
            committed: Some(true)
        }
    );
    assert_eq!(status(&trees, "base").badge(), None);
    assert_eq!(status(&trees, "reference").badge(), None);
    fs::create_dir(a.join("dir")).unwrap();
    fs::write(a.join("dir/new"), "new").unwrap();
    assert_eq!(
        status(&read(&base), "业务 A").detail(),
        "已提交 · 1 项未提交"
    );
    fs::remove_file(a.join("dir/new")).unwrap();
    git(&a, &["revert", "--no-edit", "HEAD"]);
    assert_eq!(status(&read(&base), "业务 A").badge(), None);
}

#[test]
fn checkout_fast_forward_empty_commit_and_reset_are_not_development() {
    let temp = setup();
    let root = temp.path();
    let a = root.join("业务 A");
    let base = root.join("base");
    fs::write(base.join("file"), "upstream").unwrap();
    git(&base, &["commit", "-am", "new content"]);
    git(&a, &["merge", "--ff-only", "main"]);
    git(&a, &["commit", "--allow-empty", "-m", "no file change"]);
    assert_eq!(status(&read(root), "业务 A").badge(), None);
    let b = root.join("reference");
    git(&b, &["checkout", "--detach", "main"]);
    assert_eq!(status(&read(root), "reference").badge(), None);
    fs::write(b.join("file"), "local").unwrap();
    git(&b, &["commit", "-am", "detached edit"]);
    assert_eq!(status(&read(root), "reference").badge(), Some("已提交"));
    git(&b, &["reset", "--hard", "main"]);
    assert_eq!(status(&read(root), "reference").badge(), None);
}

#[test]
fn pushed_edits_are_counted_only_in_the_tree_that_made_them() {
    let temp = setup();
    let root = temp.path();
    let a = root.join("业务 A");
    git(root, &["init", "--bare", "remote.git"]);
    git(&a, &["remote", "add", "origin", "../remote.git"]);
    fs::write(a.join("file"), "local").unwrap();
    git(&a, &["commit", "-am", "work"]);
    git(&a, &["commit", "--amend", "-m", "updated"]);
    git(&a, &["push", "-u", "origin", "task/demo"]);
    git(
        &root.join("reference"),
        &["checkout", "--detach", "task/demo"],
    );
    let trees = read(&a);
    assert_eq!(status(&trees, "业务 A").badge(), Some("已提交"));
    assert_eq!(status(&trees, "reference").badge(), None);
}

#[test]
fn nested_repository_does_not_dirty_parent_or_restore_cached_changes() {
    let temp = setup();
    let a = temp.path().join("业务 A");
    git(&a, &["init", "-b", "main", "nested"]);
    fs::write(a.join("nested/new"), "new").unwrap();
    let trees = read(&a);
    assert_eq!(status(&trees, "业务 A").badge(), None);
    assert_eq!(status(&trees, "nested").badge(), Some("未提交"));
    let bytes = serde_json::to_vec(&trees).unwrap();
    let cached: Vec<Tree> = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(status(&cached, "nested"), Changes::default());
}

#[test]
fn missing_head_log_is_unknown_and_remains_absent() {
    let temp = setup();
    let a = temp.path().join("业务 A");
    let tree = grove::scan::inspect(&dunce::canonicalize(&a).unwrap()).unwrap();
    let log = tree.git.join("logs/HEAD");
    fs::remove_file(&log).unwrap();
    fs::write(a.join("file"), "edited").unwrap();
    let state = status(&read(&a), "业务 A");
    assert_eq!(state.committed, None);
    assert_eq!(state.badge(), Some("未提交"));
    assert!(!log.exists());
}
