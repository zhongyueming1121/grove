#![cfg(windows)]

use grove::{
    config::Settings,
    launcher::{CommandSpec, FILE_MANAGER, launch, valid_app},
    model::display,
    scan::inspect,
};
use std::{fs, path::Path, process::Command, time::Duration};

#[test]
fn codex_uses_the_exact_windows_root_across_path_formats() {
    let temp = tempfile::tempdir().unwrap();
    let db = rusqlite::Connection::open(temp.path().join("state_5.sqlite")).unwrap();
    db.execute_batch("CREATE TABLE threads(id, cwd, updated_at, archived, source)")
        .unwrap();
    for (n, path) in [
        r"\\?\D:\代码\app",
        "d:/代码/app",
        r"D:\代码\app2",
        r"D:\代码\app\src",
        r"\\?\UNC\host\dev\app",
    ]
    .into_iter()
    .enumerate()
    {
        db.execute(
            "INSERT INTO threads VALUES(?1, ?2, 1, 0, 'cli')",
            (format!("0000000{n}-1111-4222-8333-123456789abc"), path),
        )
        .unwrap();
    }
    let root = Path::new(r"D:\代码\app");
    let found = grove::sessions::discover(temp.path(), &[root.into()]).unwrap();
    assert_eq!(found.len(), 2);
    assert!(
        found
            .iter()
            .all(|f| f.cwd == root && f.link.cwd.as_deref() == Some(root))
    );
}

#[test]
fn refuse_invalid_protocols_and_executables_as_documents() {
    for invalid in [
        "file:///C:/Windows/notepad.exe",
        "cmd:echo",
        "codex://new",
        "http://example.com",
        "https://reader@example.com",
    ] {
        assert!(grove::launcher::open_folder(Path::new(invalid)).is_err());
    }
    let exe = std::env::current_exe().unwrap();
    assert!(grove::launcher::open_folder(&exe).is_err());
}

#[test]
fn windows_native_paths_and_argument_boundaries() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("中文 project & foo, bar");
    git2::Repository::init(&root).unwrap();
    let mut settings = Settings::default();
    settings.add_root(&root).unwrap();
    settings.add_root(&root.join(".")).unwrap();
    assert_eq!(settings.roots.len(), 1);
    let tree = inspect(&settings.roots[0].path).unwrap();
    assert!(!tree.id().starts_with(r"\\?\"));
    assert_eq!(settings.default_app("目录"), FILE_MANAGER);
    let mock = temp.path().join("测试 IDE.EXE");
    let src = temp.path().join("mock.rs");
    fs::write(
        &src,
        r#"fn main() {
        let args: Vec<_> = std::env::args_os().skip(1).collect();
        let (path, file) = match &args[..] {
            [path] => (path, "direct"),
            [flag, path] if flag == "--project" => (path, "custom"),
            _ => panic!("unexpected arguments"),
        };
        std::fs::write(std::path::Path::new(path).join(file), path.to_str().unwrap()).unwrap();
    }"#,
    )
    .unwrap();
    assert!(
        Command::new("rustc")
            .arg(src)
            .arg("-o")
            .arg(&mock)
            .status()
            .unwrap()
            .success()
    );
    assert!(valid_app(&mock));
    settings.commands.insert(
        "test".into(),
        CommandSpec {
            program: mock.clone(),
            args: vec!["--project".into(), "{path}".into()],
        },
    );
    for (app, marker) in [(display(&mock), "direct"), ("test".to_owned(), "custom")] {
        launch(&tree, &settings, &app).unwrap();
        for _ in 0..100 {
            if fs::read_to_string(root.join(marker)).is_ok_and(|p| p == tree.id()) {
                break;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        assert_eq!(fs::read_to_string(root.join(marker)).unwrap(), tree.id());
    }
    assert!(!valid_app(Path::new("relative.exe")));
    assert!(!valid_app(&root));
    assert!(launch(&tree, &settings, &display(&root.join("missing.exe"))).is_err());
}
