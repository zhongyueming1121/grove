use grove::{
    config::{Settings, Store},
    hooks,
    sessions::*,
    terminal,
};
use rusqlite::Connection;
use serde_json::json;
use std::{fs, path::Path};
use tempfile::tempdir;

const A: &str = "019abcd0-0000-4444-aaaa-123456789abc";
const B: &str = "019abcd0-1111-4444-aaaa-123456789abc";
fn env(root: &Path) -> Locations {
    Locations {
        codex: root.join("codex"),
        gemini: root.join(".gemini"),
        claude: root.join(".claude"),
        data: root.join("profile"),
    }
}
fn sample(file: &Path, data: &str) {
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, data).unwrap();
}
#[test]
fn exact_worktree_even_when_claude_encodings_collide_and_gemini_uses_marker() {
    let tmp = tempdir().unwrap();
    let env = env(tmp.path());
    let one = tmp.path().join("my repo");
    let other = tmp.path().join("my-repo");
    let project: String = one
        .to_str()
        .unwrap()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    for (id, cwd) in [(A, &one), (B, &other)] {
        let d = json!({"cwd":cwd,"sessionId":id,"message":{"content":"not an alias"}});
        sample(
            &env.claude
                .join("projects")
                .join(&project)
                .join(format!("{id}.jsonl")),
            &format!("{{}}\n{d}\n"),
        );
        let project = env.gemini.join("tmp").join(id);
        sample(&project.join(".project_root"), cwd.to_str().unwrap());
        sample(
            &project.join("chats/session-any.jsonl"),
            &format!("{{\"sessionId\":\"{id}\"}}\ninvalid conversation"),
        );
        sample(
            &project.join("chats/session-child.jsonl"),
            &format!("{{\"sessionId\":\"{B}\",\"kind\":\"subagent\"}}"),
        );
    }
    let mut prefs = Preferences::default();
    let (matches, errors) = discover_all(&env, &prefs, std::slice::from_ref(&one));
    assert!(errors.is_empty());
    assert_eq!(matches.len(), 2);
    assert!(
        matches
            .iter()
            .all(|m| m.cwd == one && m.link.uuid() == A && m.link.name.is_empty())
    );
    assert_ne!(matches[0].link.id, matches[1].link.id);
    let mut links = Links::default();
    assert!(links.active(&matches).is_empty());
    links.add(&matches[0].link.id, "", &matches).unwrap();
    assert_eq!(links.saved[0].cwd.as_ref(), Some(&one));
    let id = &matches[0].link.id;
    links
        .add_at(id, "custom", &matches, Some(other.clone()))
        .unwrap();
    links.add(id, "renamed", &matches).unwrap();
    assert_eq!(links.saved[0].cwd.as_ref(), Some(&other));
    prefs.enabled[1] = false;
    let (matches, _) = discover_all(&env, &prefs, &[one]);
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].link.tool(), Tool::Gemini);
}
#[test]
fn same_id_is_isolated_across_tools_and_old_codex_links_work() {
    let mut links: Links =
        serde_json::from_value(json!({"saved":[{"id":A,"name":"Codex"}]})).unwrap();
    for t in Tool::ALL.into_iter().skip(1) {
        links
            .add_at(&t.key(A).unwrap(), "", &[], Some("/work".into()))
            .unwrap();
    }
    assert_eq!(links.saved.len(), 4);
    assert_eq!(links.saved[0].tool(), Tool::Codex);
    let claude = Tool::Claude.key(A).unwrap();
    links.primary(&claude);
    links.unlink(A);
    assert_eq!(links.saved[0].id, claude);
    assert!(links.add("remote@anything", "", &[]).is_err());
    assert!(Tool::Gemini.key(&format!("codex://threads/{A}")).is_err());
    assert!(Tool::Antigravity.key(&format!("{A};open")).is_err());
}
#[test]
fn hook_is_scoped_deduped_and_overruled_by_user() {
    let tmp = tempdir().unwrap();
    let p = env(tmp.path());
    let root = dunce::canonicalize(tmp.path()).unwrap();
    let store = Store::open(&p.data).unwrap();
    let mut cfg = Settings::default();
    cfg.ai.hooks = [true, true];
    store.save(&cfg).unwrap();
    let input =
        json!({"session_id":A,"cwd":root,"hook_event_name":"SessionStart","unknown":"ignore"})
            .to_string();
    hooks::record(&p.data, Tool::Claude, input.as_bytes()).unwrap();
    assert!(
        discover_all(&p, &cfg.ai, std::slice::from_ref(&root))
            .0
            .is_empty()
    );
    let conn = Connection::open(p.data.join("Grove.sqlite3")).unwrap();
    conn.execute("INSERT INTO tree_cache VALUES(?1,'{}')", [root.to_str()])
        .unwrap();
    for _ in 0..2 {
        hooks::record(&p.data, Tool::Claude, input.as_bytes()).unwrap();
    }
    let (mut found, errors) = discover_all(&p, &cfg.ai, std::slice::from_ref(&root));
    assert!(errors.is_empty());
    assert_eq!(found.len(), 1);
    let mut links = Links::default();
    found.push(
        Tool::Codex
            .metadata(B, root.clone(), i64::MAX, false)
            .unwrap(),
    );
    let key = Tool::Claude.key(A).unwrap();
    assert_eq!(links.active(&found)[0].id, key);
    links.unlink(&key);
    assert!(links.active(&found).is_empty());
    links.add(B, "manual", &found).unwrap();
    assert_eq!(links.active(&found)[0].id, B);
    hooks::record(&p.data, Tool::Gemini, input.as_bytes()).unwrap();
    let (multiple, _) = discover_all(&p, &cfg.ai, std::slice::from_ref(&root));
    assert_eq!(multiple.len(), 2);
    assert!(Links::default().active(&multiple).is_empty());
    assert!(
        discover_all(&p, &cfg.ai, &[root.join("other")])
            .0
            .is_empty()
    );
    cfg.ai.hooks = [false, false];
    assert!(discover_all(&p, &cfg.ai, &[root]).0.is_empty());
}
#[test]
fn installing_and_removing_hooks_preserves_other_tools() {
    let tmp = tempdir().unwrap();
    let p = env(tmp.path());
    let old = json!({"other":{"setting":1},"hooks":{"SessionStart":[{"matcher":"resume","hooks":[{"type":"command","command":"keep this"}]}]}});
    sample(&p.settings(0), &old.to_string());
    let path = if cfg!(windows) {
        Path::new(r"C:\Apps\It's Grove\中文 & SDK\Grove.exe")
    } else {
        Path::new("/Applications/It's Grove.app/Contents/MacOS/Grove")
    };
    let none = [false; 2];
    let both = [true; 2];
    hooks::configure(&p, none, both, path).unwrap();
    hooks::configure(&p, none, both, path).unwrap();
    let read =
        |i| serde_json::from_slice::<serde_json::Value>(&fs::read(p.settings(i)).unwrap()).unwrap();
    assert_eq!(
        read(0)["hooks"]["SessionStart"].as_array().unwrap().len(),
        2
    );
    assert_eq!(
        read(1)["hooks"]["SessionStart"].as_array().unwrap().len(),
        1
    );
    hooks::configure(&p, both, none, path).unwrap();
    assert_eq!(read(0), old);
    assert_eq!(read(1), json!({}));
    sample(&p.settings(1), "{bad");
    assert!(hooks::configure(&p, none, both, path).is_err());
    assert_eq!(read(0), old);
    assert_eq!(fs::read(p.settings(1)).unwrap(), b"{bad");
    assert!(hooks::configure(&p, none, [true, false], Path::new("/Volumes/Grove/Grove")).is_err());
}
#[test]
fn all_launch_routes_use_the_exact_id() {
    for (tool, desktop, args) in [
        (Tool::Codex, false, vec!["resume", A]),
        (Tool::Claude, false, vec!["--resume", A]),
        (Tool::Claude, true, vec!["--desktop", "--resume", A]),
        (Tool::Gemini, false, vec!["--resume", A]),
        (Tool::Antigravity, false, vec!["--conversation", A]),
    ] {
        let link = tool.metadata(A, "/tmp".into(), 1, false).unwrap().link;
        assert_eq!(terminal::args(&link, desktop).unwrap(), args)
    }
}
#[cfg(unix)]
#[test]
fn quote_absolute_cli_paths_and_argv_without_running_embedded_text() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempdir().unwrap();
    let exe = tmp.path().join("a '目录; $(exit 4)").join("gemini");
    sample(&exe, "#!/bin/sh\nprintf '%s\\n' \"$@\"\n");
    fs::set_permissions(&exe, fs::Permissions::from_mode(0o700)).unwrap();
    let args = vec!["--resume".to_string(), A.to_string()];
    let script = terminal::launch_command(&exe, &args).unwrap();
    let out = std::process::Command::new("/bin/sh")
        .args(["-c", &script])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!("--resume\n{A}\n")
    );
}
