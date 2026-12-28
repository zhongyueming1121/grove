//! Opt-in SessionStart hooks. No AI messages or commands come from worktrees.
use crate::sessions::{Locations, Match, Preferences, Tool};
use crate::{i18n::tr, tr_format};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OpenFlags};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

const TOOLS: [Tool; 2] = [Tool::Claude, Tool::Gemini];
fn path(db: &Path) -> PathBuf {
    db.join("Grove.sqlite3")
}
fn db(dir: &Path) -> Result<Connection> {
    let conn = Connection::open_with_flags(path(dir), OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    conn.busy_timeout(Duration::from_millis(350))?;
    conn.execute_batch("CREATE TABLE IF NOT EXISTS ai_events(key TEXT PRIMARY KEY,cwd TEXT NOT NULL,stamp INTEGER NOT NULL)")?;
    Ok(conn)
}
#[derive(Deserialize)]
struct Start {
    hook_event_name: String,
    cwd: PathBuf,
    session_id: String,
}
pub fn record(dir: &Path, tool: Tool, stream: impl Read) -> Result<()> {
    let i = TOOLS
        .iter()
        .position(|t| *t == tool)
        .context(tr("未知来源"))?;
    let event: Start = serde_json::from_reader(stream.take(131072))?;
    ensure!(
        event.hook_event_name == "SessionStart" && event.cwd.is_absolute(),
        tr("事件无效")
    );
    let id = tool.key(&event.session_id)?;
    let root = dunce::canonicalize(event.cwd)?;
    let c = db(dir)?;
    let enabled: bool = c.query_row(
        "SELECT coalesce(json_extract(value,'$.discover_sessions'),1)
            AND json_extract(value,?1) AND json_extract(value,?2)
            AND EXISTS(SELECT 1 FROM tree_cache WHERE path=?3) FROM config WHERE id=1",
        (
            format!("$.ai.hooks[{i}]"),
            format!("$.ai.enabled[{}]", i + 1),
            root.to_str(),
        ),
        |r| r.get(0),
    )?;
    if enabled {
        c.execute(
            "INSERT OR REPLACE INTO ai_events VALUES(?1,?2,unixepoch())",
            (id, root.to_str()),
        )?;
    }
    Ok(())
}
pub fn collect(
    paths: &Locations,
    prefs: &Preferences,
    roots: &BTreeSet<PathBuf>,
    out: &mut Vec<Match>,
) -> Result<()> {
    let c = db(&paths.data)?;
    let mut q=c.prepare("SELECT key,cwd,stamp FROM ai_events WHERE cwd IN (SELECT value FROM json_each(?1)) ORDER BY stamp DESC")?;
    let mut rows = q.query([serde_json::to_string(roots)?])?;
    while let Some(row) = rows.next()? {
        let key: String = row.get(0)?;
        let (tool, id) = Tool::split(&key);
        if let Some(i) = TOOLS.iter().position(|t| *t == tool)
            && prefs.enabled[i + 1]
            && prefs.hooks[i]
            && let Ok(m) = tool.metadata(
                id,
                PathBuf::from(row.get::<_, String>(1)?),
                row.get(2)?,
                true,
            )
        {
            out.push(m)
        }
    }
    Ok(())
}
fn marker(tool: Tool) -> String {
    if cfg!(windows) {
        format!(" --session-hook {} --grove-session-v1", tool.command())
    } else {
        format!(" --session-hook {} # grove-session-v1", tool.command())
    }
}
fn owned(entry: &Value, tool: Tool) -> bool {
    entry["type"] == "command"
        && entry["command"]
            .as_str()
            .is_some_and(|s| s.ends_with(&marker(tool)))
}
fn updated(bytes: &[u8], install: bool, tool: Tool, exe: &Path) -> Result<Vec<u8>> {
    let mut data: Value = serde_json::from_slice(bytes)?;
    let hooks = data
        .as_object_mut()
        .context(tr("配置不是 JSON 对象"))?
        .entry("hooks")
        .or_insert(json!({}))
        .as_object_mut()
        .context(tr("hooks 格式不兼容"))?;
    let groups = hooks
        .entry("SessionStart")
        .or_insert(json!([]))
        .as_array_mut()
        .context(tr("SessionStart 格式不兼容"))?;
    groups.retain_mut(|group| {
        let Some(entries) = group.get_mut("hooks").and_then(Value::as_array_mut) else {
            return true;
        };
        let before = entries.len();
        entries.retain(|e| !owned(e, tool));
        before == 0 || !entries.is_empty()
    });
    if install {
        ensure!(
            exe.is_absolute() && !exe.starts_with("/Volumes"),
            tr("请先将 Grove 安装到应用程序")
        );
        let target = exe.to_str().context(tr("程序路径无效"))?;
        ensure!(!target.chars().any(char::is_control), tr("程序路径无效"));
        #[cfg(windows)]
        let quoted = {
            // The same hook can run through cmd or Git Bash. Refuse shell expansion.
            ensure!(
                !target.contains(['"', '%', '!', '$', '`']),
                tr("安装目录含有无法安全转义的字符")
            );
            format!("\"{}\"", target.replace('\\', "/"))
        };
        #[cfg(not(windows))]
        let quoted = crate::terminal::quote(target);
        let command = format!("{quoted}{}", marker(tool));
        groups.push(json!({"hooks":[{"type":"command","command":command}]}));
    }
    if groups.is_empty() {
        hooks.remove("SessionStart");
    }
    if hooks.is_empty() {
        data.as_object_mut().unwrap().remove("hooks");
    }
    let mut new = serde_json::to_vec_pretty(&data)?;
    new.push(b'\n');
    Ok(new)
}
fn previous(p: &Path) -> Result<Option<Vec<u8>>> {
    ensure!(!p.is_symlink(), tr("不修改符号链接"));
    if !p.try_exists()? {
        return Ok(None);
    }
    let m = p.metadata()?;
    ensure!(
        m.is_file() && m.len() < 4 * 1024 * 1024,
        tr("配置文件不兼容")
    );
    Ok(Some(fs::read(p)?))
}
fn put(p: &Path, old: Option<&[u8]>, bytes: Option<&[u8]>) -> Result<()> {
    let dir = p.parent().context(tr("目录无效"))?;
    fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    if let Some(v) = bytes {
        tmp.write_all(v)?;
        tmp.as_file().sync_all()?;
    }
    ensure!(
        previous(p)?.as_deref() == old,
        tr("配置已被其他程序更改，请重试")
    );
    if bytes.is_some() {
        tmp.persist(p)?;
    } else {
        fs::remove_file(p)?;
    }
    Ok(())
}
pub fn configure(paths: &Locations, old: [bool; 2], new: [bool; 2], exe: &Path) -> Result<()> {
    let mut edits = Vec::new();
    for (i, tool) in TOOLS.into_iter().enumerate() {
        if old[i] == new[i] {
            continue;
        }
        let p = paths.settings(i);
        let prev = previous(&p)
            .with_context(|| tr_format!("无法读取 {}", "Cannot read {}", p.display()))?;
        if !new[i] && prev.is_none() {
            continue;
        }
        let next =
            updated(prev.as_deref().unwrap_or(b"{}"), new[i], tool, exe).with_context(|| {
                tr_format!(
                    "无法更新 {}，请检查文件格式及安装位置",
                    "Cannot update {}. Check the file format and install location.",
                    p.display()
                )
            })?;
        edits.push((p, prev, next));
    }
    for (i, (p, prev, next)) in edits.iter().enumerate() {
        if let Err(e) = put(p, prev.as_deref(), Some(next)) {
            for (file, before, after) in &edits[..i] {
                put(file, Some(after), before.as_deref())
                    .context(tr("请核对两份工具的 Hook 配置"))?;
            }
            return Err(e)
                .with_context(|| tr_format!("无法保存 {}", "Cannot save {}", p.display()));
        }
    }
    Ok(())
}
