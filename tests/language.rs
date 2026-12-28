// A separate test binary keeps the process-wide UI locale isolated.
use chrono::Local;
use grove::{
    config::{Settings, Store, TaskInfo},
    i18n::{Language, project_type, tr},
    model::{AI_RULE, Tree},
    query::{Filter, searches_changes},
};

#[test]
fn language_is_a_display_preference_not_a_project_identifier() {
    let profile = tempfile::tempdir().unwrap();
    let store = Store::open(profile.path()).unwrap();
    let mut prefs: Settings = serde_json::from_str("{}").unwrap();
    assert_eq!(prefs.language, Language::Chinese);
    let mut tree = Tree {
        detected: "文档".into(),
        branch: "feat/topic".into(),
        ..Default::default()
    };
    tree.changes.pending = Some(1);
    tree.changes.committed = Some(false);
    prefs.mappings.insert("文档".into(), "笔记".into());
    assert_eq!(prefs.app(&tree), "笔记");
    prefs.language = Language::English;
    store.save(&prefs).unwrap();
    let mut saved = store.read().unwrap();
    assert_eq!(saved.language, Language::English);
    saved.language.activate();
    assert_eq!(TaskInfo::default().status(), "Not started");
    assert_eq!(tree.changes.badge(), Some("Uncommitted"));
    assert_eq!(project_type(tree.language(&saved)), "Docs");
    assert_eq!(project_type("任务"), "任务");
    assert_eq!(saved.app(&tree), "笔记");
    assert_eq!(tree.branch, "feat/topic");
    assert!(tr(AI_RULE).contains("worktree-label.json"));
    assert!(tr(AI_RULE).contains("Never infer"));
    for (query, expected) in [
        ("Changed", true),
        ("未提交", true),
        ("uncommitted", true),
        ("已提交", false),
        ("committed", false),
    ] {
        assert!(searches_changes(query));
        let f = Filter {
            query: query.to_owned(),
            ..Filter::default()
        };
        assert_eq!(f.matches(&tree, &saved, Local::now()), expected, "{query}");
    }
    saved.reset_general();
    saved.language.activate();
    assert_eq!(TaskInfo::default().status(), "待开始");
    assert_eq!(tree.changes.badge(), Some("未提交"));
    assert_eq!(saved.app(&tree), "笔记");
}
