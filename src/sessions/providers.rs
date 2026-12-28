use super::*;
use crate::{i18n::tr, tr_format};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{BufRead, BufReader, Read},
    time::UNIX_EPOCH,
};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum Tool {
    #[default]
    Codex,
    Claude,
    Gemini,
    Antigravity,
}
impl Tool {
    pub const ALL: [Self; 4] = [Self::Codex, Self::Claude, Self::Gemini, Self::Antigravity];
    pub fn label(self) -> &'static str {
        ["Codex", "Claude Code", "Gemini CLI", "Antigravity CLI"][self as usize]
    }
    pub fn command(self) -> &'static str {
        ["codex", "claude", "gemini", "agy"][self as usize]
    }
    pub fn split(id: &str) -> (Self, &str) {
        if let Some((p, id)) = id.split_once('@')
            && let Some(t) = Self::ALL.into_iter().find(|t| t.command() == p)
        {
            return (t, id);
        }
        (Self::Codex, id)
    }
    pub fn key(self, raw: &str) -> Result<String> {
        if self == Self::Codex {
            return thread_id(raw);
        }
        ensure!(!raw.contains("://"), tr("请填写完整会话 ID"));
        let id = thread_id(raw).map_err(|_| {
            anyhow::anyhow!(tr_format!(
                "请输入完整的 {} 会话 UUID",
                "Enter the full {} session UUID",
                self.label()
            ))
        })?;
        Ok(format!("{}@{}", self.command(), id))
    }
    pub fn metadata(self, id: &str, cwd: PathBuf, updated: i64, hook: bool) -> Result<Match> {
        Ok(Match {
            link: Link {
                id: self.key(id)?,
                name: String::new(),
                cwd: Some(cwd.clone()),
            },
            cwd,
            updated,
            hook,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub enabled: [bool; 3],
    pub codex_cli: bool,
    pub claude_desktop: bool,
    pub system_terminal: bool,
    pub new_window: bool,
    pub reuse: bool,
    pub title: bool,
    pub hooks: [bool; 2],
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            enabled: [true; 3],
            codex_cli: false,
            claude_desktop: false,
            system_terminal: !crate::terminal::ghostty_installed(),
            new_window: false,
            reuse: true,
            title: true,
            hooks: [false; 2],
        }
    }
}
impl Preferences {
    pub fn desktop(&self, tool: Tool) -> bool {
        match tool {
            Tool::Codex => !self.codex_cli,
            Tool::Claude => self.claude_desktop,
            _ => false,
        }
    }
}

pub struct Locations {
    pub codex: PathBuf,
    pub claude: PathBuf,
    pub gemini: PathBuf,
    pub data: PathBuf,
}
impl Locations {
    pub fn local() -> Self {
        let home = crate::config::home_dir();
        Self {
            codex: codex_home(),
            claude: std::env::var_os("CLAUDE_CONFIG_DIR")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .unwrap_or_else(|| home.join(".claude")),
            gemini: std::env::var_os("GEMINI_CLI_HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .unwrap_or(home)
                .join(".gemini"),
            data: crate::config::data_dir(),
        }
    }
    pub fn settings(&self, i: usize) -> PathBuf {
        if i == 0 { &self.claude } else { &self.gemini }.join("settings.json")
    }
}
fn files(path: &Path) -> Result<Vec<fs::DirEntry>> {
    if !path.try_exists()? {
        return Ok(vec![]);
    }
    ensure!(!path.is_symlink(), tr("索引目录为符号链接"));
    Ok(fs::read_dir(path)?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .collect())
}
fn changed(e: &fs::DirEntry) -> i64 {
    e.metadata()
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |t| t.as_secs() as i64)
}
// Deserialize only identity fields. Ignore text, titles derived from prompts and responses.
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Header {
    cwd: Option<PathBuf>,
    session_id: String,
    is_sidechain: bool,
    kind: String,
}
fn header(path: &Path, claude: bool) -> Option<Header> {
    let file = fs::File::open(path).ok()?;
    let r = BufReader::new(file.take(256 * 1024));
    if path.extension()?.to_str()? == "json" {
        return serde_json::from_reader(r).ok();
    }
    for line in r.split(b'\n').take(if claude { 32 } else { 1 }).flatten() {
        let Ok(h) = serde_json::from_slice::<Header>(&line) else {
            continue;
        };
        if h.is_sidechain || h.kind == "subagent" {
            return None;
        }
        if (!claude || h.cwd.is_some()) && !h.session_id.is_empty() {
            return Some(h);
        }
    }
    None
}
fn claude(home: &Path, root: &Path, out: &mut Vec<Match>) -> Result<()> {
    let Some(dir) = root.to_str() else {
        return Ok(());
    };
    let encoded = dir
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>();
    for entry in files(&home.join("projects").join(encoded))? {
        let path = entry.path();
        if path.extension().is_some_and(|x| x == "jsonl")
            && let Some(id) = path.file_stem().and_then(|x| x.to_str())
            && let Ok(item) = Tool::Claude.metadata(id, root.to_owned(), changed(&entry), false)
            && let Some(h) = header(&path, true)
            && h.cwd.as_deref() == Some(root)
            && h.session_id == id
        {
            out.push(item)
        }
    }
    Ok(())
}
fn gemini(home: &Path, roots: &BTreeSet<PathBuf>, out: &mut Vec<Match>) -> Result<()> {
    let tmp = home.join("tmp");
    if !tmp.try_exists()? {
        return Ok(());
    }
    let mut dirs = BTreeMap::new();
    for root in roots {
        if let Some(path) = root.to_str() {
            dirs.insert(
                tmp.join(
                    Sha256::digest(path)
                        .iter()
                        .map(|b| format!("{b:02x}"))
                        .collect::<String>(),
                ),
                root.clone(),
            );
        }
    }
    for entry in fs::read_dir(&tmp)?.flatten() {
        if !entry.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let path = entry.path();
        let marker = path.join(".project_root");
        if marker.is_symlink() {
            continue;
        }
        if marker.is_file() && marker.metadata()?.len() < 16384 {
            dirs.remove(&path);
            if let Ok(p) = fs::read_to_string(&marker)
                && let Some(root) = roots.get(Path::new(p.trim_end_matches(['\r', '\n'])))
            {
                dirs.insert(path, root.clone());
            }
        }
    }
    for (dir, root) in dirs {
        if dir.is_symlink() {
            continue;
        }
        for entry in files(&dir.join("chats"))? {
            let path = entry.path();
            if entry.file_name().to_string_lossy().starts_with("session-")
                && matches!(
                    path.extension().and_then(|x| x.to_str()),
                    Some("jsonl" | "json")
                )
                && let Some(h) = header(&path, false)
                && h.kind != "subagent"
                && !h.is_sidechain
                && let Ok(item) =
                    Tool::Gemini.metadata(&h.session_id, root.clone(), changed(&entry), false)
            {
                out.push(item)
            }
        }
    }
    Ok(())
}
pub fn discover_all(
    paths: &Locations,
    prefs: &Preferences,
    roots: &[PathBuf],
) -> (Vec<Match>, Vec<&'static str>) {
    let roots: BTreeSet<_> = roots
        .iter()
        .filter(|p| p.is_absolute())
        .flat_map(|p| {
            [
                p.clone(),
                dunce::canonicalize(p).unwrap_or_else(|_| p.clone()),
            ]
        })
        .collect();
    if roots.is_empty() {
        return (vec![], vec![]);
    }
    let mut errors = vec![];
    let mut out = vec![];
    if prefs.enabled[0] {
        match discover(&paths.codex, &roots.iter().cloned().collect::<Vec<_>>()) {
            Ok(items) => out.extend(items),
            Err(_) => errors.push("Codex"),
        }
    }
    if prefs.enabled[1] {
        for root in &roots {
            if claude(&paths.claude, root, &mut out).is_err() && !errors.contains(&"Claude Code") {
                errors.push("Claude Code")
            }
        }
    }
    if prefs.enabled[2] && gemini(&paths.gemini, &roots, &mut out).is_err() {
        errors.push("Gemini CLI")
    }
    if prefs.hooks.iter().any(|x| *x)
        && crate::hooks::collect(paths, prefs, &roots, &mut out).is_err()
    {
        errors.push("Hook")
    }
    out.sort_by_key(|m| {
        (
            std::cmp::Reverse(m.hook),
            std::cmp::Reverse(m.updated),
            m.link.id.clone(),
        )
    });
    let mut seen = BTreeSet::new();
    out.retain(|m| seen.insert(m.link.id.clone()));
    (out, errors)
}
