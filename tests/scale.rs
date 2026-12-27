use chrono::Local;
use grove::{config::Settings, query::Filter, scan::scan};
use std::{
    fs,
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};

#[test]
#[ignore = "release benchmark for grouped task searches"]
fn task_search_budget() {
    use grove::{
        model::Tree,
        query::{SearchIndex, TASKS},
    };
    let s = Settings::default();
    for size in [500, 1000, 5000] {
        let items: Vec<_> = (0..size)
            .map(|i| {
                let task = format!("task-{}", i / 4);
                Tree {
                    task: task.clone(),
                    task_identity: task,
                    task_title: format!("功能 {}", i / 4),
                    path: format!("/workspace/{i}/repo").into(),
                    project: format!("repo-{}", i % 4),
                    repo: format!("服务-{}", i % 4),
                    branch: "feat/example".into(),
                    modules: vec!["billing-core".into()],
                    detected: "Java".into(),
                    changed: Some(i as i64),
                    ..Default::default()
                }
            })
            .collect();
        let start = Instant::now();
        let index = SearchIndex::build(&items, &s);
        let build = start.elapsed();
        let mut times = vec![];
        for query in ["服务", "billing-core", "功能 java", "no-match", "task-10"]
            .into_iter()
            .cycle()
            .take(50)
        {
            let f = Filter {
                scope: TASKS,
                query: query.into(),
                ..Default::default()
            };
            let now = Local::now();
            let start = Instant::now();
            let hits = f.run_indexed(&items, &s, now, &index);
            times.push(start.elapsed());
            assert_eq!(hits.rows, f.run(&items, &s, now).rows);
            if query == "服务" {
                assert_eq!(hits.task_count, size / 4);
            }
        }
        times.sort();
        println!(
            "{size} trees, index {build:?}, task query P95 {:?}",
            times[47]
        );
        assert!(times[47] < Duration::from_millis(100));
    }
}

#[test]
#[ignore = "creates 100,000 temporary folders on local disk"]
fn performance_budget() {
    let temp = tempfile::tempdir().unwrap();
    let mut s = Settings::default();
    s.add_root(temp.path()).unwrap();
    for n in 0..500 {
        let p = temp.path().join(format!("项目-{n:03}"));
        let repo = git2::Repository::init(&p).unwrap();
        repo.set_head("refs/heads/2028.0.1.1/feat/test").unwrap();
        fs::write(p.join("go.mod"), "module example.org/grove").unwrap();
        for k in 1..200 {
            fs::create_dir(p.join(format!("pkg-{k}"))).unwrap()
        }
    }
    let start = Instant::now();
    let mut first = None;
    let scan = scan(&s, &AtomicBool::new(false), |_| {
        first.get_or_insert_with(|| start.elapsed());
    });
    let total = start.elapsed();
    let first = first.unwrap();
    assert!(scan.errors.is_empty());
    assert_eq!(scan.trees.len(), 500);
    assert_eq!(scan.visited, 100001);
    let mut times = vec![];
    for n in 0..150 {
        let f = Filter {
            query: ["项目-0 Go", "test", "项目-399", "never", "2028.0.1.1"][n % 5].into(),
            ..Default::default()
        };
        let start = Instant::now();
        let result = f.run(&scan.trees, &s, Local::now());
        times.push(start.elapsed());
        assert_eq!(result.visible.len(), [100, 500, 1, 0, 500][n % 5]);
    }
    times.sort();
    let p95 = times[142];
    println!("100000 dirs / 500 worktrees: first {first:?}, full {total:?}, search p95 {p95:?}");
    assert!(first < Duration::from_secs(2));
    assert!(p95 < Duration::from_millis(100))
}
