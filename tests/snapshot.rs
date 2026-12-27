use chrono::{Local, TimeZone};
use grove::{
    config::Settings,
    query::{Filter, Period, Row},
    scan::scan,
};
use std::{collections::HashSet, sync::atomic::AtomicBool};
/// Run using the isolated directory produced by fixtures.py.
#[test]
#[ignore = "needs PRD snapshot fixtures and Asia/Shanghai time"]
fn snapshot_108() {
    let mut s = Settings::default();
    s.add_root(std::path::Path::new(
        &std::env::var("GROVE_FIXTURE").unwrap(),
    ))
    .unwrap();
    let report = scan(&s, &AtomicBool::new(false), |_| {});
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let t = report.trees;
    assert_eq!(t.len(), 108);
    assert_eq!(t.iter().filter(|v| v.main).count(), 28);
    assert_eq!(t.iter().filter(|v| v.branch.is_empty()).count(), 7);
    assert_eq!(t.iter().map(|v| &v.repo).collect::<HashSet<_>>().len(), 28);
    let now = Local.with_ymd_and_hms(2026, 12, 26, 1, 29, 9).unwrap();
    let list = Filter::default().run(&t, &s, now);
    assert_eq!(list.count, 108);
    assert_eq!(
        t.iter().map(|v| &v.common).collect::<HashSet<_>>().len(),
        28
    );
    assert!(matches!(&list.rows[0],Row::Group(name,3) if name=="订单导出"));
    for (q, n, app) in [
        ("订单导出", 3, "IntelliJ IDEA"),
        ("订单导出 order-CORE", 1, "IntelliJ IDEA"),
        ("order-contract", 7, "IntelliJ IDEA"),
        ("导出接口 internal-1", 0, ""),
        ("web/", 0, ""),
        ("订单导出 Web", 1, "WebStorm"),
        ("音频降噪 滤波算法", 1, "CLion"),
        ("订单导出 Go", 1, "GoLand"),
    ] {
        let main = Filter {
            query: q.into(),
            ..Default::default()
        }
        .run(&t, &s, now);
        assert_eq!(main.count, n, "{q}");
        let quick = Filter::default().quick_trees(q, &t, &s, now);
        assert_eq!(quick.len(), n);
        assert!(quick.iter().all(|i| main.visible.contains(i)));
        if let Some(i) = main.first {
            assert_eq!(s.app(&t[i]), app);
        }
    }
    let ranges = [
        Period::Week,
        Period::Month,
        Period::custom("2026-12-23", "2026-12-25").unwrap(),
    ];
    for (p, n, m) in [(0, 44, 40), (1, 90, 88), (2, 24, 20)] {
        let f = Filter {
            period: ranges[p].clone(),
            ..Default::default()
        };
        s.created = false;
        let a = f.run(&t, &s, now);
        assert_eq!(a.count, n);
        s.created = true;
        let b = f.run(&t, &s, now);
        assert_eq!(b.count, m);
    }
    let f = Filter {
        period: ranges[2].clone(),
        iteration: "2033.2.1.0".into(),
        lang: "Go".into(),
        ..Default::default()
    };
    assert_eq!(f.run(&t, &s, now).count, 2);
    s.created = false;
    assert_eq!(f.run(&t, &s, now).count, 1);
}
