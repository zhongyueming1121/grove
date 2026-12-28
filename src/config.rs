use crate::i18n::tr;
use crate::{launcher::CommandSpec, model::Tree, theme::Theme};
use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};
pub type Map<T> = BTreeMap<String, T>;
pub const NESTED_DEPTHS: [usize; 4] = [2, 4, 8, 12];
pub const PHASES: [&str; 4] = ["待开始", "进行中", "等待中", "已完成"];
// SQLite stores stable IDs. Never reuse the former 待验收 ID for 已完成.
const WAITING: usize = 2;
const LEGACY_ACCEPTANCE: usize = 3;
const PHASE_IDS: [usize; PHASES.len()] = [0, 1, WAITING, 4];
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TaskInfo {
    pub phase: usize,
    pub pending_acceptance: bool,
    pub target: String,
    pub next: String,
    pub note: String,
    pub waiting: String,
    pub edited: i64,
    pub last_open: i64,
    pub last_project: String,
}
impl TaskInfo {
    pub fn phase_index(&self) -> usize {
        PHASE_IDS
            .iter()
            .position(|id| *id == self.phase)
            .unwrap_or(0)
    }
    pub fn select_phase(&mut self, index: usize) {
        if let Some(&id) = PHASE_IDS.get(index) {
            self.phase = id;
        }
    }
    pub fn is_waiting(&self) -> bool {
        self.phase == WAITING
    }
    pub fn status(&self) -> &'static str {
        tr(PHASES[self.phase_index()])
    }
    pub(crate) fn search_text(&self) -> String {
        format!(
            "{} {} {} {} {}",
            self.status(),
            if self.pending_acceptance {
                tr("待验收")
            } else {
                ""
            },
            self.note,
            self.next,
            self.waiting
        )
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Root {
    pub path: PathBuf,
    pub alias: String,
    #[serde(default)]
    pub paused: bool,
    #[serde(default)]
    pub extra: bool,
    #[serde(default)]
    pub owner: Option<PathBuf>,
}
impl Root {
    pub fn new(p: impl Into<PathBuf>) -> Self {
        Self {
            path: p.into(),
            alias: String::new(),
            paused: false,
            extra: false,
            owner: None,
        }
    }
}
pub const GROUPS: [&str; 4] = ["按任务分组", "平铺列表", "按仓库分组", "按迭代分组"];
pub const SORTS: [&str; 9] = [
    "迭代",
    "名称",
    "仓库",
    "分支 / 提交",
    "类型",
    "最近提交",
    "创建时间",
    "最近进行",
    "任务名称",
];
pub const LANES: [f32; 6] = [90., 180., 150., 180., 80., 108.];
pub const MIN_WIDTH: [f32; 6] = [57., 98., 72., 86., 49., 84.];
pub const ZOOMS: [u16; 5] = [90, 100, 110, 125, 150];
pub const LANGS: [&str; 9] = [
    "Java", "Go", "C", "Web", "Rust", "Python", "Helm", "文档", "目录",
];
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub language: crate::i18n::Language,
    pub roots: Vec<Root>,
    pub group: usize,
    pub task_view: bool,
    pub task_tab: bool,
    pub shortcuts: bool,
    pub created: bool,
    pub prefix: bool,
    pub linked: bool,
    pub nested: bool,
    pub nested_depth: usize,
    pub automatic: bool,
    pub exclusions: BTreeSet<PathBuf>,
    pub task_rules: Vec<crate::discovery::TaskRule>,
    pub sort: usize,
    pub desc: bool,
    pub widths: [f32; 6],
    pub side: f32,
    pub info: f32,
    pub density: usize,
    pub zoom: u16,
    pub theme: String,
    pub colors: Map<Map<String>>,
    pub themes: Map<Theme>,
    pub task_stars: BTreeSet<String>,
    pub task_info: Map<TaskInfo>,
    pub discover_sessions: bool,
    pub ai: crate::sessions::Preferences,
    pub sessions: Map<crate::sessions::Links>,
    pub history: Map<crate::maintenance::History>,
    pub resume: crate::resume::Resume,
    pub by_iteration: bool,
    pub iteration_tab: bool,
    pub mappings: Map<String>,
    pub repo_apps: Map<String>,
    pub repo_types: Map<String>,
    // Preserve retired tree-specific keys on disk, but never interpret them as repository rules.
    #[serde(flatten)]
    pub legacy: Map<serde_json::Value>,
    pub rules: Map<String>,
    pub commands: Map<CommandSpec>,
    pub tasks: Map<String>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Default::default(),
            roots: vec![],
            group: 0,
            task_view: true,
            task_tab: false,
            shortcuts: true,
            created: false,
            prefix: true,
            linked: true,
            nested: true,
            nested_depth: 4,
            automatic: true,
            exclusions: BTreeSet::new(),
            task_rules: vec![crate::discovery::TaskRule::default()],
            sort: 5,
            desc: true,
            widths: LANES,
            side: 205.,
            info: 304.,
            density: 1,
            zoom: 100,
            theme: "跟随系统".into(),
            colors: Map::new(),
            themes: Map::new(),
            task_stars: BTreeSet::new(),
            task_info: Map::new(),
            discover_sessions: true,
            ai: Default::default(),
            sessions: Map::new(),
            history: Map::new(),
            resume: Default::default(),
            by_iteration: false,
            iteration_tab: false,
            mappings: Map::new(),
            repo_apps: Map::new(),
            repo_types: Map::new(),
            legacy: Map::new(),
            rules: Map::new(),
            commands: Map::new(),
            tasks: Map::new(),
        }
    }
}
impl Settings {
    pub fn normalize(&mut self) {
        self.legacy.remove("hide_main");
        for task in self.task_info.values_mut() {
            if task.phase == LEGACY_ACCEPTANCE {
                task.phase = WAITING;
                task.pending_acceptance = true;
            }
        }
        if !NESTED_DEPTHS.contains(&self.nested_depth) {
            self.nested_depth = 4;
        }
        let owners: BTreeSet<_> = self
            .roots
            .iter()
            .filter(|r| !r.extra)
            .map(|r| r.path.clone())
            .collect();
        for r in &mut self.roots {
            if !r.extra || r.owner.as_ref().is_some_and(|p| !owners.contains(p)) {
                r.owner = None;
            }
        }
        if self.group >= GROUPS.len() {
            self.group = 0
        }
        if self.sort >= SORTS.len() {
            self.sort = 5;
            self.desc = true
        }
        if !ZOOMS.contains(&self.zoom) {
            self.zoom = 100
        }
        self.density = self.density.min(2);
        for (w, min) in self.widths.iter_mut().zip(MIN_WIDTH) {
            *w = w.clamp(min, 4000.)
        }
        self.side = self.side.clamp(148., 440.);
        self.info = self.info.clamp(238., 620.);
    }
    pub fn reset_general(&mut self) {
        self.language = Default::default();
        self.task_view = true;
        self.group = 0;
        self.task_tab = false;
        self.by_iteration = false;
        self.iteration_tab = false;
        self.created = false;
        self.sort = 5;
        self.desc = true;
        self.widths = LANES;
        self.side = 205.;
        self.info = 304.;
    }
    pub fn app<'a>(&'a self, t: &Tree) -> &'a str {
        self.repo_apps
            .get(t.repository())
            .or_else(|| self.repo_apps.get(t.local_key()))
            .map_or_else(|| self.default_app(t.language(self)), String::as_str)
    }
    pub fn default_app(&self, lang: &str) -> &str {
        if let Some(a) = self.mappings.get(lang) {
            return a;
        }
        match lang {
            "Java" => "IntelliJ IDEA",
            "Go" => "GoLand",
            "C" => "CLion",
            "Web" => "WebStorm",
            "Rust" => "RustRover",
            "Python" => "PyCharm",
            "文档" | "Helm" => "Visual Studio Code",
            _ => self
                .mappings
                .get("目录")
                .map(|s| s.as_str())
                .unwrap_or(crate::launcher::FILE_MANAGER),
        }
    }
    pub fn opened(&mut self, t: &Tree, time: i64) {
        if !t.task_identity.is_empty() {
            let task = self.task_info.entry(t.task_identity.clone()).or_default();
            task.last_open = time;
            task.last_project = t.id();
        }
    }
    pub fn change_basis(&mut self, created: bool) {
        self.created = created;
        if [5, 6].contains(&self.sort) {
            self.sort = 5 + created as usize
        }
    }
    pub fn includes(&self, p: &Path) -> bool {
        self.source(p).is_some() && !self.excluded_path(p)
    }
    pub fn source(&self, p: &Path) -> Option<&Root> {
        self.roots
            .iter()
            .filter(|r| !r.paused && p.starts_with(&r.path))
            .max_by_key(|r| r.path.components().count())
    }
    pub fn excluded_path(&self, p: &Path) -> bool {
        self.exclusions.iter().any(|x| p.starts_with(x))
            || self
                .roots
                .iter()
                .any(|r| r.paused && p.starts_with(&r.path))
    }
    pub fn add_extra(&mut self, path: &Path) -> Result<()> {
        let len = self.roots.len();
        self.add_root(path)?;
        anyhow::ensure!(self.roots.len() > len, tr("目录已添加"));
        let mut primary = self.roots[..len].iter().filter(|r| !r.extra && !r.paused);
        let owner = primary
            .next()
            .map(|r| r.path.clone())
            .filter(|_| primary.next().is_none());
        self.roots[len].extra = true;
        self.roots[len].owner = owner;
        Ok(())
    }
    pub fn exclude(&mut self, path: &Path) -> Result<()> {
        let p = dunce::canonicalize(path)?;
        anyhow::ensure!(
            p.is_dir() && p.parent().is_some(),
            tr("请选择要排除的子目录")
        );
        anyhow::ensure!(
            !self.roots.iter().any(|r| r.path.starts_with(&p)),
            tr("不能排除扫描根目录或其上级，请暂停对应目录")
        );
        self.exclusions.insert(p);
        Ok(())
    }
    pub fn add_root(&mut self, path: &Path) -> Result<()> {
        let path = dunce::canonicalize(path)?;
        anyhow::ensure!(path.is_dir(), tr("请选择目录"));
        anyhow::ensure!(
            !self.exclusions.iter().any(|x| path.starts_with(x)),
            tr("此目录已排除，请先取消排除")
        );
        if !self.roots.iter().any(|r| r.path == path) {
            self.roots.push(Root::new(path))
        }
        Ok(())
    }
}
pub fn data_dir() -> PathBuf {
    if let Some(path) = std::env::var_os("GROVE_HOME") {
        return PathBuf::from(path);
    }
    #[cfg(windows)]
    return std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join("AppData/Roaming"))
        .join("Grove");
    #[cfg(not(windows))]
    home_dir().join("Library/Application Support/Grove")
}
pub fn home_dir() -> PathBuf {
    PathBuf::from(
        std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
            .unwrap_or_else(|| panic!("{}", tr("需要用户目录"))),
    )
}
// Keep window geometry independent of the editable settings draft and scan cache.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SavedWindow {
    pub width: f32,
    pub height: f32,
    pub maximized: bool,
}

pub struct Store(Connection);
impl Store {
    pub fn open(dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(dir.join("themes"))?;
        let db = Connection::open(dir.join("Grove.sqlite3"))?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL;
     CREATE TABLE IF NOT EXISTS config (id INTEGER PRIMARY KEY CHECK (id=1),value TEXT NOT NULL);
     CREATE TABLE IF NOT EXISTS main_window (id INTEGER PRIMARY KEY CHECK (id=1),
       width REAL NOT NULL, height REAL NOT NULL, maximized INTEGER NOT NULL);
     CREATE TABLE IF NOT EXISTS tree_cache (path TEXT PRIMARY KEY,value TEXT NOT NULL);",
        )?;
        Ok(Self(db))
    }
    pub fn main_window(&self) -> Result<Option<SavedWindow>> {
        Ok(self
            .0
            .query_row(
                "SELECT width, height, maximized FROM main_window WHERE id=1",
                [],
                |r| {
                    Ok(SavedWindow {
                        width: r.get(0)?,
                        height: r.get(1)?,
                        maximized: r.get(2)?,
                    })
                },
            )
            .optional()?)
    }
    pub fn save_main_window(&self, frame: SavedWindow) -> Result<()> {
        self.0.execute(
            "INSERT OR REPLACE INTO main_window(id,width,height,maximized) VALUES (1,?,?,?)",
            (frame.width, frame.height, frame.maximized),
        )?;
        Ok(())
    }
    pub fn read(&self) -> Result<Settings> {
        let row: Option<String> = self
            .0
            .query_row("SELECT value FROM config WHERE id=1", [], |r| r.get(0))
            .optional()?;
        let mut s: Settings = match row {
            Some(v) => serde_json::from_str(&v).context(tr("设置文件无法读取"))?,
            None => Settings::default(),
        };
        s.normalize();
        Ok(s)
    }
    pub fn save(&self, s: &Settings) -> Result<()> {
        self.0.execute(
            "INSERT OR REPLACE INTO config VALUES(1,?)",
            [serde_json::to_string(s)?],
        )?;
        Ok(())
    }
    pub fn cached(&self, s: &Settings) -> Result<Vec<Tree>> {
        let mut st = self.0.prepare("SELECT value FROM tree_cache")?;
        let mut result = Vec::new();
        for value in st.query_map([], |r| r.get::<_, String>(0))? {
            if let Ok(mut t) = serde_json::from_str::<Tree>(&value?)
                && t.in_scope(s)
            {
                t.unverified = true;
                t.checking = true;
                result.push(t)
            }
        }
        Ok(result)
    }
    pub fn replace(&mut self, trees: &[Tree]) -> Result<()> {
        self.replace_delta(trees, &[])
    }
    /// The previous committed snapshot is available during a successful
    /// incremental update. Unchanged checkouts need no serialization or SQL.
    pub fn replace_delta(&mut self, trees: &[Tree], previous: &[Tree]) -> Result<()> {
        let old: BTreeMap<_, _> = previous.iter().map(|t| (&t.path, t)).collect();
        let tx = self.0.transaction()?;
        // Event-driven scans usually affect one checkout. Keep unchanged rows on disk.
        let mut stale = tx
            .prepare("SELECT path FROM tree_cache")?
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<BTreeSet<_>>>()?;
        {
            let mut q = tx.prepare(
                "INSERT INTO tree_cache(path,value) VALUES(?,?)
                 ON CONFLICT(path) DO UPDATE SET value=excluded.value
                 WHERE tree_cache.value <> excluded.value",
            )?;
            for t in trees {
                let path = t.id();
                stale.remove(&path);
                if old.get(&t.path).is_some_and(|prev| *prev == t) {
                    continue;
                }
                q.execute([path, serde_json::to_string(&t)?])?;
            }
        }
        if !stale.is_empty() {
            let mut remove = tx.prepare("DELETE FROM tree_cache WHERE path=?")?;
            for p in stale {
                remove.execute([p])?;
            }
        }
        tx.commit()?;
        Ok(())
    }
}
