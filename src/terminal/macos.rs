use super::*;
use crate::i18n::tr;
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use std::fs;

pub fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}
pub fn ghostty_installed() -> bool {
    [
        PathBuf::from("/Applications"),
        config::home_dir().join("Applications"),
    ]
    .iter()
    .any(|d| d.join("Ghostty.app/Contents/MacOS/ghostty").is_file())
}
pub fn executable(tool: Tool) -> Option<PathBuf> {
    let home = config::home_dir();
    let mut dirs: Vec<PathBuf> = env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .filter(|p| p.is_absolute())
        .collect();
    dirs.extend([
        home.join(".local/bin"),
        home.join(".volta/bin"),
        "/opt/homebrew/bin".into(),
        "/usr/local/bin".into(),
        home.join(".npm-global/bin"),
    ]);
    if let Ok(entries) = fs::read_dir(home.join(".nvm/versions/node")) {
        let mut versions = entries
            .flatten()
            .map(|e| e.path().join("bin"))
            .collect::<Vec<_>>();
        versions.sort_by_key(|p| std::cmp::Reverse(p.metadata().and_then(|m| m.modified()).ok()));
        dirs.extend(versions);
    }
    dirs.into_iter().map(|p| p.join(tool.command())).find(|p| {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            p.metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        }
        #[cfg(not(unix))]
        {
            p.is_file()
        }
    })
}
pub fn launch_command(exe: &Path, args: &[String]) -> Result<String> {
    let target = exe.to_str().context(tr("程序路径无效"))?;
    let parent = exe
        .parent()
        .and_then(Path::to_str)
        .context(tr("程序路径无效"))?;
    ensure!(
        exe.is_absolute() && !target.chars().any(char::is_control) && !parent.contains(':'),
        tr("程序路径无效")
    );
    Ok(format!(
        "exec /usr/bin/env PATH={}:\"$PATH\" {} {}",
        quote(parent),
        quote(target),
        args.iter().map(|s| quote(s)).collect::<Vec<_>>().join(" ")
    ))
}
const GHOSTTY: &str = include_str!("../ghostty.applescript");
pub fn existing(roots: &[PathBuf]) -> Result<Vec<(PathBuf, String)>> {
    if !ghostty_installed() {
        return Ok(vec![]);
    }
    let paths = roots.iter().filter_map(|r| r.to_str()).collect::<Vec<_>>();
    if paths.is_empty() {
        return Ok(vec![]);
    }
    let data = script(include_str!("../ghostty-list.applescript"), &paths)?;
    Ok(data
        .lines()
        .filter_map(|line| {
            let (i, tid) = line.split_once(' ')?;
            let index = i.parse::<usize>().ok()?.checked_sub(1)?;
            if tid.is_empty() {
                return None;
            }
            Some((PathBuf::from(paths.get(index)?), tid.to_owned()))
        })
        .collect())
}
pub fn focus(root: &Path, tid: &str) -> Result<()> {
    ensure!(
        script(
            GHOSTTY,
            &[
                root.to_str().context(tr("路径无效"))?,
                "",
                tid,
                "locate",
                ""
            ]
        )? == tid,
        tr("标签页已关闭或已切换目录，请重新查找")
    );
    Ok(())
}
const SYSTEM: &str = r#"on run argv
set workDir to item 1 of argv
set cmd to item 2 of argv
set scriptText to "cd " & quoted form of workDir
if cmd is not "" then set scriptText to scriptText & " && " & cmd
tell application "Terminal"
    do script scriptText
    activate
end tell
end run"#;
fn script(source: &str, argv: &[&str]) -> Result<String> {
    let result = Command::new("/usr/bin/osascript")
        .arg("-e")
        .arg(source)
        .args(argv)
        .output()?;
    ensure!(
        result.status.success(),
        tr("终端操作失败，请检查「隐私与安全性 → 自动化」授权及终端版本")
    );
    Ok(String::from_utf8(result.stdout)?.trim().to_owned())
}
fn surfaces() -> Result<Connection> {
    let db = Connection::open_with_flags(
        config::data_dir().join("Grove.sqlite3"),
        OpenFlags::SQLITE_OPEN_READ_WRITE,
    )?;
    init(&db)?;
    Ok(db)
}
fn init(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS terminal_ids(cwd TEXT,key TEXT,surface TEXT NOT NULL,PRIMARY KEY(cwd,key))")?;
    Ok(())
}
pub fn remembered(roots: &[PathBuf]) -> Result<Vec<(PathBuf, String)>> {
    let db = surfaces()?;
    let mut q=db.prepare("SELECT cwd,key FROM terminal_ids WHERE cwd IN (SELECT value FROM json_each(?1)) ORDER BY rowid DESC")?;
    Ok(q.query_map([serde_json::to_string(roots)?], |r| {
        Ok((PathBuf::from(r.get::<_, String>(0)?), r.get(1)?))
    })?
    .collect::<rusqlite::Result<_>>()?)
}
pub(super) fn start(
    root: &Path,
    title: &str,
    prefs: &Preferences,
    session: Option<Session<'_>>,
) -> Result<()> {
    let path = root.to_str().context(tr("路径无效"))?;
    let (key, cmd) = match session {
        Some((key, exe, args)) => (key, launch_command(exe, args)?),
        None => ("", String::new()),
    };
    if prefs.system_terminal {
        if cmd.is_empty() {
            ensure!(
                Command::new("/usr/bin/open")
                    .args(["-a", "Terminal", path])
                    .status()?
                    .success(),
                tr("终端启动失败")
            );
        } else {
            script(SYSTEM, &[path, &cmd])?;
        }
        return Ok(());
    }
    ensure!(
        ghostty_installed(),
        tr("未安装 Ghostty，请在「AI 与终端」选择系统终端")
    );
    ghost_launch(&surfaces()?, path, title, prefs, (key, &cmd), |params| {
        script(GHOSTTY, params)
    })
}
fn ghost_launch(
    db: &Connection,
    path: &str,
    title: &str,
    prefs: &Preferences,
    (key, cmd): (&str, &str),
    dispatch: impl FnOnce(&[&str]) -> Result<String>,
) -> Result<()> {
    let old: Option<String> = if prefs.reuse {
        db.query_row(
            "SELECT surface FROM terminal_ids WHERE cwd=?1 AND key=?2",
            (path, key),
            |r| r.get(0),
        )
        .optional()?
    } else {
        None
    };
    let mode = if prefs.new_window { "window" } else { "tab" };
    let label = if prefs.title {
        title
            .chars()
            .filter(|c| !c.is_control())
            .take(72)
            .collect::<String>()
    } else {
        String::new()
    };
    let tid = dispatch(&[path, cmd, old.as_deref().unwrap_or(""), mode, &label])?;
    ensure!(!tid.is_empty(), tr("未获取 Ghostty 终端 ID"));
    db.execute(
        "INSERT OR REPLACE INTO terminal_ids VALUES(?1,?2,?3)",
        (path, key, tid),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ghostty_reuses_only_the_same_worktree_and_session() {
        let db = Connection::open_in_memory().unwrap();
        init(&db).unwrap();
        let mut p = Preferences::default();
        for (dir, key, expected, new) in [
            ("/work", "claude@a", "", "1"),
            ("/work", "gemini@a", "", "2"),
            ("/work2", "claude@a", "", "3"),
            ("/work", "", "", "4"),
            ("/work", "claude@a", "1", "5"),
            ("/work", "claude@a", "5", "5"),
        ] {
            ghost_launch(&db, dir, "任务\n一", &p, (key, "cmd"), |argv| {
                assert_eq!(argv, &[dir, "cmd", expected, "tab", "任务一"]);
                Ok(new.to_owned())
            })
            .unwrap();
        }
        p.reuse = false;
        p.new_window = true;
        p.title = false;
        ghost_launch(&db, "/work", "任务一", &p, ("claude@a", "cmd"), |argv| {
            assert_eq!(argv, &["/work", "cmd", "", "window", ""]);
            Ok("6".to_owned())
        })
        .unwrap();
        p.reuse = true;
        assert!(
            ghost_launch(
                &db,
                "/work",
                "",
                &p,
                ("claude@a", "cmd"),
                |_| anyhow::bail!("拒绝")
            )
            .is_err()
        );
        ghost_launch(&db, "/work", "", &p, ("claude@a", "cmd"), |argv| {
            assert_eq!(argv[2], "6");
            Ok("6".to_owned())
        })
        .unwrap();
    }
}
