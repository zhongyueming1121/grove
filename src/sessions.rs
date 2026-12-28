//! Task-scoped metadata only. Never import prompts, responses or previews.
use crate::i18n::tr;
mod providers;
use anyhow::{Result, bail, ensure};
pub use providers::*;
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    time::Duration,
};

pub fn thread_id(input: &str) -> Result<String> {
    let raw = input.trim();
    let id = raw.strip_prefix("codex://threads/").unwrap_or(raw);
    ensure!(
        id.len() == 36
            && id.bytes().enumerate().all(|(i, c)| match i {
                8 | 13 | 18 | 23 => c == b'-',
                _ => c.is_ascii_hexdigit(),
            }),
        tr("请输入 Codex 会话链接或完整会话 ID")
    );
    Ok(id.to_ascii_lowercase())
}

pub fn deep_link(id: &str) -> Result<String> {
    Ok(format!("codex://threads/{}", thread_id(id)?))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Link {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub cwd: Option<PathBuf>,
}

impl Link {
    pub fn caption(&self) -> String {
        if self.name.is_empty() {
            self.title()
        } else {
            format!("{} · {}", self.tool().label(), self.name)
        }
    }
    pub fn title(&self) -> String {
        if self.name.is_empty() {
            format!(
                "{} · {}",
                self.tool().label(),
                self.uuid().chars().take(8).collect::<String>()
            )
        } else {
            self.name.clone()
        }
    }
    pub fn tool(&self) -> Tool {
        Tool::split(&self.id).0
    }
    pub fn uuid(&self) -> &str {
        Tool::split(&self.id).1
    }
}

#[derive(Clone, Default, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Links {
    // Manual order is stable. The first confirmed link is the primary one.
    pub saved: Vec<Link>,
    pub ignored: BTreeSet<String>,
}

#[derive(Clone, Debug)]
pub struct Match {
    pub link: Link,
    pub cwd: PathBuf,
    pub updated: i64,
    pub hook: bool,
}

impl Links {
    pub fn active(&self, found: &[Match]) -> Vec<Link> {
        // Never choose a winner by recency, even if the other candidates are hidden.
        let hooks = found.iter().filter(|m| m.hook).collect::<Vec<_>>();
        if self.saved.is_empty()
            && let Some(only) = (if hooks.is_empty() && found.len() == 1 {
                found.first()
            } else if hooks.len() == 1 {
                Some(hooks[0])
            } else {
                None
            })
            && !self.ignored.contains(&only.link.id)
        {
            return vec![only.link.clone()];
        }
        self.saved.clone()
    }

    pub fn add(&mut self, raw: &str, name: &str, found: &[Match]) -> Result<()> {
        self.add_at(raw, name, found, None)
    }
    pub fn add_at(
        &mut self,
        raw: &str,
        name: &str,
        found: &[Match],
        root: Option<PathBuf>,
    ) -> Result<()> {
        let (tool, raw) = Tool::split(raw);
        let id = tool.key(raw)?;
        let cwd = root
            .or_else(|| {
                self.saved
                    .iter()
                    .find(|l| l.id == id)
                    .and_then(|l| l.cwd.clone())
            })
            .or_else(|| {
                found
                    .iter()
                    .find(|m| m.link.id == id)
                    .map(|m| m.cwd.clone())
            });
        let name = name.trim();
        ensure!(
            name.chars().count() <= 100 && !name.chars().any(char::is_control),
            tr("会话名称限 100 字且不能换行")
        );
        if name.is_empty()
            && let Some(link) = self.saved.iter_mut().find(|l| l.id == id)
        {
            if cwd.is_some() {
                link.cwd = cwd;
            }
            return Ok(());
        }
        let name = if name.is_empty() {
            found
                .iter()
                .find(|m| m.link.id == id)
                .map(|m| m.link.name.clone())
                .unwrap_or_default()
        } else {
            name.to_owned()
        };
        self.ignored.remove(&id);
        if let Some(link) = self.saved.iter_mut().find(|l| l.id == id) {
            link.name = name;
            if cwd.is_some() {
                link.cwd = cwd;
            }
        } else {
            self.saved.push(Link { id, name, cwd });
        }
        Ok(())
    }

    pub fn primary(&mut self, id: &str) {
        if let Some(i) = self.saved.iter().position(|l| l.id == id) {
            self.saved[..=i].rotate_right(1);
        }
    }

    pub fn unlink(&mut self, id: &str) {
        self.saved.retain(|l| l.id != id);
        self.ignored.insert(id.to_owned());
    }
}

pub fn codex_home() -> PathBuf {
    std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| crate::config::home_dir().join(".codex"))
}

// SQLite compares strings, while Git, Node and Rust may each serialize a
// Windows root differently. Compare exact aliases only, never a path prefix.
#[cfg(windows)]
fn cwd_aliases(path: &Path) -> Vec<String> {
    let win = dunce::simplified(path).to_string_lossy().replace('/', "\\");
    let mut names = vec![win.clone(), win.replace('\\', "/")];
    if let Some(share) = win.strip_prefix(r"\\") {
        names.push(format!(r"\\?\UNC\{share}"));
    } else if let Some((drive, tail)) = win.split_once(':')
        && drive.len() == 1
        && drive.as_bytes()[0].is_ascii_alphabetic()
    {
        names.clear();
        for letter in [drive.to_ascii_uppercase(), drive.to_ascii_lowercase()] {
            let path = format!("{letter}:{tail}");
            names.push(path.replace('\\', "/"));
            names.push(format!(r"\\?\{path}"));
            names.push(path);
        }
    }
    names
}

// Use only the newest local index. Unknown formats degrade to manual association.
pub fn discover(home: &Path, roots: &[PathBuf]) -> Result<Vec<Match>> {
    if roots.is_empty() || !home.try_exists()? {
        return Ok(vec![]);
    }
    let file = std::fs::read_dir(home)?
        .filter_map(|entry| {
            let e = entry.ok()?;
            let name = e.file_name();
            let version = name
                .to_str()?
                .strip_prefix("state_")?
                .strip_suffix(".sqlite")?
                .parse::<u32>()
                .ok()?;
            e.file_type().ok()?.is_file().then(|| (version, e.path()))
        })
        .max_by_key(|(version, _)| *version);
    let Some((_, path)) = file else {
        return Ok(vec![]);
    };
    let db = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    db.busy_timeout(Duration::from_millis(180))?;
    db.execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF;")?;
    let mut schema = db.prepare("SELECT name FROM pragma_table_info('threads')")?;
    let cols = schema
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<BTreeSet<_>>>()?;
    if !["id", "cwd", "updated_at", "archived", "source"]
        .iter()
        .all(|k| cols.contains(*k))
    {
        bail!(tr("无法识别 Codex 会话索引"));
    }
    // The 'title' column can contain the entire first prompt, unlike 'name'.
    let name = if cols.contains("name") {
        "substr(name,1,100)"
    } else {
        "NULL"
    };
    let mut sql = format!(
        "SELECT id,cwd,updated_at,{name} FROM threads
         WHERE archived=0 AND source NOT LIKE '%subagent%'
         AND cwd IN (SELECT value FROM json_each(?1))"
    );
    if cols.contains("attached_thread_parent_id") {
        sql.push_str(" AND attached_thread_parent_id IS NULL");
    }
    sql.push_str(" ORDER BY updated_at DESC, id");
    let mut query = db.prepare(&sql)?;
    let mut paths = BTreeSet::new();
    for root in roots.iter().filter(|r| r.is_absolute()) {
        paths.insert(root.clone());
        if let Ok(real) = dunce::canonicalize(root) {
            paths.insert(real);
        }
    }
    #[cfg(windows)]
    let aliases: std::collections::BTreeMap<_, _> = paths
        .iter()
        .flat_map(|root| {
            cwd_aliases(root)
                .into_iter()
                .map(move |name| (name, dunce::simplified(root)))
        })
        .collect();
    #[cfg(windows)]
    let paths = aliases.keys().collect::<Vec<_>>();
    let mut rows = query.query([serde_json::to_string(&paths)?])?;
    let mut found = vec![];
    while let Some(row) = rows.next()? {
        let Ok(id) = thread_id(row.get_ref(0)?.as_str().unwrap_or("")) else {
            continue;
        };
        let name = row
            .get::<_, Option<String>>(3)?
            .unwrap_or_default()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let raw = row.get::<_, String>(1)?;
        #[cfg(windows)]
        let Some(cwd) = aliases.get(&raw).map(|p| p.to_path_buf()) else {
            continue;
        };
        #[cfg(not(windows))]
        let cwd = PathBuf::from(raw);
        found.push(Match {
            link: Link {
                id,
                name,
                cwd: Some(cwd.clone()),
            },
            cwd,
            hook: false,
            updated: row.get(2)?,
        });
    }
    Ok(found)
}
