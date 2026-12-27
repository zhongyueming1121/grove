use grove::{
    config::{Settings, Store},
    sessions::*,
};
use rusqlite::{Connection, params};
use std::{fs, path::PathBuf};
use tempfile::tempdir;

const A: &str = "00000001-0000-4000-a000-000000000001";
const B: &str = "00000002-0000-4000-a000-000000000002";
const C: &str = "00000003-0000-4000-a000-000000000003";

#[test]
fn allows_only_codex_threads_or_ids() {
    let link = format!("codex://threads/{A}");
    assert_eq!(thread_id(&format!(" {link}\n")).unwrap(), A);
    assert_eq!(deep_link(&A.to_uppercase()).unwrap(), link);
    for bad in [
        format!("https://threads/{A}"),
        format!("{link}?prompt=do"),
        format!("{link}#x"),
        format!("codex://new/{A}"),
        format!("{A}/../{B}"),
        String::from("file:///tmp/example"),
        "x".repeat(36),
        A.replace('-', "_"),
    ] {
        assert!(thread_id(&bad).is_err());
    }
}

#[test]
fn only_current_roots_and_non_archived_main_chats_without_prompt_fields() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    let root = home.join("我的 空间");
    let other = home.join("我的 空间-2");
    let file = home.join("state_10.sqlite");
    fs::write(home.join("state_9.sqlite"), "old").unwrap();
    let db = Connection::open(&file).unwrap();
    db.execute_batch(
        "CREATE TABLE threads(id TEXT, cwd TEXT, name TEXT, updated_at INTEGER,
        archived INTEGER, source TEXT, attached_thread_parent_id TEXT);",
    )
    .unwrap();
    for (id, cwd, name, at, archived, src, parent) in [
        (A, &root, "会话 A", 10, 0, "cli", None),
        (B, &other, "同名会话", 20, 0, "vscode", None),
        (C, &root, "子代理", 30, 0, r#"{"subagent":{}}"#, None),
        (C, &root, "已归档", 31, 1, "vscode", None),
        (C, &root, "子会话", 32, 0, "vscode", Some(A)),
        ("invalid", &root, "不合法", 34, 0, "vscode", None),
    ] {
        db.execute(
            "INSERT INTO threads VALUES(?,?,?,?,?,?,?)",
            params![id, cwd.to_str(), name, at, archived, src, parent],
        )
        .unwrap();
    }
    drop(db);
    let bytes = fs::read(&file).unwrap();
    let only = discover(home, std::slice::from_ref(&root)).unwrap();
    assert_eq!(only.len(), 1);
    let mut links = Links::default();
    assert_eq!(links.active(&only)[0].title(), "会话 A");
    links.unlink(A);
    assert!(links.active(&only).is_empty());
    links.add(A, "", &only).unwrap();
    assert_eq!(links.active(&only)[0].id, A);
    assert!(discover(home, &[root.join("child")]).unwrap().is_empty());
    let both = discover(home, &[root, other]).unwrap();
    assert_eq!(both.len(), 2);
    assert_eq!(both[0].link.id, B);
    assert!(Links::default().active(&both).is_empty());
    assert_eq!(fs::read(file).unwrap(), bytes);
}

#[test]
fn manual_links_are_per_task_and_survive_refresh_and_restart() {
    let home = tempdir().unwrap();
    let db = Store::open(home.path()).unwrap();
    let mut prefs = Settings::default();
    let key = "workspace-a/task";
    let links = prefs.sessions.entry(key.into()).or_default();
    links.add(A, "原名称", &[]).unwrap();
    links.add(&deep_link(A).unwrap(), "新名称", &[]).unwrap();
    links.add(A, "", &[]).unwrap();
    assert!(links.add(C, "Bad\nname", &[]).is_err());
    links.add(B, "辅助", &[]).unwrap();
    links.primary(B);
    links.unlink(C);
    prefs.discover_sessions = false;
    db.save(&prefs).unwrap();
    drop(db);
    let mut restored = Store::open(home.path()).unwrap().read().unwrap();
    assert!(!restored.discover_sessions);
    assert!(!restored.sessions.contains_key("workspace-b/task"));
    let saved = restored.sessions.get_mut(key).unwrap();
    assert_eq!(saved.active(&[]).len(), 2);
    assert!(saved.ignored.contains(C));
    assert_eq!(saved.saved[0].id, B);
    assert_eq!(saved.saved[1].name, "新名称");
    saved.unlink(B);
    assert_eq!(saved.saved[0].id, A);
    saved.add(B, "恢复", &[]).unwrap();
    assert!(!saved.ignored.contains(B));
}

#[test]
fn missing_incompatible_and_older_indexes_do_not_expose_first_messages() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    let roots = [home.join("root")];
    assert!(discover(home, &roots).unwrap().is_empty());
    let path = home.join("state_5.sqlite");
    let db = Connection::open(path).unwrap();
    assert!(discover(home, &roots).is_err());
    db.execute_batch(
        "CREATE TABLE threads(id TEXT,cwd TEXT,updated_at INTEGER,
        archived INTEGER,source TEXT,title TEXT,first_user_message TEXT)",
    )
    .unwrap();
    db.execute(
        "INSERT INTO threads VALUES(?,?,100,0,'cli','private','private')",
        params![A, roots[0].to_str()],
    )
    .unwrap();
    let found = discover(home, &roots).unwrap();
    assert_eq!(found[0].link.title(), "Codex · 00000001");
}

#[test]
#[ignore = "explicitly opt in with a known local Codex worktree and session ID"]
fn local_codex_index_detects_the_expected_thread() {
    let path = PathBuf::from(std::env::var_os("GROVE_TEST_ROOT").unwrap());
    let id = std::env::var("CODEX_THREAD_ID").unwrap();
    let found = discover(&codex_home(), &[path]).unwrap();
    assert!(found.iter().any(|m| m.link.id == id));
}
