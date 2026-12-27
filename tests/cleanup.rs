use chrono::{Local, TimeZone};
use grove::{
    cleanup::Batch,
    config::{Root, Settings},
    model::{Tag, Tree},
    query::{Filter, TASKS},
};

fn tree(name: &str, task: &str, version: &str, age: Option<i64>) -> Tree {
    Tree {
        path: format!("/workspace/{name}").into(),
        task: task.into(),
        task_identity: task.into(),
        task_title: task.into(),
        repo: name.into(),
        branch: "feature".into(),
        tag: Tag::Partial(version.into()),
        changed: age,
        created: Some(0),
        ..Default::default()
    }
}

#[test]
fn calendar_month_uses_commit_time_and_natural_order_across_filters() {
    let now = Local.with_ymd_and_hms(2024, 3, 31, 12, 0, 0).unwrap();
    let cutoff = Local
        .with_ymd_and_hms(2024, 2, 29, 12, 0, 0)
        .unwrap()
        .timestamp();
    let s = Settings {
        created: true,
        ..Default::default()
    };
    let mut trees = vec![
        tree("api", "A", "3.9", Some(cutoff - 1)),
        tree("boundary", "B", "3.9", Some(cutoff)),
        tree("latest", "C", "3.10", Some(1)),
        tree("same", "D", "3.010", Some(1)),
        tree("no-iteration", "E", "", Some(1)),
        tree("unknown-time", "F", "3.9", None),
        tree("dirty", "G", "3.9", Some(1)),
        tree("main", "H", "3.9", Some(1)),
    ];
    trees[0].created = Some(now.timestamp());
    trees[6].changes.pending = Some(1);
    trees[7].main = true;
    for scope in [0, TASKS] {
        for version in ["", "3.9"] {
            let filter = Filter {
                scope,
                iteration: version.into(),
                ..Default::default()
            };
            let mut batch = Batch::new(&trees, &s, &filter, now);
            assert_eq!(batch.before, Some(cutoff));
            batch.select(true);
            assert_eq!(batch.indices().collect::<Vec<_>>(), [0]);
        }
    }
}

#[test]
fn task_checks_hidden_members_and_tree_mode_only_selects_matching_paths() {
    let s = Settings::default();
    let now = Local::now();
    let mut trees = vec![
        tree("visible", "A", "1", Some(1)),
        tree("second", "A", "1", Some(2)),
        tree("latest", "B", "2", Some(3)),
    ];
    let mut filter = Filter {
        scope: TASKS,
        query: "visible".into(),
        ..Default::default()
    };
    let mut batch = Batch::new(&trees, &s, &filter, now);
    batch.select(true);
    assert_eq!(batch.indices().count(), 2);
    for (version, date) in [
        ("2", Some(1)),
        ("1", Some(now.timestamp())),
        ("1", None),
        ("", Some(1)),
    ] {
        trees[1] = tree("hidden", "A", version, date);
        let mut batch = Batch::new(&trees, &s, &filter, now);
        batch.select(true);
        assert!(batch.picked.is_empty());
        batch.select(false);
        assert_eq!(batch.indices().count(), 2);
    }
    filter.scope = 0;
    let mut batch = Batch::new(&trees, &s, &filter, now);
    batch.select(true);
    assert_eq!(batch.indices().collect::<Vec<_>>(), [0]);
}

#[test]
fn newest_is_per_workspace_and_branch_fallback_obeys_settings() {
    let mut s = Settings {
        roots: vec![Root::new("/workspace"), Root::new("/other")],
        prefix: true,
        ..Default::default()
    };
    let mut trees = vec![
        tree("old", "old", "", Some(1)),
        tree("new", "new", "2034.0.0.0", Some(1)),
        tree("other", "other", "2038.0.0.0", Some(1)),
    ];
    trees[0].branch = "2033.9.0.0/feat/draft".into();
    trees[2].path = "/other/checkout".into();
    let mut batch = Batch::new(&trees, &s, &Filter::default(), Local::now());
    batch.select(true);
    assert_eq!(batch.indices().collect::<Vec<_>>(), [0]);
    s.prefix = false;
    let mut batch = Batch::new(&trees, &s, &Filter::default(), Local::now());
    batch.select(true);
    assert!(batch.picked.is_empty());
}

#[test]
fn shift_select_and_unselect_skip_main_and_roots() {
    let mut rows: Vec<_> = (0..6)
        .map(|i| tree(&i.to_string(), "a", "1", Some(9 - i)))
        .collect();
    rows[1].main = true;
    let s = Settings {
        roots: vec![Root::new(&rows[2].path)],
        group: 1,
        sort: 5,
        desc: true,
        ..Default::default()
    };
    let mut batch = Batch::new(&rows, &s, &Filter::default(), Local::now());
    assert!(batch.picked.is_empty());
    batch.toggle(0, false);
    batch.toggle(4, true);
    assert_eq!(batch.indices().collect::<Vec<_>>(), [0, 3, 4]);
    batch.toggle(4, false);
    batch.toggle(0, true);
    assert!(batch.picked.is_empty());
    batch.select(false);
    assert_eq!(batch.indices().count(), 4);
}
