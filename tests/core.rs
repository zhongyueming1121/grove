use chrono::{Local, TimeZone};
use git2::Repository;
use grove::{config::*, launcher::*, model::*, query::*, scan::*, theme};
use serde_json::json;
use std::{
    cmp::Ordering as Cmp,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};
use tempfile::{TempDir, tempdir};

fn repo(p: &Path) -> Repository {
    let r = Repository::init(p).unwrap();
    let sig = git2::Signature::now("Grove test", "test@example.invalid").unwrap();
    r.set_head("refs/heads/2028.0.1.1/feat/test").unwrap();
    {
        let oid = r.index().unwrap().write_tree().unwrap();
        let tree = r.find_tree(oid).unwrap();
        r.commit(Some("HEAD"), &sig, &sig, "fixture", &tree, &[])
            .unwrap();
    }
    r
}
#[test]
fn origin_identity_ignores_credentials_not_namespaces() {
    use grove::discovery::remote_key;
    let key = remote_key("git@EXAMPLE.test:team/Api.git").unwrap();
    assert_eq!(key, "origin:example.test/team/Api");
    for url in [
        "https://example.test/team/Api.git/",
        "ssh://git@example.test:22/team/Api",
    ] {
        assert_eq!(remote_key(url).unwrap(), key);
    }
    for other in [
        "ssh://git@example.test:2201/team/Api",
        "https://example.test/team/api",
        "https://example.test/org/Api.git",
    ] {
        assert_ne!(remote_key(other).unwrap(), key);
    }
    for local in [
        "/tmp/a.git",
        "../a.git",
        "file:///repo",
        "C:\\work\\a",
        "https://example.test/repo?view=summary",
    ] {
        assert!(remote_key(local).is_none());
    }
}

#[test]
fn clone_preferences_migrate_per_field_and_preserve_conflicts() {
    let (_d, mut s, p) = setup();
    let first = repo(&p.join("copy-1"));
    let second = repo(&p.join("copy-2"));
    first
        .remote("origin", "git@example.test:team/api.git")
        .unwrap();
    second
        .remote("origin", "https://example.test/team/api")
        .unwrap();
    let a = run(&s).trees;
    assert_eq!(a[0].repository(), a[1].repository());
    assert!(a.iter().all(|t| t.repo_label() == "api"));
    let k0 = a[0].local_key().to_owned();
    let k1 = a[1].local_key().to_owned();
    s.repo_apps.insert(k0.clone(), "Cursor".into());
    s.repo_apps.insert(k1.clone(), "Zed".into());
    s.repo_types.insert(k1.clone(), "Java".into());
    assert!(grove::discovery::migrate(&mut s, &a));
    assert_eq!(s.app(&a[0]), "Cursor");
    assert_eq!(s.app(&a[1]), "Zed");
    assert!(a.iter().all(|t| t.language(&s) == "Java"));
    assert!(!grove::discovery::migrate(&mut s, &a));
    s.repo_apps.remove(&k1);
    assert!(grove::discovery::migrate(&mut s, &a));
    assert!(a.iter().all(|t| s.app(t) == "Cursor"));
    assert!(!s.repo_apps.contains_key(&k0));
}

#[test]
fn app_shortcuts_default_on_and_persist_independently_of_other_preferences() {
    let dir = tempdir().unwrap();
    let db = Store::open(dir.path()).unwrap();
    assert!(db.read().unwrap().shortcuts);
    let mut settings: Settings = serde_json::from_value(json!({"zoom":125})).unwrap();
    assert!(settings.shortcuts);
    for enabled in [false, true] {
        settings.shortcuts = enabled;
        db.save(&settings).unwrap();
        let restored = Store::open(dir.path()).unwrap().read().unwrap();
        assert_eq!(restored.shortcuts, enabled);
        assert_eq!(restored.zoom, 125);
    }
}

#[test]
fn linked_defaults_on_and_remembers_an_explicit_opt_out() {
    let dir = tempdir().unwrap();
    let db = Store::open(dir.path()).unwrap();
    assert!(db.read().unwrap().linked);
    let mut old: Settings = serde_json::from_value(json!({
        "roots":[{"alias":"Demo","path":dir.path()}],
        "hide_main":true,
        "task_stars":["workspace:ABC"],
        "repo_apps":{"project":"GoLand"}
    }))
    .unwrap();
    old.normalize();
    assert!(old.linked && old.nested && old.automatic);
    assert_eq!(old.nested_depth, 4);
    assert!(!old.roots[0].extra && !old.roots[0].paused && old.roots[0].owner.is_none());
    assert_eq!(old.roots[0].alias, "Demo");
    assert!(
        serde_json::to_value(&old)
            .unwrap()
            .get("hide_main")
            .is_none()
    );
    old.linked = false;
    db.save(&old).unwrap();
    drop(db);
    let loaded = Store::open(dir.path()).unwrap().read().unwrap();
    assert!(!loaded.linked);
    assert_eq!(loaded.repo_apps["project"], "GoLand");
    assert_eq!(
        serde_json::to_value(&loaded).unwrap()["task_stars"],
        json!(["workspace:ABC"])
    );
}

#[test]
fn smart_nested_discovery_is_bounded_and_revalidates_its_anchor() {
    let (_d, mut s, p) = setup();
    let primary = p.join("开发空间");
    let r = repo(&primary);
    s.roots = vec![Root::new(&primary)];
    let linked = p.join("assistant A");
    r.worktree("agent", &linked, None).unwrap();
    let clone = linked.join("runs/abc/nested");
    let nested = repo(&clone);
    let spill = p.join("neighbor");
    nested.worktree("spill", &spill, None).unwrap();
    fs::write(clone.join("go.mod"), "module example").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&spill, linked.join("shortcut")).unwrap();
    let report = run(&s);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(report.trees.len(), 3);
    let t = report.trees.iter().find(|t| t.path == clone).unwrap();
    assert_eq!(t.container.as_ref(), Some(&linked));
    assert_eq!(t.task, "abc");
    assert_eq!(t.detected, "Go");
    assert_eq!(validate(t, &s).unwrap(), clone);
    assert_eq!(s.nested_depth, 4);
    s.nested_depth = 2;
    assert_eq!(narrowed_inventory(&s, report.trees.clone()).trees.len(), 2);
    assert_eq!(run(&s).trees.len(), 2);
    assert!(validate(t, &s).is_err());
    s.nested_depth = usize::MAX;
    s.normalize();
    assert_eq!(s.nested_depth, 4);
    s.nested = false;
    assert!(validate(t, &s).is_err());
    assert_eq!(run(&s).trees.len(), 2);
    s.linked = false;
    assert_eq!(run(&s).trees.len(), 1);
    s.linked = true;
    s.nested = true;
    s.exclude(&clone).unwrap();
    assert!(validate(t, &s).is_err());
    assert_eq!(run(&s).trees.len(), 2);
    s.exclusions.clear();
    // The nested clone still exists after its containing Git registration breaks.
    fs::write(inspect(&linked).unwrap().git.join("gitdir"), "missing/.git").unwrap();
    assert!(validate(t, &s).is_err());
}

#[test]
fn independent_tools_share_only_the_selected_workspace_and_task_id() {
    let (_d, mut s, p) = setup();
    let primary = p.join("space");
    let extra = p.join("Other tool");
    let another = p.join("unrelated");
    repo(&primary);
    repo(&another);
    for root in [&primary, &extra, &another] {
        let path = root.join("source");
        let r = repo(&path);
        let mut value = tag();
        value["taskId"] = json!("ABC-78");
        value["taskName"] = json!("跨工具任务");
        fs::write(r.path().join("worktree-label.json"), value.to_string()).unwrap();
    }
    s.roots = vec![Root::new(&primary), Root::new(&another)];
    s.add_extra(&extra).unwrap();
    let task_count = |s: &Settings| {
        Filter {
            scope: TASKS,
            ..Default::default()
        }
        .run(&run(s).trees, s, Local::now())
        .task_count
    };
    assert_eq!(task_count(&s), 3);
    s.roots[2].owner = Some(primary.clone());
    assert_eq!(task_count(&s), 2);
    let saved = Store::open(&p.join("config")).unwrap();
    saved.save(&s).unwrap();
    assert_eq!(saved.read().unwrap().roots, s.roots);
    s.roots[2].paused = true;
    assert_eq!(run(&s).trees.len(), 4);
    s.roots[2].paused = false;
    assert_eq!(run(&s).trees.len(), 5);
}

#[test]
fn refresh_discovers_link_clone_tag_and_removal_without_rewalking_siblings() {
    let (_d, mut s, p) = setup();
    let primary = p.join("source");
    let r = repo(&primary);
    s.roots = vec![Root::new(&primary)];
    let initial = run(&s);
    let step = |rows: Vec<Tree>, path: PathBuf| {
        let result = refresh(&s, &AtomicBool::new(false), rows, [path].into());
        assert!(result.errors.is_empty(), "{:?}", result.errors);
        result
    };
    let manifest = primary.join("go.mod");
    fs::write(&manifest, "module example").unwrap();
    let initial = step(initial.trees, manifest.clone());
    assert_eq!(initial.trees[0].detected, "Go");
    fs::remove_file(&manifest).unwrap();
    let initial = step(initial.trees, manifest);
    assert_ne!(initial.trees[0].detected, "Go");
    let external = p.join("assistant-one");
    r.worktree("agent", &external, None).unwrap();
    let next = step(initial.trees, r.path().join("worktrees/agent/gitdir"));
    assert_eq!(next.trees.len(), 2);
    let project = external.join("runs/issue/app");
    let git = repo(&project);
    let next = step(next.trees, project.join(".git/HEAD"));
    assert_eq!(next.trees.len(), 3);
    let file = git.path().join("worktree-label.json");
    let mut v = tag();
    v["taskId"] = json!("new-id");
    fs::write(&file, v.to_string()).unwrap();
    let next = step(next.trees, file);
    assert_eq!(next.visited, 0);
    assert_eq!(
        next.trees.iter().find(|t| t.path == project).unwrap().task,
        "new-id"
    );
    drop(git);
    fs::remove_dir_all(&project).unwrap();
    let next = step(next.trees, project);
    assert_eq!(next.trees.len(), 2);
    fs::remove_dir_all(&external).unwrap();
    fs::remove_dir_all(r.path().join("worktrees/agent")).unwrap();
    assert_eq!(step(next.trees, r.path().join("worktrees")).trees.len(), 1);
}

#[test]
fn exclusions_and_pause_cannot_be_bypassed_by_registered_or_overlapping_paths() {
    let (_d, mut s, p) = setup();
    let r = repo(&p.join("primary"));
    let linked = p.join("worktree");
    r.worktree("agent", &linked, None).unwrap();
    s.add_root(&linked).unwrap();
    assert_eq!(run(&s).trees.len(), 2);
    assert!(s.exclude(&p).is_err());
    s.roots[1].paused = true;
    assert_eq!(run(&s).trees.len(), 1);
    s.roots.pop();
    s.exclude(&linked).unwrap();
    assert_eq!(run(&s).trees.len(), 1);
    assert!(s.add_extra(&linked).is_err());
    s.exclusions.clear();
    assert_eq!(run(&s).trees.len(), 2);
}

#[test]
fn only_registered_external_roots_can_open() {
    let (_d, mut s, p) = setup();
    let main = p.join("src/api");
    let root = repo(&main);
    let outside = p.join("outside");
    fs::create_dir_all(&outside).unwrap();
    let other = outside.join("feature");
    root.worktree("feature", &other, None).unwrap();
    repo(&outside.join("unrelated"));
    s.roots = vec![Root::new(&main)];
    assert!(s.linked);
    s.linked = false;
    assert_eq!(run(&s).trees.len(), 1);
    s.linked = true;
    let a = run(&s).trees;
    assert_eq!(a.len(), 2);
    let link = a.iter().find(|t| !t.main).unwrap();
    assert_eq!(validate(link, &s).unwrap(), other);
    assert_eq!(link.via.as_ref(), Some(&main));
    fs::write(
        link.git.join("gitdir"),
        "../../../../../outside/feature/.git\n",
    )
    .unwrap();
    let relative = run(&s);
    assert!(relative.errors.is_empty(), "{:?}", relative.errors);
    assert_eq!(relative.trees.len(), 2);
    assert_eq!(validate(link, &s).unwrap(), other);
    assert_eq!(Filter::default().run(&a, &s, Local::now()).count, 2);
    s.linked = false;
    assert!(validate(link, &s).is_err());
    s.linked = true;
    s.add_root(&other).unwrap();
    let b = run(&s);
    assert_eq!(b.trees.len(), 2);
    assert!(b.trees.iter().all(|t| t.via.is_none()));
    s.roots = vec![Root::new(&other)];
    let b = run(&s);
    assert_eq!(b.trees.len(), 2);
    assert!(validate(b.trees.iter().find(|t| t.main).unwrap(), &s).is_ok());
    s.roots = vec![Root::new(&main)];
    fs::write(
        link.git.join("gitdir"),
        outside.join("unrelated/.git").to_str().unwrap(),
    )
    .unwrap();
    assert!(validate(link, &s).is_err());
    let c = run(&s);
    assert_eq!(c.trees.len(), 1);
    assert!(!c.errors.is_empty());
}

#[test]
fn task_priority_and_safe_custom_patterns() {
    use grove::discovery::{TaskRule, assign_task};
    let mut t = sample();
    let mut s = Settings::default();
    t.path = PathBuf::from("/workspace/runs/directory/nested/api");
    t.branch = "task/explicit".into();
    assign_task(&mut t, &s);
    assert_eq!(t.task, "D1");
    t.tag = Tag::Missing;
    assign_task(&mut t, &s);
    assert_eq!(t.task, "explicit");
    assert!(t.task_hint.contains("directory"));
    t.branch.clear();
    assign_task(&mut t, &s);
    assert_eq!(t.task, "directory");
    s.task_rules[0].enabled = false;
    assign_task(&mut t, &s);
    assert!(t.task.is_empty());
    s.task_rules.push(TaskRule {
        enabled: true,
        pattern: "**/directory/{task}/**".into(),
    });
    assign_task(&mut t, &s);
    assert_eq!(t.task, "nested");
    for invalid in ["**/../{task}", "**/abc", "**/{task}/{task}", "**//{task}"] {
        assert!(!TaskRule::valid(invalid))
    }
}

#[test]
fn bulk_members_use_the_task_inside_the_selected_workspace() {
    let (_d, mut s, p) = setup();
    let root = p.join("runs/outer/workspace");
    let child = root.join("runs/inner/api");
    repo(&child);
    s.roots = vec![Root::new(&root)];
    let rows = run(&s).trees;
    assert_eq!(rows[0].task, "inner");
    assert_eq!(
        s.task_rules[0].capture_in(&rows[0], &s).as_deref(),
        Some("inner")
    );
}
#[test]
fn favorite_follows_task_across_rename_new_members_and_duplicate_ids() {
    let (_d, mut s, p) = setup();
    let first = p.join("first");
    repo(&first);
    repo(&first.join("runs/issue/api"));
    let initial = run(&s).trees;
    let api = initial.iter().find(|t| t.task == "issue").unwrap();
    assert_eq!(api.task_key(), "issue");
    s.task_stars.insert(api.task_identity.clone());
    let store = Store::open(&p.join("store")).unwrap();
    store.save(&s).unwrap();
    let mut s = store.read().unwrap();
    assert!(s.task_stars.contains(&api.task_identity));
    s.tasks.insert("issue".into(), "新标题".into());
    repo(&first.join("runs/issue/web"));
    let second = p.join("second");
    repo(&second);
    repo(&second.join("runs/issue/api"));
    let trees = run(&s).trees;
    let filter = Filter {
        scope: FAVORITE_TASKS,
        ..Default::default()
    };
    let r = filter.run(&trees, &s, Local::now());
    assert_eq!((r.task_count, r.count), (1, 2));
    assert!(r.visible.iter().all(|&i| trees[i].path.starts_with(&first)));
    assert!(matches!(&r.rows[0],Row::Task(row) if row.title.starts_with("新标题")));
    s.task_stars.clear();
    assert_eq!(filter.run(&trees, &s, Local::now()).count, 0);
    assert_eq!(
        Filter::default().run(&trees, &s, Local::now()).count,
        trees.len()
    );
}

#[test]
fn same_task_across_different_workspaces_stays_separate() {
    let (_d, s, p) = setup();
    for project in ["one", "two"] {
        let w = p.join(project);
        repo(&w);
        fs::create_dir_all(w.join("tasks/issue")).unwrap();
        fs::write(w.join("tasks/issue/task.md"), "# Same title").unwrap();
        repo(&w.join("runs/issue/api"));
        repo(&w.join("runs/issue/ui"));
        fs::create_dir_all(w.join("example/src")).unwrap();
        fs::write(w.join("example/src/foo.c"), "").unwrap();
    }
    let trees = run(&s).trees;
    assert!(trees.iter().all(|t| t.detected != "C"));
    let groups: std::collections::BTreeSet<_> = trees
        .iter()
        .filter(|t| t.task == "issue")
        .map(Tree::task_key)
        .collect();
    assert_eq!(groups.len(), 2);
    for task in groups {
        let f = Filter {
            task: task.to_owned(),
            ..Default::default()
        };
        assert_eq!(f.run(&trees, &s, Local::now()).count, 2);
    }
}
fn tag() -> serde_json::Value {
    json!({"version":1,"name":"统计汇总","ref":"refs/heads/2028.0.1.1/feat/test","purpose":"汇总分钟统计","features":["报表","图表"],"taskId":"D1","iteration":"Sprint 12"})
}
fn parse(v: serde_json::Value) -> Tag {
    Tag::parse(v.to_string().as_bytes(), "refs/heads/2028.0.1.1/feat/test")
}
fn sample() -> Tree {
    Tree {
        repo: "api".into(),
        path: "/test/api".into(),
        branch: "2028.0.1.1/feat/test".into(),
        task: "D1".into(),
        task_title: "平台联调".into(),
        tag: parse(tag()),
        common: "/test/api/.git".into(),
        detected: "Go".into(),
        modules: vec!["front".into()],
        ..Default::default()
    }
}
fn setup() -> (TempDir, Settings, PathBuf) {
    let d = tempdir().unwrap();
    let root = dunce::canonicalize(d.path()).unwrap();
    let mut s = Settings::default();
    s.add_root(&root).unwrap();
    (d, s, root)
}
fn run(s: &Settings) -> Report {
    scan(s, &AtomicBool::new(false), |_| {})
}
#[test]
fn windows_utf8_label_is_read_without_rewriting_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("worktree-label.json");
    let mut label = tag();
    label["taskName"] = json!("查询统计");
    let content = format!("\u{feff}{label}\r\n");
    fs::write(&path, &content).unwrap();
    let result = Tag::load(dir.path(), label["ref"].as_str().unwrap());
    assert_eq!(result.valid().unwrap().task_name, "查询统计");
    assert_eq!(fs::read_to_string(path).unwrap(), content);
    assert!(matches!(Tag::load(dir.path(), "other"), Tag::Stale(_)));
}

#[test]
fn task_name_is_optional_and_malformed_names_do_not_drop_the_label() {
    for bad in [
        json!(true),
        json!(null),
        json!("  "),
        json!("a\nb"),
        json!(42),
    ] {
        let mut v = tag();
        v["taskName"] = bad;
        let t = parse(v);
        let l = t.valid().unwrap();
        assert!(l.task_name.is_empty());
        assert_eq!(l.task_id, "D1");
    }
    assert!(AI_RULE.contains("taskName"));
    let old: Settings = serde_json::from_str(r#"{"group":1}"#).unwrap();
    assert!(old.task_view);
    assert_eq!(old.group, 1);
}
#[test]
fn task_name_inherits_and_conflicts_fall_back_to_the_record() {
    let (_d, s, p) = setup();
    fs::create_dir_all(p.join("tasks/D1")).unwrap();
    fs::write(p.join("tasks/D1/task.md"), "# 旧标题\n").unwrap();
    let mut v = tag();
    for n in ["backend", "console"] {
        let r = repo(&p.join(n));
        if n == "console" {
            v["taskName"] = json!(" 实现数据同步 ");
        }
        fs::write(r.path().join("worktree-label.json"), v.to_string()).unwrap();
    }
    let trees = run(&s).trees;
    assert_eq!(trees.len(), 2);
    assert!(
        trees
            .iter()
            .all(|t| t.task_title == "实现数据同步" && !t.task_conflict)
    );
    for key in ["旧标题", "D1", "实现数据同步"] {
        assert_eq!(
            Filter::default()
                .quick_trees(key, &trees, &s, Local::now())
                .len(),
            2
        );
    }
    v["taskName"] = json!("另外的任务");
    fs::write(p.join("backend/.git/worktree-label.json"), v.to_string()).unwrap();
    assert!(
        run(&s)
            .trees
            .iter()
            .all(|t| t.task_title == "旧标题" && t.task_conflict)
    );
}
#[test]
fn name_only_tasks_never_merge_or_claim_an_unrelated_clone() {
    let (_d, s, p) = setup();
    let mut v = tag();
    v.as_object_mut().unwrap().remove("taskId");
    v["taskName"] = json!("独立检查");
    for n in ["one", "two"] {
        let r = repo(&p.join(n));
        fs::write(r.path().join("worktree-label.json"), v.to_string()).unwrap();
    }
    repo(&p.join("other"));
    let trees = run(&s).trees;
    let now = Local::now();
    let res = Filter {
        scope: TASKS,
        ..Default::default()
    }
    .run(&trees, &s, now);
    assert_eq!((res.task_count, res.count, res.visible.len()), (2, 2, 1));
    let solo: Vec<_> = trees.iter().filter(|x| !x.task_key().is_empty()).collect();
    assert_ne!(solo[0].task_key(), solo[1].task_key());
    assert!(solo.iter().all(|t| t.task.is_empty()));
    let rest = Filter {
        scope: UNASSIGNED,
        ..Default::default()
    }
    .run(&trees, &s, now);
    assert_eq!(rest.count, 1);
    assert_eq!(trees[rest.first.unwrap()].repo, "other");
}
#[test]
fn linked_document_fallback_and_partial_cleanup_history() {
    use grove::{hub::documents, maintenance::remember};
    let (dir, mut s, root) = setup();
    let record = root.join("tasks/D1/task.md");
    fs::create_dir_all(record.parent().unwrap()).unwrap();
    fs::write(&record, "# 任务说明").unwrap();
    let mut a = sample();
    a.task_identity = "scoped D1".into();
    a.via = Some(root.join("repo"));
    assert_eq!(documents(&[&a], &s), vec![record]);
    let mut b = a.clone();
    b.path = "/other".into();
    remember(&mut s, &[a.clone(), b]);
    s.history
        .get_mut(&a.task_identity)
        .unwrap()
        .removed
        .insert("/other".into());
    remember(&mut s, std::slice::from_ref(&a));
    assert_eq!(s.history[&a.task_identity].members.len(), 2);
    s.roots.clear();
    assert!(documents(&[&a], &s).is_empty());
    drop(dir);
}
#[test]
fn task_resume_deduplicates_projects_and_restricts_links() {
    use grove::resume::*;
    let mut a = sample();
    a.task_identity = "workspace/D1".into();
    let mut b = a.clone();
    b.path = "/test/other".into();
    b.changes.pending = Some(1);
    let mut s = Settings::default();
    s.opened(&a, 200);
    let rows = [&a, &b];
    assert_eq!(targets(&rows, &s, false)[0].path, a.path);
    s.resume.changed = true;
    assert_eq!(targets(&rows, &s, false).len(), 2);
    s.opened(&b, 300);
    assert_eq!(targets(&rows, &s, false).len(), 1);
    assert_eq!(s.task_info[&a.task_identity].last_project, b.id());
    let dir = tempdir().unwrap();
    let p = dunce::canonicalize(dir.path()).unwrap().join("task.md");
    fs::write(&p,"[需求](https://example.org/story) [拒绝](file:///tmp/a) [凭据](https://reader@example.org)").unwrap();
    assert_eq!(links(&p), vec!["https://example.org/story"]);
    let prompt = context(&rows, &s, &[p]);
    assert!(
        prompt.contains("task.md") && prompt.contains("未提交") && prompt.contains("/test/other")
    );
}
#[test]
fn task_phase_upgrade_preserves_finished_tasks_and_pending_acceptance() {
    let dir = tempdir().unwrap();
    let db = Store::open(dir.path()).unwrap();
    let old = json!({"task_info": {
        "review": {"phase": 3, "note": "保留备注", "waiting": "测试环境", "edited": 42},
        "done": {"phase": 4},
        "waiting": {"phase": 2},
        "unknown": {"phase": 99}
    }});
    rusqlite::Connection::open(dir.path().join("Grove.sqlite3"))
        .unwrap()
        .execute("INSERT INTO config VALUES(1,?)", [old.to_string()])
        .unwrap();
    let s = db.read().unwrap();
    let review = &s.task_info["review"];
    assert_eq!(review.status(), "等待中");
    assert!(review.pending_acceptance);
    assert_eq!(review.note, "保留备注");
    assert_eq!(review.waiting, "测试环境");
    assert_eq!(review.edited, 42);
    assert_eq!(s.task_info["done"].status(), "已完成");
    assert_eq!(s.task_info["unknown"].status(), "待开始");
    assert!(!s.task_info["waiting"].pending_acceptance);
    db.save(&s).unwrap();
    let mut restored = db.read().unwrap();
    assert_eq!(restored.task_info, s.task_info);
    restored
        .task_info
        .get_mut("review")
        .unwrap()
        .pending_acceptance = false;
    db.save(&restored).unwrap();
    assert_eq!(db.read().unwrap().task_info, restored.task_info);
}

#[test]
fn four_task_phases_and_delivery_flag_filter_current_and_historical_tasks() {
    assert_eq!(PHASES, ["待开始", "进行中", "等待中", "已完成"]);
    let mut tree = sample();
    tree.task_identity = "workspace/D1".into();
    tree.branch = "task/temporary".into();
    tree.tag = Tag::Missing;
    let rows = [tree];
    let mut s = Settings::default();
    grove::maintenance::remember(&mut s, &rows);
    let mut filter = Filter {
        scope: TASKS,
        query: "待开始".into(),
        ..Default::default()
    };
    assert_eq!(filter.run(&rows, &s, Local::now()).task_count, 1);
    let mut info = TaskInfo::default();
    for i in [3, 1, 2, 0] {
        info.select_phase(i);
        assert_eq!(info.status(), PHASES[i]);
        assert_eq!(info.is_waiting(), i == 2);
        for pending in [false, true] {
            info.pending_acceptance = pending;
            s.task_info.insert("workspace/D1".into(), info.clone());
            let context = grove::resume::context(&[&rows[0]], &s, &[]);
            assert!(context.contains(PHASES[i]));
            assert_eq!(context.contains("待验收"), pending);
            for (scope, trees) in [(TASKS, rows.as_slice()), (HISTORY, &[][..])] {
                filter.scope = scope;
                filter.phase = Some(i);
                filter.query = PHASES[i].into();
                assert_eq!(filter.run(trees, &s, Local::now()).task_count, 1);
                filter.query = "待验收".into();
                assert_eq!(
                    filter.run(trees, &s, Local::now()).task_count,
                    usize::from(pending)
                );
                filter.query.clear();
                filter.phase = Some((i + 1) % PHASES.len());
                assert_eq!(filter.run(trees, &s, Local::now()).task_count, 0);
            }
        }
    }
}

#[test]
fn task_board_scopes_persist_notes_and_show_all_tasks() {
    let mut tree = sample();
    tree.task_identity = "workspace/D1".into();
    let rows = [tree];
    let mut s = Settings {
        by_iteration: true,
        ..Default::default()
    };
    s.task_info.insert(
        "workspace/D1".into(),
        TaskInfo {
            phase: 2,
            next: "恢复验证".into(),
            ..Default::default()
        },
    );
    let dir = tempdir().unwrap();
    let db = Store::open(dir.path()).unwrap();
    db.save(&s).unwrap();
    let mut s = db.read().unwrap();
    let mut f = Filter {
        scope: TASKS,
        phase: Some(2),
        query: "恢复验证".into(),
        ..Default::default()
    };
    assert!(matches!(
        f.run(&rows, &s, Local::now()).rows[0],
        Row::Group(_, 1)
    ));
    assert_eq!(Filter::default().run(&rows, &s, Local::now()).count, 1);
    s.opened(&rows[0], 42);
    f.scope = RECENT_TASKS;
    assert_eq!(f.run(&rows, &s, Local::now()).count, 1);
    f.phase = Some(1);
    assert_eq!(f.run(&rows, &s, Local::now()).count, 0);
}
#[test]
fn task_rows_keep_stable_targets_and_use_latest_matching_time() {
    let mut a = sample();
    a.path = "/test/platform".into();
    a.branch = "task/有改动".into();
    a.changed = Some(10);
    let mut b = a.clone();
    b.path = "/test/platform-stats".into();
    b.changes.committed = Some(true);
    b.changes.pending = Some(1);
    b.changed = Some(30);
    let mut c = a.clone();
    c.task = "D2".into();
    c.task_title = "独立".into();
    c.changed = Some(20);
    let trees = [b, c, a];
    let mut s = Settings::default();
    let now = Local::now();
    let mut f = Filter {
        scope: TASKS,
        ..Default::default()
    };
    let r = f.run(&trees, &s, now);
    assert_eq!(r.visible, vec![2, 0]);
    assert_eq!(r.member_names[&0], "platform-stats");
    assert_eq!(r.member_names[&2], "platform");
    assert!(matches!(&r.rows[0], Row::Task(t) if t.modified == 1));
    for term in ["有改动", "未提交", "已提交"] {
        f.query = format!("平台联调 {term}");
        assert_eq!(f.run(&trees, &s, now).visible, vec![0]);
    }
    f.query.clear();
    s.desc = false;
    assert_eq!(f.run(&trees, &s, now).visible, vec![1]);
    f.query = "平台联调 platform-stats".into();
    let filtered = f.run(&trees, &s, now);
    assert_eq!(filtered.visible, vec![0]);
    assert!(
        matches!(&filtered.rows[0],Row::Task(t) if (t.total,t.matched,t.stamp)==(2,1,Some(30)))
    );
    f.expanded = Some(Default::default());
    assert!(f.run(&trees, &s, now).first.is_none());
}
#[cfg(windows)]
#[test]
fn iteration_lock_rejects_a_second_writer_and_releases_after_save() {
    let (_d, s, p) = setup();
    let r = repo(&p.join("临时锁"));
    let tree = inspect(&dunce::canonicalize(r.workdir().unwrap()).unwrap()).unwrap();
    let snapshot = grove::iteration::Snapshot::prepare(&tree, &s).unwrap();
    let lock = tree.git.join("grove-iteration.lock");
    fs::write(&lock, "busy").unwrap();
    assert!(snapshot.save(&s, Some("冲突")).is_err());
    assert_eq!(fs::read_to_string(&lock).unwrap(), "busy");
    assert!(!tree.git.join("worktree-label.json").exists());
    fs::remove_file(&lock).unwrap();
    snapshot.save(&s, Some("正常写入")).unwrap();
    assert!(!lock.exists());
}
#[test]
fn iteration_patch_preserves_extensions_bom_refs_and_project_files() {
    use grove::iteration::{Snapshot, input};
    let (_d, s, p) = setup();
    let r = repo(&p.join("中文 Git 空格"));
    let file = r.path().join("worktree-label.json");
    let mut v = tag();
    v["extra"] = json!({"opaque":"verified"});
    let src = format!(
        "\u{feff}{}",
        v.to_string()
            .replace("\"verified\"", "123456789012345678901234567890")
    );
    fs::write(&file, &src).unwrap();
    let before = inspect(&dunce::canonicalize(r.workdir().unwrap()).unwrap()).unwrap();
    let snap = Snapshot::prepare(&before, &s).unwrap();
    assert!(!snap.changes(Some("Sprint 12")));
    snap.save(&s, Some("Sprint 12")).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), src);
    let edited = snap.save(&s, Some("  新迭代  ")).unwrap();
    assert_eq!(edited.explicit_iteration(), "新迭代");
    let contents = fs::read_to_string(&file).unwrap();
    assert!(
        contents.starts_with('\u{feff}') && contents.contains("123456789012345678901234567890")
    );
    assert!(snap.save(&s, Some("overwritten")).is_err());
    let now = inspect(&before.path).unwrap();
    assert_eq!(now.reference(), before.reference());
    assert_eq!(now.sha, before.sha);
    assert_eq!(now.tag.valid().unwrap().task_id, "D1");
    assert_eq!(now.iteration(true).0, "新迭代");
    assert_eq!(
        grove::delivery::target(&now, &s, "manual/dev"),
        "manual/dev"
    );
    Snapshot::prepare(&now, &s).unwrap().save(&s, None).unwrap();
    let cleared = inspect(&before.path).unwrap();
    assert_eq!(cleared.iteration(true), ("2028.0.1.1", "分支前缀"));
    assert_eq!(cleared.iteration(false).0, "");
    assert!(
        serde_json::from_slice::<serde_json::Value>(&Tag::read_file(&before.git).unwrap())
            .unwrap()
            .get("iteration")
            .is_none()
    );
    assert!(r.statuses(None).unwrap().is_empty());
    for bad in ["  ", "A\nB", "x\u{0000}y", &"x".repeat(129)] {
        assert!(input(bad).is_err());
    }
}
#[test]
fn new_iteration_label_uses_only_private_git_dir_and_remains_incomplete() {
    use grove::iteration::Snapshot;
    let (_d, s, p) = setup();
    let main = p.join("workspace");
    let r = repo(&main);
    let branch = p.join("second");
    r.worktree("second", &branch, None).unwrap();
    let child = inspect(&branch).unwrap();
    let missing = Snapshot::prepare(&child, &s).unwrap();
    missing.save(&s, None).unwrap();
    assert!(!child.git.join("worktree-label.json").exists());
    missing.save(&s, Some("2033.2.1.0")).unwrap();
    assert!(!child.common.join("worktree-label.json").exists());
    assert!(!branch.join("worktree-label.json").exists());
    let t = inspect(&branch).unwrap();
    assert!(t.tag.valid().is_none());
    assert_eq!(t.iteration(false).0, "2033.2.1.0");
    let v: serde_json::Value =
        serde_json::from_slice(&Tag::read_file(&child.git).unwrap()).unwrap();
    assert_eq!(
        v,
        json!({"version":1,"ref":child.reference(),"iteration":"2033.2.1.0"})
    );
    assert_eq!(grove::delivery::target(&t, &s, ""), "2033.2.1.0/dev");
    let active = Snapshot::prepare(&t, &s).unwrap();
    let linked = Repository::open(&branch).unwrap();
    linked
        .set_head_detached(linked.head().unwrap().target().unwrap())
        .unwrap();
    assert!(active.save(&s, Some("unsafe")).is_err());
    let stale = inspect(&branch).unwrap();
    assert!(matches!(stale.tag, Tag::Stale(_)));
    assert!(Snapshot::prepare(&stale, &s).is_err());
    fs::remove_file(child.git.join("worktree-label.json")).unwrap();
    let detached = inspect(&branch).unwrap();
    assert_eq!(detached.reference(), detached.sha);
    Snapshot::prepare(&detached, &s)
        .unwrap()
        .save(&s, Some("alpha"))
        .unwrap();
    assert_eq!(inspect(&branch).unwrap().iteration(false).0, "alpha");
    let raw: serde_json::Value =
        serde_json::from_slice(&Tag::read_file(&child.git).unwrap()).unwrap();
    assert_eq!(raw["ref"], detached.sha);
}
#[test]
fn iteration_write_rejects_unverified_malformed_replaced_and_changed_files() {
    use grove::iteration::Snapshot;
    let (_d, mut s, p) = setup();
    let path = p.join("repo");
    let r = repo(&path);
    let file = r.path().join("worktree-label.json");
    let mut tree = inspect(&path).unwrap();
    let missing = Snapshot::prepare(&tree, &s).unwrap();
    tree.unverified = true;
    assert!(Snapshot::prepare(&tree, &s).is_err());
    for bad in [
        "{",
        r#"{"version":5}"#,
        r#"{"version":1,"ref":"refs/heads/2028.0.1.1/feat/test","iteration":"a","iteration":"b"}"#,
    ] {
        fs::write(&file, bad).unwrap();
        assert!(Snapshot::prepare(&inspect(&path).unwrap(), &s).is_err());
        assert!(missing.save(&s, Some("replaced")).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), bad);
    }
    fs::write(&file, tag().to_string()).unwrap();
    let snap = Snapshot::prepare(&inspect(&path).unwrap(), &s).unwrap();
    let mut another = tag();
    another["extension"] = json!(100);
    fs::write(&file, another.to_string()).unwrap();
    assert!(snap.save(&s, Some("conflict")).is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), another.to_string());
    let active = Snapshot::prepare(&inspect(&path).unwrap(), &s).unwrap();
    s.roots.clear();
    assert!(active.save(&s, Some("removed")).is_err());
    s.add_root(&p).unwrap();
    #[cfg(unix)]
    {
        let other = p.join("other");
        fs::rename(&file, &other).unwrap();
        std::os::unix::fs::symlink(&other, &file).unwrap();
        assert!(active.save(&s, Some("unsafe")).is_err());
        assert!(Snapshot::prepare(&inspect(&path).unwrap(), &s).is_err());
        assert_eq!(fs::read_to_string(other).unwrap(), another.to_string());
    }
}
#[test]
fn valid_tag_overrides_branch() {
    let t = sample();
    for b in [true, false] {
        assert_eq!(t.iteration(b), ("Sprint 12", "标签 · iteration"));
    }
}
#[test]
fn invalid_iteration_does_not_discard_a_label() {
    for v in [
        json!(123),
        json!(""),
        json!("wrong\nformat"),
        json!(null),
        json!({}),
    ] {
        let mut l = tag();
        l["iteration"] = v;
        let mut t = sample();
        t.tag = parse(l);
        assert_eq!(t.title(), "统计汇总");
        assert_eq!(t.iteration(true).0, "2028.0.1.1");
        assert_eq!(t.iteration(false).0, "")
    }
}
#[test]
fn only_four_ascii_sections_then_slash() {
    for prefix in [
        "1.2.3",
        "1234",
        "v2031.2.3.4",
        "2031.1001.3.4.5",
        "2031.2.3.4",
        "a/2031.2.3.4/dev",
        "1..3.4/dev",
        "1.2.3.四/dev",
        "",
    ] {
        let t = Tree {
            branch: prefix.into(),
            ..Default::default()
        };
        assert_eq!(t.iteration(true).0, "")
    }
}
#[test]
fn required_label_fields_are_checked() {
    for k in ["name", "purpose", "ref", "version", "features"] {
        let mut v = tag();
        v.as_object_mut().unwrap().remove(k);
        assert_eq!(parse(v), Tag::Malformed)
    }
    for empty in [json!([]), json!([" "]), json!(["foo", 2])] {
        let mut v = tag();
        v["features"] = empty;
        assert_eq!(parse(v), Tag::Malformed)
    }
    let mut v = tag();
    v["version"] = json!(2);
    assert_eq!(parse(v), Tag::Unsupported);
    assert_eq!(Tag::parse(b"{", ""), Tag::Malformed);
}
#[test]
fn stale_labels_are_excluded() {
    let mut t = sample();
    t.tag = Tag::parse(tag().to_string().as_bytes(), "other");
    assert!(matches!(t.tag, Tag::Stale(_)));
    assert_eq!(t.title(), "api · 2028.0.1.1/feat/test");
    let f = Filter {
        query: "统计汇总".into(),
        ..Default::default()
    };
    assert!(!f.matches(&t, &Settings::default(), Local::now()))
}
#[test]
fn nested_overlaps_ignored_and_invalid_directories() {
    let (_d, mut s, p) = setup();
    repo(&p);
    let inner = p.join("runs/demo/nested");
    repo(&inner);
    fs::write(p.join(".gitignore"), "runs/\n").unwrap();
    fs::write(inner.join("go.mod"), "").unwrap();
    s.add_root(&inner).unwrap();
    s.add_root(&p).unwrap();
    let bad = p.join("fake");
    fs::create_dir(&bad).unwrap();
    fs::write(bad.join(".git"), "gitdir: /missing").unwrap();
    Repository::init_bare(p.join("bare")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&p, p.join("loop")).unwrap();
    let r = run(&s);
    assert_eq!(r.trees.len(), 2);
    assert_eq!(
        r.trees.iter().find(|t| t.path == p).unwrap().detected,
        "目录"
    );
    let nested = r.trees.iter().find(|t| t.path == inner).unwrap();
    assert_eq!(nested.task, "demo");
    assert_eq!(nested.task_source, "目录规则");
    assert_eq!(nested.detected, "Go");
}
#[test]
fn linked_git_dirs_are_private_and_scope_can_be_restricted() {
    let (_d, mut s, p) = setup();
    let r = repo(&p.join("primary"));
    let sub = p.join("work tree 中文");
    r.worktree("feature", &sub, None).unwrap();
    let a = inspect(&sub).unwrap();
    let b = inspect(&p.join("primary")).unwrap();
    assert_ne!(a.git, b.git);
    assert!(!a.main && b.main);
    let mut own = tag();
    own["ref"] = json!(a.reference());
    fs::write(a.git.join("worktree-label.json"), own.to_string()).unwrap();
    fs::write(b.git.join("worktree-label.json"), tag().to_string()).unwrap();
    assert!(inspect(&sub).unwrap().tag.valid().is_some());
    assert_eq!(r.statuses(None).unwrap().len(), 0);
    assert_eq!(
        Repository::open(&sub)
            .unwrap()
            .statuses(None)
            .unwrap()
            .len(),
        0
    );
    s.roots.clear();
    s.add_root(&sub).unwrap();
    assert_eq!(run(&s).trees.len(), 2);
    s.linked = false;
    assert_eq!(run(&s).trees.len(), 1);
}
#[test]
fn detached_and_ref_change_restore() {
    let (_d, _, p) = setup();
    let r = repo(&p);
    let t = inspect(&p).unwrap();
    let file = t.git.join("worktree-label.json");
    fs::write(&file, tag().to_string()).unwrap();
    r.set_head_detached(r.head().unwrap().target().unwrap())
        .unwrap();
    let detached = inspect(&p).unwrap();
    assert!(detached.branch.is_empty());
    assert_eq!(detached.tag.status(), "待复核");
    assert_eq!(detached.iteration(true).0, "");
    let mut v = tag();
    v["ref"] = json!(detached.sha);
    fs::write(&file, v.to_string()).unwrap();
    assert_eq!(inspect(&p).unwrap().tag.status(), "已标注");
    r.set_head(&t.reference()).unwrap();
    assert_eq!(inspect(&p).unwrap().tag.status(), "待复核");
}
#[test]
fn progressive_discovery_is_actionable_before_status_and_keeps_deep_roots() {
    use std::sync::Mutex;
    let (_d, mut s, p) = setup();
    let first = p.join("service");
    repo(&first).set_head("refs/heads/task/draft").unwrap();
    fs::write(first.join("go.mod"), "module example.test").unwrap();
    let deep = first.join("target/a/b/c/d/module");
    repo(&deep);
    let excluded = p.join("ignored");
    repo(&excluded);
    s.exclusions.insert(excluded.clone());
    let snapshots = Mutex::new(vec![]);
    let statuses = Mutex::new(vec![]);
    let report = progressive(
        &s,
        &AtomicBool::new(false),
        &[],
        &Priority::default(),
        |event| match event {
            Progress::Inventory(items) => {
                assert!(items.iter().all(|t| t.path != excluded));
                snapshots.lock().unwrap().push(items);
            }
            Progress::Status(path, _) => {
                assert!(!snapshots.lock().unwrap().is_empty());
                statuses.lock().unwrap().push(path);
            }
        },
    );
    let snapshots = snapshots.into_inner().unwrap();
    let preview = snapshots
        .first()
        .unwrap()
        .iter()
        .find(|t| t.path == first)
        .unwrap();
    assert!(preview.checking && !preview.unverified);
    assert!(!preview.task_identity.is_empty());
    assert_eq!(preview.detected, "Go");
    assert_eq!(validate(preview, &s).unwrap(), first);
    assert!(report.errors.is_empty() && !report.stopped);
    assert!(report.trees.iter().all(|t| !t.checking && !t.unverified));
    assert_eq!(report.trees, run(&s).trees);
    assert!(report.trees.iter().any(|t| t.path == deep));
    assert_eq!(statuses.into_inner().unwrap().len(), report.trees.len());
}

#[test]
fn canceled_preview_never_retires_known_paths_or_reuses_unchecked_status() {
    let (_d, s, p) = setup();
    repo(&p);
    repo(&p.join("child"));
    let known = run(&s).trees;
    let cancel = AtomicBool::new(false);
    let mut report = progressive(&s, &cancel, &known, &Priority::default(), |_| {
        cancel.store(true, Ordering::Relaxed)
    });
    assert!(report.stopped);
    report.reconcile(&known, &s);
    assert_eq!(report.trees.len(), known.len());
    assert!(report.trees.iter().all(|t| t.unverified));
}

#[test]
fn search_index_matches_live_filter_and_observes_status_without_reindexing() {
    let (_d, mut s, p) = setup();
    repo(&p).set_head("refs/heads/task/Feature").unwrap();
    let mut trees = run(&s).trees;
    let key = trees[0].task_identity.clone();
    s.task_info.entry(key).or_default().note = "接口联调".into();
    trees[0].modules.push("ExampleCore".into());
    let index = SearchIndex::build(&trees, &s);
    for pending in [Some(0), Some(3), None] {
        trees[0].changes.pending = pending;
        for query in [
            "",
            "feature 接口",
            "EXAMPLEcore",
            "接口 未提交",
            "有改动",
            "无匹配",
        ] {
            let f = Filter {
                scope: TASKS,
                query: query.into(),
                ..Default::default()
            };
            let now = Local::now();
            let indexed = f.run_indexed(&trees, &s, now, &index);
            assert_eq!(indexed.rows, f.run(&trees, &s, now).rows);
            assert_eq!(
                f.quick_indexed(query, &trees, &s, now, &index),
                f.quick_trees(query, &trees, &s, now)
            );
        }
    }
}

#[test]
fn incremental_cache_preserves_unchanged_and_removes_retired_paths() {
    let (d, s, p) = setup();
    repo(&p.join("one"));
    repo(&p.join("two"));
    repo(&p.join("three"));
    let mut db = Store::open(&d.path().join("db")).unwrap();
    let old = run(&s).trees;
    db.replace(&old).unwrap();
    let mut next = old[..2].to_vec();
    next[1].detected = "Other".into();
    db.replace_delta(&next, &old).unwrap();
    let restored = db.cached(&s).unwrap();
    assert_eq!(restored.len(), 2);
    for t in restored {
        assert!(t.checking && t.unverified);
        assert!(
            next.iter()
                .any(|n| n.path == t.path && n.detected == t.detected)
        );
    }
}

#[test]
fn cancellation_keeps_unverified_and_completed_scan_prunes() {
    let (_d, s, p) = setup();
    repo(&p.join("a"));
    repo(&p.join("b"));
    let old = run(&s).trees;
    let cancel = AtomicBool::new(false);
    let mut res = scan(&s, &cancel, |_| cancel.store(true, Ordering::Relaxed));
    assert!(res.stopped);
    res.reconcile(&old, &s);
    assert_eq!(res.trees.len(), 2);
    assert!(res.trees.iter().all(|t| t.unverified));
    fs::rename(p.join("b/.git"), p.join("b/admin")).unwrap();
    let mut new = run(&s);
    new.reconcile(&old, &s);
    assert_eq!(new.trees.len(), 1);
}
#[test]
fn missing_root_is_not_complete() {
    let (_d, s, p) = setup();
    repo(&p);
    let old = run(&s).trees;
    let mut bad = s.clone();
    bad.roots.push(Root::new(p.join("absent")));
    let mut res = run(&bad);
    assert!(!res.errors.is_empty());
    res.reconcile(&old, &bad);
    assert_eq!(res.trees.len(), 1);
}
#[test]
fn project_detection_skips_generated_projects_not_nested_worktrees() {
    let (_d, mut s, p) = setup();
    repo(&p);
    fs::write(p.join("go.mod"), "").unwrap();
    fs::write(p.join("package.json"), "{}").unwrap();
    for dir in [
        "node_modules/test",
        "target/ignored",
        "dist/x",
        "web",
        "app",
    ] {
        fs::create_dir_all(p.join(dir)).unwrap()
    }
    fs::write(
        p.join("web/package.json"),
        r#"{"dependencies":{"react":"*"}}"#,
    )
    .unwrap();
    fs::write(p.join("target/ignored/pom.xml"), "").unwrap();
    fs::write(p.join("dist/x/go.mod"), "").unwrap();
    repo(&p.join("node_modules/test"));
    fs::write(p.join("app/main.py"), "").unwrap();
    s.rules.insert(".py".into(), "Python".into());
    let r = run(&s);
    assert_eq!(r.trees.len(), 2);
    let t = r.trees.iter().find(|t| t.path == p).unwrap();
    assert_eq!(t.detected, "Go");
    assert_eq!(s.app(t), "GoLand");
    assert!(t.modules.is_empty());
}
#[test]
fn maven_only_searches_declared_identifiers() {
    let (_d, s, p) = setup();
    repo(&p);
    fs::write(
        p.join("pom.xml"),
        "<project><modules><module>private-path</module></modules></project>",
    )
    .unwrap();
    let child = p.join("internal-only");
    fs::create_dir(&child).unwrap();
    fs::write(child.join("pom.xml"),"<project><parent><artifactId>parent-only</artifactId></parent><artifactId>Tax-API</artifactId><dependencies><dependency><artifactId>dependency-only</artifactId></dependency></dependencies></project>").unwrap();
    fs::write(child.join("unrelated-file.zz"), "").unwrap();
    let a = run(&s).trees;
    assert_eq!(a[0].modules, ["Tax-API"]);
    for (q, n) in [
        ("tax-api Java", 1),
        ("tax-api TAX", 1),
        ("internal-only", 0),
        ("private-path", 0),
        ("parent-only", 0),
        ("dependency-only", 0),
        ("unrelated-file.zz", 0),
        ("web/", 0),
    ] {
        let f = Filter {
            query: q.into(),
            ..Default::default()
        };
        assert_eq!(f.run(&a, &s, Local::now()).count, n, "{q}");
        assert_eq!(f.quick_trees(q, &a, &s, Local::now()).len(), n, "{q}");
    }
    assert_eq!(validate(&a[0], &s).unwrap(), p);
}
#[test]
fn repository_rules_are_shared_across_branches_but_not_clones() {
    let (_d, mut s, p) = setup();
    let main = p.join("first/api");
    let other = p.join("second/api");
    let r = repo(&main);
    repo(&other);
    for folder in [&main, &other] {
        fs::write(folder.join("pom.xml"), "<project/>").unwrap();
    }
    let key = inspect(&main).unwrap().repository().to_owned();
    s.repo_apps.insert(key.clone(), "Cursor".into());
    s.mappings.insert("Java".into(), "IDEA".into());
    r.worktree("feature", &p.join("linked"), None).unwrap();
    let a = run(&s).trees;
    assert_eq!(a.len(), 3);
    assert_eq!(a.iter().filter(|t| s.app(t) == "Cursor").count(), 2);
    assert!(a.iter().all(|t| t.language(&s) == "Java"));
    s.repo_types.insert(key.clone(), "Web".into());
    s.repo_apps.remove(&key);
    assert_eq!(a.iter().filter(|t| s.app(t) == "WebStorm").count(), 2);
    assert_eq!(s.app(a.iter().find(|t| t.path == other).unwrap()), "IDEA");
}
#[test]
fn legacy_overrides_are_preserved_but_inactive() {
    let old = json!({"preferred":{"a":"old"},"extras":{"a":[{"relative":"child","lang":"Go"}]},"per_project":{"/test/api/.git":"Cursor"}});
    let s: Settings = serde_json::from_value(old.clone()).unwrap();
    assert_eq!(s.app(&sample()), "GoLand");
    let saved = serde_json::to_value(s).unwrap();
    for k in ["preferred", "extras", "per_project"] {
        assert_eq!(old[k], saved[k]);
    }
}
#[test]
fn natural_numbers_and_missing_last() {
    assert!(natural("Sprint 2", "Sprint 12").is_lt());
    assert!(natural("2031.9.0.1", "2031.10.0.1").is_lt());
    assert!(natural("x99999999999999999999999999999", "x10").is_gt());
    let mut a = sample();
    a.created = Some(5);
    let mut b = a.clone();
    b.tag = Tag::Missing;
    b.created = None;
    b.path = "/test/b".into();
    for desc in [true, false] {
        for sort in [0, 6, 2] {
            let s = Settings {
                prefix: false,
                sort,
                desc,
                ..Default::default()
            };
            assert_eq!(compare(&a, &b, &s), Cmp::Less)
        }
    }
}
#[test]
fn quick_open_keeps_only_time_iteration_and_language() {
    let now = Local::now();
    let mut a = sample();
    a.changed = Some(now.timestamp());
    let mut old = a.clone();
    old.changed = Some(1);
    let mut other = a.clone();
    other.tag = Tag::Missing;
    let trees = [a, old, other];
    let f = Filter {
        scope: UNLABELED,
        repo: "out-of-scope".into(),
        query: "old query".into(),
        lang: "Go".into(),
        iteration: "Sprint 12".into(),
        period: Period::Week,
        ..Default::default()
    };
    let s = Settings::default();
    assert_eq!(f.quick_trees("平台 FRONT", &trees, &s, now), [0]);
    assert!(f.quick_trees("Web", &trees, &s, now).is_empty());
    assert_eq!(f.quick_scope().run(&trees, &s, now).visible, [0]);
}
#[test]
fn quick_open_prioritizes_roots_and_current_time_basis() {
    let now = Local::now();
    let mut a = sample();
    a.changed = Some(10);
    a.created = Some(30);
    let mut b = a.clone();
    b.changed = None;
    b.created = Some(40);
    let f = Filter::default();
    let mut s = Settings::default();
    let trees = [a, b];
    assert_eq!(f.quick_trees("", &trees, &s, now), [0, 1]);
    s.created = true;
    assert_eq!(f.quick_trees("", &trees, &s, now), [1, 0]);
}
#[test]
fn month_end_epoch_and_missing_times() {
    let now = Local.with_ymd_and_hms(2024, 3, 31, 17, 0, 0).unwrap();
    let from = Local
        .with_ymd_and_hms(2024, 2, 29, 17, 0, 0)
        .unwrap()
        .timestamp();
    assert!(Period::Month.matches(Some(from), now));
    assert!(!Period::Month.matches(Some(from - 1), now));
    assert!(!Period::Week.matches(None, now));
    assert!(Period::Unknown.matches(None, now));
    assert!(!Period::Week.matches(Some(now.timestamp() + 1), now));
    assert!(Period::Week.matches(Some(now.timestamp() - 604800), now));
    assert!(Period::custom("2026-02-30", "2026-12-30").is_err());
    assert!(Period::custom("2026-12-31", "2026-12-30").is_err());
    let m = Period::custom("2024-03-31 17:00", "2024-03-31 17:00").unwrap();
    assert!(m.matches(Some(now.timestamp() + 59), now));
    assert!(!m.matches(Some(now.timestamp() + 60), now))
}
#[test]
fn validate_before_open_rejects_replaced_roots() {
    let (_d, s, p) = setup();
    let path = p.join("src");
    repo(&path);
    let t = inspect(&path).unwrap();
    assert!(validate(&t, &s).is_ok());
    fs::rename(&path, p.join("prior")).unwrap();
    assert!(validate(&t, &s).is_err());
    repo(&path);
    assert!(validate(&t, &s).is_err());
}
#[test]
fn scope_escape_and_cross_repo_are_blocked() {
    let (_d, s, p) = setup();
    let tree = p.join("src");
    repo(&tree);
    let t = inspect(&tree).unwrap();
    repo(&tree.join("child"));
    assert_eq!(validate(&t, &s).unwrap(), tree);
    let mut switched = t.clone();
    switched.path = tree.join("child");
    assert!(validate(&switched, &s).is_err());
    assert!(validate(&t, &Settings::default()).is_err())
}
#[cfg(unix)]
#[test]
fn separate_cli_arguments_and_exit_status() {
    let (_d, mut s, p) = setup();
    let root = p.join("中文 project; touch nope");
    repo(&root);
    let t = inspect(&root).unwrap();
    let out = p.join("received");
    let mut spec = CommandSpec {
        program: "/usr/bin/tee".into(),
        args: vec!["--project".into(), "{path}".into()],
    };
    assert_eq!(
        spec.expanded(&root).unwrap(),
        vec!["--project".to_string(), display(&root)]
    );
    spec.program = "/usr/bin/touch".into();
    spec.args = vec!["{path}/received".into()];
    s.commands.insert("probe".into(), spec.clone());
    launch(&t, &s, "probe").unwrap();
    assert!(root.join("received").exists());
    assert!(!out.exists());
    spec.program = "/usr/bin/false".into();
    s.commands.insert("error".into(), spec);
    assert!(launch(&t, &s, "error").is_err());
    assert!(s.task_info.is_empty());
}
#[test]
fn retired_worktree_settings_do_not_filter_or_record_new_activity() {
    let mut a = sample();
    a.task_identity = "workspace/D1".into();
    let mut b = a.clone();
    b.path = "/test/b".into();
    b.changes.pending = Some(1);
    let legacy = json!({"stars": [a.id()], "recent": {a.id(): {"at": 111}},
        "sort": 7, "created": true, "task_stars": [a.task_identity]});
    let mut s: Settings = serde_json::from_value(legacy.clone()).unwrap();
    s.normalize();
    assert_eq!(Filter::default().active_sort(&s), 6);
    let rows = [&a, &b];
    assert_eq!(grove::resume::targets(&rows, &s, false)[0].path, a.path);
    s.opened(&b, 222);
    assert_eq!(grove::resume::targets(&rows, &s, false)[0].path, b.path);
    assert!(s.task_stars.contains(&a.task_identity));
    let saved = serde_json::to_value(&s).unwrap();
    for key in ["recent", "stars"] {
        assert_eq!(saved[key], legacy[key]);
    }
    assert_eq!(s.task_info.len(), 1);
    assert_eq!(s.task_info[&a.task_identity].last_open, 222);
    assert!(!SCOPES.contains(&"收藏的工作树") && !SCOPES.contains(&"最近打开"));
    assert!(!SORTS.contains(&"最近打开"));
}
#[test]
fn sqlite_restart_and_scoping() {
    let (_d, mut s, p) = setup();
    let store_dir = p.join("store");
    let path = p.join("src");
    repo(&path);
    let t = &run(&s).trees[0];
    s.opened(t, 5);
    s.group = 1;
    s.task_tab = true;
    s.change_basis(true);
    let mut db = Store::open(&store_dir).unwrap();
    db.save(&s).unwrap();
    db.replace(std::slice::from_ref(t)).unwrap();
    drop(db);
    let db = Store::open(&store_dir).unwrap();
    let mut loaded = db.read().unwrap();
    assert!(loaded.task_tab && loaded.created);
    assert_eq!(loaded.group, 1);
    assert_eq!(loaded.sort, 6);
    assert!(t.task_identity.is_empty() && loaded.task_info.is_empty());
    assert!(db.cached(&loaded).unwrap()[0].unverified);
    loaded.roots.clear();
    assert!(db.cached(&loaded).unwrap().is_empty());
    let v = serde_json::to_value(loaded).unwrap();
    for k in [
        "recent",
        "stars",
        "query",
        "period",
        "scope",
        "lang",
        "iteration",
        "selection",
        "folded",
    ] {
        assert!(v.get(k).is_none())
    }
}
#[test]
fn invalid_options_and_reset() {
    let mut s = Settings {
        group: 77,
        zoom: 1,
        density: 100,
        sort: 321,
        widths: [0.; 6],
        ..Default::default()
    };
    s.normalize();
    assert_eq!((s.group, s.zoom, s.density, s.sort), (0, 100, 2, 5));
    assert_eq!(s.widths, MIN_WIDTH);
    s.group = 2;
    s.task_tab = true;
    s.created = true;
    s.prefix = false;
    s.theme = "暮紫".into();
    s.reset_general();
    assert!(!s.prefix && !s.task_tab && !s.created);
    assert_eq!(s.group, 0);
    assert_eq!(s.theme, "暮紫");
}
#[test]
fn theme_validation_last_known_good() {
    let (_d, mut s, p) = setup();
    let f = p.join("a.theme.json");
    let theme = json!({"version":1,"name":"夜色","mode":"dark","colors":{"link":"#FF1199"}});
    fs::write(&f, format!("\u{feff}{theme}")).unwrap();
    assert_eq!(theme::read(&f).unwrap().name, "夜色");
    fs::write(&f, theme.to_string()).unwrap();
    fs::write(p.join("bad.theme.json"), "{").unwrap();
    assert_eq!(theme::load(&p, &mut s).len(), 1);
    s.theme = "a.theme.json".into();
    assert_eq!(theme::resolve(&s, false).2[6], 0xff1199);
    fs::write(&f, vec![b' '; 65537]).unwrap();
    assert_eq!(theme::load(&p, &mut s).len(), 2);
    assert_eq!(theme::resolve(&s, false).2[6], 0xff1199);
    for bad in [
        json!({"unknown":"#112233"}),
        json!({"link":"red"}),
        json!({"accent":"#1234567"}),
    ] {
        let mut v = theme.clone();
        v["colors"] = bad;
        fs::write(&f, v.to_string()).unwrap();
        assert!(theme::read(&f).is_err())
    }
}
#[test]
fn all_builtin_palettes_export_and_roundtrip() {
    let (_d, mut s, p) = setup();
    let f = p.join("sample.theme.json");
    for (id, _) in theme::PRESETS {
        s.theme = id.to_owned();
        let (_, t, colors) = theme::resolve(&s, true);
        assert_eq!(t.colors.len(), 12);
        assert_ne!(colors[1], colors[2]);
        fs::write(&f, serde_json::to_vec(&t).unwrap()).unwrap();
        assert_eq!(theme::read(&f).unwrap().colors, t.colors)
    }
}
#[test]
fn grouping_and_all_sorts_survive_empty_values() {
    let a = sample();
    let b = Tree {
        path: "/test/empty".into(),
        detected: "目录".into(),
        ..Default::default()
    };
    let mut s = Settings::default();
    let f = Filter::default();
    let data = [a, b];
    for g in 0..4 {
        for sort in 0..8 {
            for desc in [true, false] {
                s.group = g;
                s.sort = sort;
                s.desc = desc;
                let r = f.run(&data, &s, Local::now());
                assert_eq!(r.count, 2);
                assert_eq!(r.rows.len(), if g == 1 { 2 } else { 4 });
            }
        }
    }
}
