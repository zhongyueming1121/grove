use crate::{
    config::Settings,
    model::{Tag, Tree, name},
};
use crate::{i18n::tr, tr_format};
use anyhow::{Result, ensure};
use git2::{Repository, RepositoryOpenFlags};
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::UNIX_EPOCH,
};
use walkdir::WalkDir;
mod progressive;
pub use progressive::{Priority, Progress, progressive};

#[cfg(unix)]
fn identity(m: &fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    m.ino() ^ m.dev().rotate_left(32)
}
#[cfg(not(unix))]
fn identity(m: &fs::Metadata) -> u64 {
    m.created()
        .ok()
        .and_then(|v| v.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos() as u64)
        .unwrap_or_default()
}

pub fn inspect(root: &Path) -> Result<Tree> {
    let repo = Repository::open_ext(
        root,
        RepositoryOpenFlags::NO_SEARCH,
        std::iter::empty::<&Path>(),
    )?;
    ensure!(
        !repo.is_bare()
            && repo
                .workdir()
                .is_some_and(|p| dunce::canonicalize(p).as_deref().ok() == Some(root)),
        tr("工作树根目录无效")
    );
    let git = dunce::canonicalize(repo.path())?;
    let meta = fs::metadata(&git)?;
    let common = dunce::canonicalize(repo.commondir())?;
    ensure!(
        common.to_str().is_some() && root.to_str().is_some(),
        tr("路径不是有效的 Unicode 文本")
    );
    let primary = common.parent().unwrap_or(root);
    let project = crate::discovery::project(&common).unwrap_or_default();
    let repo_name = if common.ends_with(".git") {
        name(primary)
    } else {
        name(&common).trim_end_matches(".git").to_string()
    };
    let head = repo.head().ok();
    let commit = head.as_ref().and_then(|h| h.peel_to_commit().ok());
    let branch = match &head {
        Some(h) if h.is_branch() => h.shorthand().unwrap_or_default().to_owned(),
        Some(_) => String::new(),
        None => repo
            .find_reference("HEAD")
            .ok()
            .and_then(|r| {
                r.symbolic_target()
                    .and_then(|s| s.strip_prefix("refs/heads/"))
                    .map(str::to_owned)
            })
            .unwrap_or_default(),
    };
    let mut t = Tree {
        path: root.to_owned(),
        git,
        common,
        detected: "目录".into(),
        repo: repo_name,
        project,
        branch,
        sha: commit
            .as_ref()
            .map(|v| v.id().to_string())
            .unwrap_or_default(),
        changed: commit.as_ref().map(|v| v.time().seconds()),
        created: fs::metadata(root)?
            .created()
            .ok()
            .and_then(|v| v.duration_since(UNIX_EPOCH).ok())
            .map(|v| v.as_secs() as i64),
        main: !repo.is_worktree(),
        identity: identity(&meta),
        ..Default::default()
    };
    ensure!(!t.reference().is_empty(), tr("缺少 HEAD"));
    t.tag = Tag::load(&t.git, &t.reference());
    t.task = t
        .tag
        .valid()
        .map(|l| l.task_id.trim())
        .filter(|id| !id.is_empty())
        .or_else(|| t.branch.strip_prefix("task/"))
        .map(str::to_owned)
        .unwrap_or_default();
    Ok(t)
}
fn task_name(t: &Tree, s: &Settings) -> String {
    let id = &t.task;
    if let Some(v) = s.tasks.get(id) {
        return v.clone();
    }
    if !id.is_empty() && Path::new(id).components().count() == 1 && name(Path::new(id)) == *id {
        for p in t
            .path
            .ancestors()
            .take_while(|p| s.includes(p) || *p == t.path)
        {
            let file = p.join("tasks").join(id).join("task.md");
            if let Ok(path) = dunce::canonicalize(file)
                && path.starts_with(p)
                && path
                    .metadata()
                    .is_ok_and(|m| m.is_file() && m.len() < 1024 * 1024)
                && let Ok(txt) = fs::read_to_string(path)
                && let Some(title) = txt.lines().find_map(|l| l.strip_prefix("# "))
            {
                return title.trim().to_owned();
            }
        }
    }
    id.clone()
}
#[derive(Default)]
struct Candidates {
    roots: BTreeSet<String>,
    custom: BTreeSet<String>,
    modules: BTreeSet<String>,
    web: bool,
    web_package: bool,
    c: bool,
    docs: bool,
}
fn manifest(path: &Path) -> Option<String> {
    use std::io::Read;
    const LIMIT: u64 = 1024 * 1024;
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() > LIMIT {
        return None;
    }
    let mut raw = String::new();
    fs::File::open(path)
        .ok()?
        .take(LIMIT + 1)
        .read_to_string(&mut raw)
        .ok()?;
    (raw.len() <= LIMIT as usize).then_some(raw)
}

impl Candidates {
    fn module(&mut self, id: Option<&str>) {
        if let Some(id) = id.map(str::trim).filter(|s| {
            !s.is_empty()
                && s.len() <= 256
                && !s.contains(['/', '\\', '$'])
                && !s.chars().any(char::is_whitespace)
        }) {
            self.modules.insert(id.into());
        }
    }
    fn file(&mut self, path: &Path, dir: &Path, file: &str, s: &Settings) {
        let root = dir.as_os_str().is_empty();
        let ext = file.rsplit_once('.').map_or("", |(_, v)| v);
        let kind = match file {
            "pom.xml" => {
                if let Some(xml) = manifest(path)
                    && let Ok(doc) = roxmltree::Document::parse(&xml)
                    && doc.root_element().tag_name().name() == "project"
                {
                    // Only the project's own coordinate, never parent/dependency IDs or <module> paths.
                    self.module(
                        doc.root_element()
                            .children()
                            .find(|n| n.tag_name().name() == "artifactId")
                            .and_then(|n| n.text()),
                    );
                }
                Some("Java")
            }
            "build.gradle" | "build.gradle.kts" | "settings.gradle" | "settings.gradle.kts" => {
                Some("Java")
            }
            "go.mod" | "go.work" => Some("Go"),
            "CMakeLists.txt" | "meson.build" | "configure.ac" => Some("C"),
            "Cargo.toml" => {
                if let Some(raw) = manifest(path)
                    && let Ok(doc) = raw.parse::<toml::Table>()
                {
                    self.module(
                        doc.get("package")
                            .and_then(|v| v.get("name"))
                            .and_then(|v| v.as_str()),
                    );
                }
                Some("Rust")
            }
            "pyproject.toml" | "setup.py" => Some("Python"),
            "Chart.yaml" => Some("Helm"),
            "package.json" => {
                if let Some(raw) = manifest(path)
                    && let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw)
                {
                    self.module(value["name"].as_str());
                    if root {
                        self.web_package = true;
                        self.web |= web_dependencies(&value)
                    }
                }
                None
            }
            _ if root
                && (matches!(file, "index.html" | "angular.json" | "svelte.config.js")
                    || file.starts_with("vite.config.")
                    || file.starts_with("next.config.")) =>
            {
                self.web = true;
                None
            }
            _ if root && matches!(ext, "c" | "cc" | "cpp" | "cxx") => {
                self.c = true;
                None
            }
            _ if root && ext == "md" => {
                self.docs = true;
                None
            }
            _ => None,
        };
        if root && let Some(kind) = kind {
            self.roots.insert(kind.into());
        }
        if !root {
            return;
        }
        for (pattern, lang) in &s.rules {
            if (pattern == file || pattern.strip_prefix('.') == Some(ext)) && !lang.is_empty() {
                self.custom.insert(lang.clone());
            }
        }
    }
    fn finish(mut self, t: &mut Tree) {
        t.modules = self.modules.into_iter().collect();
        if self.web && self.web_package {
            self.roots.insert("Web".into());
        }
        t.detected = if self.roots.len() == 1 {
            self.roots.pop_first().unwrap()
        } else if self.custom.len() == 1 {
            self.custom.pop_first().unwrap()
        } else if !self.roots.is_empty() || !self.custom.is_empty() {
            "目录".into()
        } else if self.c {
            "C".into()
        } else if self.docs && t.modules.is_empty() {
            "文档".into()
        } else {
            "目录".into()
        };
    }
}

// Read the primary root and Git backlinks before authorizing external discovery.
fn registrations(common: &Path) -> Result<Vec<(PathBuf, PathBuf)>> {
    let mut out = vec![];
    if common.ends_with(".git")
        && let Some(parent) = common.parent()
    {
        out.push((parent.to_owned(), common.to_owned()))
    }
    let directory = common.join("worktrees");
    if !directory.try_exists()? {
        return Ok(out);
    }
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let admin = entry.path();
        let Some(target) = manifest(&admin.join("gitdir")) else {
            continue;
        };
        // Git can store the backlink relative to the worktree administration directory.
        // Resolve ".." lexically so the later canonical-path check still rejects symlinks.
        let mut dot = PathBuf::new();
        for part in admin.join(target.trim_end()).components() {
            if part == std::path::Component::ParentDir {
                ensure!(dot.pop(), tr("无效的工作树登记"));
            } else {
                dot.push(part);
            }
        }
        if dot.ends_with(".git")
            && let Some(parent) = dot.parent()
        {
            out.push((parent.to_owned(), admin))
        }
    }
    Ok(out)
}

pub fn check_link(t: &Tree, s: &Settings) -> Result<()> {
    ensure!(t.in_scope(s), tr("工作树已退出扫描范围"));
    if s.includes(&t.path) {
        return Ok(());
    }
    if let Some(path) = &t.container {
        ensure!(
            path != &t.path && dunce::canonicalize(path)? == *path,
            tr("关联目录已变化")
        );
        let mut parent = inspect(path)?;
        parent.via.clone_from(&t.via);
        return check_link(&parent, s);
    }
    let via = t
        .via
        .as_ref()
        .filter(|p| s.linked && s.includes(p))
        .ok_or_else(|| anyhow::anyhow!(tr("工作树已退出扫描范围")))?;
    ensure!(
        dunce::canonicalize(via)? == *via && inspect(via)?.common == t.common,
        tr("原扫描位置已变化")
    );
    ensure!(
        registrations(&t.common)?
            .iter()
            .any(|(root, admin)| admin == &t.git
                && dunce::canonicalize(root).ok().as_ref() == Some(&t.path)),
        tr("工作树登记已失效")
    );
    Ok(())
}
fn external_files(t: &mut Tree, s: &Settings) {
    let mut files = Candidates::default();
    if let Ok(entries) = fs::read_dir(&t.path) {
        for e in entries.flatten() {
            if e.file_type().is_ok_and(|k| k.is_file())
                && let Some(file) = e.file_name().to_str()
            {
                files.file(&e.path(), Path::new(""), file, s)
            }
        }
    }
    // Use tracked build manifests only. Do not descend into arbitrary adjacent folders.
    if let Ok(repo) = Repository::open(&t.path)
        && let Ok(index) = repo.index()
    {
        for entry in index.iter() {
            let Ok(raw) = std::str::from_utf8(&entry.path) else {
                continue;
            };
            let rel = Path::new(raw);
            if !matches!(
                rel.file_name().and_then(|v| v.to_str()),
                Some("pom.xml" | "Cargo.toml" | "package.json")
            ) {
                continue;
            }
            let Some(dir) = rel
                .parent()
                .filter(|d| !d.as_os_str().is_empty() && !excluded(d))
            else {
                continue;
            };
            let path = t.path.join(rel);
            if !s.excluded_path(&path)
                && dunce::canonicalize(&path).ok().as_ref() == Some(&path)
                && path.starts_with(&t.path)
            {
                files.file(&path, dir, &name(rel), s);
            }
        }
    }
    files.finish(t)
}
// Only directly discovered repositories can authorize external roots. In particular,
// a checkout found inside an external root cannot extend the search to its peers.
fn add_registered(report: &mut Report, s: &Settings, cancel: &AtomicBool, reuse: Option<&Reuse>) {
    let mut sources = BTreeMap::new();
    let mut seen = HashSet::new();
    for t in &report.trees {
        seen.insert(t.path.clone());
        let source = sources
            .entry(t.common.clone())
            .or_insert_with(|| t.path.clone());
        if t.main {
            source.clone_from(&t.path)
        }
    }
    for (common, via) in sources {
        let entries = match registrations(&common) {
            Ok(v) => v,
            Err(e) => {
                report.errors.push(tr_format!(
                    "无法读取工作树登记 · {} · {e}",
                    "Cannot read worktree registration · {} · {e}",
                    via.display()
                ));
                continue;
            }
        };
        for (path, admin) in entries {
            if cancel.load(Ordering::Relaxed) {
                report.stopped = true;
                return;
            }
            if seen.contains(&path) || s.excluded_path(&path) {
                continue;
            }
            let verified = (|| -> Result<Tree> {
                let root = dunce::canonicalize(&path)?;
                ensure!(root == path, tr("登记指向不同位置"));
                if let Some(old) = reuse.and_then(|r| r.unchanged(&path))
                    && old.git == admin
                    && old.common == common
                    && old.container.is_none()
                    && old.via.as_ref() == Some(&via)
                {
                    return Ok(old.clone());
                }
                let mut t = inspect(&root)?;
                ensure!(t.common == common && t.git == admin, tr("仓库或登记不匹配"));
                t.via = Some(via.clone());
                external_files(&mut t, s);
                Ok(t)
            })();
            match verified {
                Ok(t) => {
                    if seen.insert(t.path.clone()) {
                        report.trees.push(t)
                    }
                }
                Err(e) => report.errors.push(tr_format!(
                    "关联工作树 · {} · {e}",
                    "Linked worktree · {} · {e}",
                    path.display()
                )),
            }
        }
    }
    if !s.nested {
        return;
    }
    let mut anchors: Vec<_> = report
        .trees
        .iter()
        .filter_map(|t| Some((t.path.clone(), t.via.clone()?)))
        .collect();
    anchors.sort();
    for (anchor, via) in anchors {
        if cancel.load(Ordering::Relaxed) {
            report.stopped = true;
            break;
        }
        // Limit discovery to verified worktree directories. Do not follow links,
        // visit siblings, descend into Git internals, or chain more registrations.
        if anchor.parent().is_none() || anchor == crate::config::home_dir() {
            report.errors.push(tr_format!(
                "跳过过大的关联目录 · {}",
                "Skipped large linked folder · {}",
                anchor.display()
            ));
            continue;
        }
        let mut candidates = Vec::new();
        if let Some(r) = reuse
            && r.old.contains_key(&anchor)
            && !r
                .structure
                .iter()
                .any(|p| p.starts_with(&anchor) || anchor.starts_with(p))
        {
            candidates.extend(
                r.old
                    .values()
                    .filter(|t| t.container.as_ref() == Some(&anchor))
                    .map(|t| t.path.clone()),
            );
        } else {
            let entries = WalkDir::new(&anchor)
                .min_depth(1)
                .max_depth(s.nested_depth.clamp(1, 12))
                .follow_links(false)
                .follow_root_links(false)
                .into_iter()
                .filter_entry(|e| {
                    e.file_name() != ".git"
                        && !e.file_type().is_symlink()
                        && (!e.file_type().is_dir()
                            || (!s.excluded_path(e.path())
                                && !s.includes(e.path())
                                && !seen.contains(e.path())))
                });
            let before = report.visited;
            for e in entries {
                if cancel.load(Ordering::Relaxed) {
                    report.stopped = true;
                    return;
                }
                match e {
                    Ok(e) if e.file_type().is_dir() => {
                        report.visited += 1;
                        if report.visited - before > 50_000 {
                            report.errors.push(tr_format!(
                                "关联目录超过 5 万个子目录，请指定更小范围 · {}",
                                "Over 50,000 subfolders. Narrow the scan scope · {}",
                                anchor.display()
                            ));
                            break;
                        }
                        if e.path()
                            .join(".git")
                            .symlink_metadata()
                            .is_ok_and(|m| m.is_file() || m.is_dir())
                        {
                            candidates.push(e.into_path());
                        }
                    }
                    Err(e) => report.errors.push(e.to_string()),
                    _ => (),
                }
            }
        }
        for path in candidates {
            if !seen.insert(path.clone()) {
                continue;
            }
            if let Some(t) = reuse.and_then(|r| r.unchanged(&path))
                && t.container.as_ref() == Some(&anchor)
                && t.via.as_ref() == Some(&via)
            {
                report.trees.push(t.clone());
                continue;
            }
            match inspect(&path) {
                Ok(mut t) => {
                    t.via = Some(via.clone());
                    t.container = Some(anchor.clone());
                    external_files(&mut t, s);
                    report.trees.push(t);
                }
                Err(e) => report.errors.push(tr_format!(
                    "嵌套仓库 · {} · {e}",
                    "Nested repo · {} · {e}",
                    path.display()
                )),
            }
        }
    }
}

fn group_tasks(trees: &mut [Tree], s: &Settings) {
    let mut workspaces = BTreeMap::new();
    for t in trees.iter() {
        workspaces.insert(t.path.clone(), t.repository().to_owned());
    }
    let mut titles = BTreeMap::new();
    let mut names = BTreeMap::<String, BTreeSet<String>>::new();
    let mut ids = BTreeMap::<String, BTreeSet<String>>::new();
    let mut scopes = BTreeMap::<String, BTreeSet<String>>::new();
    for t in trees.iter_mut() {
        crate::discovery::assign_task(t, s);
        t.task_group.clear();
        t.task_identity.clear();
        t.task_title.clear();
        t.record_title.clear();
        t.task_conflict = false;
        let label_name = t
            .tag
            .valid()
            .map(|l| l.task_name.as_str())
            .unwrap_or_default();
        if t.task.is_empty() {
            if !label_name.is_empty() {
                // A name alone describes one worktree. It is never a cross-repository key.
                t.task_group = format!("\0tree:{}", t.id());
                t.task_source = "独立任务".into();
                t.task_title = label_name.to_owned();
                ids.entry(t.task_title.clone())
                    .or_default()
                    .insert(t.task_group.clone());
            }
            continue;
        }
        let owner = |p: &Path| {
            p.ancestors()
                .filter_map(|dir| workspaces.get(dir))
                .last()
                .cloned()
        };
        let base = t.via.as_deref().unwrap_or(&t.path);
        let assigned = s
            .source(base)
            .and_then(|r| r.owner.as_ref())
            .filter(|p| {
                s.roots
                    .iter()
                    .any(|r| !r.extra && !r.paused && r.path == **p)
            })
            .map(|p| {
                workspaces
                    .get(p)
                    .cloned()
                    .unwrap_or_else(|| p.to_string_lossy().into_owned())
            });
        let workspace = assigned
            .or_else(|| {
                owner(&t.path)
                    .filter(|id| {
                        id != t.repository()
                            || s.roots.iter().any(|r| r.path == t.path)
                            || workspaces
                                .range(t.path.clone()..)
                                .nth(1)
                                .is_some_and(|(p, _)| p.starts_with(&t.path))
                    })
                    .or_else(|| {
                        base.ancestors()
                            .skip(1)
                            .filter_map(|p| workspaces.get(p))
                            .last()
                            .cloned()
                    })
                    .or_else(|| {
                        s.roots
                            .iter()
                            .filter(|r| base.starts_with(&r.path))
                            .min_by_key(|r| r.path.components().count())
                            .map(|r| {
                                workspaces
                                    .get(&r.path)
                                    .cloned()
                                    .unwrap_or_else(|| r.path.to_string_lossy().into_owned())
                            })
                    })
            })
            .unwrap_or_default();
        t.task_group = format!("{}\u{1f}{}", workspace, t.task);
        scopes
            .entry(t.task.clone())
            .or_default()
            .insert(t.task_group.clone());
        if !label_name.is_empty() {
            names
                .entry(t.task_group.clone())
                .or_default()
                .insert(label_name.to_owned());
        }
        let title = task_name(t, s);
        if title != t.task {
            titles.entry(t.task_group.clone()).or_insert(title);
        }
    }
    for t in trees.iter_mut().filter(|t| !t.task.is_empty()) {
        t.record_title = titles.get(&t.task_group).cloned().unwrap_or_default();
        let candidates = names.get(&t.task_group);
        t.task_conflict = candidates.is_some_and(|n| n.len() > 1);
        t.task_title = candidates
            .filter(|n| n.len() == 1)
            .and_then(|n| n.first())
            .or_else(|| titles.get(&t.task_group))
            .unwrap_or(&t.task)
            .clone();
        ids.entry(t.task_title.clone())
            .or_default()
            .insert(t.task_group.clone());
    }
    for t in trees.iter_mut().filter(|t| !t.task_key().is_empty()) {
        t.task_identity.clone_from(&t.task_group);
        let keys = &ids[&t.task_title];
        if keys.len() > 1 {
            let idx = keys.iter().position(|k| k == &t.task_group).unwrap() + 1;
            t.task_title.push_str(&format!(" · {idx}"));
        }
        if !t.task.is_empty() && scopes[&t.task].len() == 1 {
            t.task_group.clear()
        }
    }
}

fn web_dependencies(value: &serde_json::Value) -> bool {
    ["dependencies", "devDependencies"].iter().any(|k| {
        value[k].as_object().is_some_and(|obj| {
            [
                "react",
                "vue",
                "vite",
                "@angular/core",
                "next",
                "svelte",
                "nuxt",
                "webpack",
            ]
            .iter()
            .any(|n| obj.contains_key(*n))
        })
    })
}
pub fn excluded(dir: &Path) -> bool {
    dir.iter().any(|c| {
        matches!(
            c.to_str(),
            Some(
                "target"
                    | "dist"
                    | "node_modules"
                    | ".gradle"
                    | ".next"
                    | "vendor"
                    | "build"
                    | "out"
                    | ".venv"
                    | "__pycache__"
            )
        )
    })
}
#[derive(Default, Debug)]
pub struct Report {
    pub trees: Vec<Tree>,
    pub errors: Vec<String>,
    pub stopped: bool,
    pub visited: usize,
}
impl Report {
    pub fn reconcile(&mut self, old: &[Tree], s: &Settings) {
        let scanned = self.trees.len();
        if self.stopped || !self.errors.is_empty() {
            let seen: HashSet<_> = self.trees.iter().map(|t| t.path.clone()).collect();
            for t in old
                .iter()
                .filter(|t| t.in_scope(s) && !seen.contains(&t.path))
            {
                let mut t = t.clone();
                t.unverified = true;
                t.changes = Default::default();
                self.trees.push(t)
            }
        }
        // The background scan already grouped all fresh rows, including task titles.
        if self.trees.len() != scanned {
            group_tasks(&mut self.trees, s);
            crate::discovery::group_projects(&mut self.trees);
        }
    }
}
/// Traverse once, continuing below repository roots and ignored directories.
/// Git metadata and project discovery have separate exclusion policies.
fn walk(
    s: &Settings,
    cancel: &AtomicBool,
    mut roots: Vec<PathBuf>,
    mut found: impl FnMut(&Tree),
) -> Report {
    let mut report = Report::default();
    let mut seen = BTreeSet::new();
    roots.sort();

    for root in roots {
        if s.excluded_path(&root) {
            continue;
        }
        if !root.is_dir() || dunce::canonicalize(&root).ok().as_ref() != Some(&root) {
            report.errors.push(tr_format!(
                "目录不可用 · {}",
                "Folder unavailable · {}",
                root.display()
            ));
            continue;
        }
        if seen.iter().any(|p: &PathBuf| root.starts_with(p)) {
            continue;
        }
        seen.insert(root.clone());
        let mut active: Vec<(usize, Tree, Candidates)> = vec![];
        let finish = |active: &mut Vec<(usize, Tree, Candidates)>, report: &mut Report| {
            if let Some((_, mut t, candidates)) = active.pop() {
                candidates.finish(&mut t);
                report.trees.push(t)
            }
        };
        // Inspect the directory entries once. The old traversal did an extra
        // lstat for a missing .git in every source and build directory.
        let mut stack = vec![(root, 0usize)];
        let mut names = Vec::new();
        'dirs: while let Some((dir, depth)) = stack.pop() {
            if cancel.load(Ordering::Relaxed) {
                report.stopped = true;
                break;
            }
            while active.last().is_some_and(|(d, _, _)| *d >= depth) {
                finish(&mut active, &mut report);
            }
            let entries = match fs::read_dir(&dir) {
                Ok(entries) => entries,
                Err(err) => {
                    report.errors.push(format!("{} · {err}", dir.display()));
                    continue;
                }
            };
            report.visited += 1;
            let previous = stack.len();
            names.clear();
            let mut dot = None;
            for entry in entries {
                if cancel.load(Ordering::Relaxed) {
                    report.stopped = true;
                    break 'dirs;
                }
                let e = match entry {
                    Ok(e) => e,
                    Err(err) => {
                        report.errors.push(format!("{} · {err}", dir.display()));
                        continue;
                    }
                };
                let kind = match e.file_type() {
                    Ok(ty) => ty,
                    Err(err) => {
                        report
                            .errors
                            .push(format!("{} · {err}", e.path().display()));
                        continue;
                    }
                };
                let file = e.file_name();
                if file == ".git" {
                    if kind.is_dir() || kind.is_file() {
                        dot = Some(kind);
                    }
                } else if kind.is_dir() {
                    let path = dir.join(file);
                    if !s.excluded_path(&path) {
                        stack.push((path, depth + 1))
                    }
                } else if kind.is_file() {
                    names.push(file);
                }
            }
            stack[previous..].reverse();
            if let Some(kind) = dot {
                match inspect(&dir) {
                    Ok(mut t) => {
                        crate::discovery::assign_task(&mut t, s);
                        t.task_title = t.task.clone();
                        found(&t);
                        active.push((depth, t, Candidates::default()));
                    }
                    Err(err)
                        if kind.is_dir()
                            || err
                                .downcast_ref::<git2::Error>()
                                .is_some_and(|e| e.code() != git2::ErrorCode::NotFound) =>
                    {
                        report
                            .errors
                            .push(format!("{} · {err}", dir.join(".git").display()));
                    }
                    Err(_) => (),
                }
            }
            if let Some((_, tree, files)) = active.last_mut()
                && let Ok(p) = dir.strip_prefix(&tree.path)
                && !excluded(p)
            {
                for file in names.iter().filter_map(|n| n.to_str()) {
                    if p.as_os_str().is_empty()
                        || matches!(file, "pom.xml" | "package.json" | "Cargo.toml")
                    {
                        files.file(&dir.join(file), p, file, s);
                    }
                }
            }
        }
        if report.stopped {
            break;
        }
        while !active.is_empty() {
            finish(&mut active, &mut report)
        }
    }
    report
}

#[derive(Default)]
struct Reuse {
    old: BTreeMap<PathBuf, Tree>,
    dirty: BTreeSet<PathBuf>,
    structure: BTreeSet<PathBuf>,
}
impl Reuse {
    fn unchanged(&self, path: &Path) -> Option<&Tree> {
        self.old
            .get(path)
            .filter(|t| !self.dirty.contains(path) && !t.unverified && !t.checking)
    }
}

/// Switching to a subset of the last complete scan does not require traversing
/// the workspace again. Recompute task and project groups after removing rows.
pub fn narrowed_inventory(s: &Settings, mut trees: Vec<Tree>) -> Report {
    trees.retain(|t| t.in_scope(s));
    group_tasks(&mut trees, s);
    crate::discovery::group_projects(&mut trees);
    Report {
        trees,
        ..Report::default()
    }
}

pub fn inventory(s: &Settings, cancel: &AtomicBool) -> Report {
    let mut report = walk(
        s,
        cancel,
        s.roots
            .iter()
            .filter(|r| !r.paused)
            .map(|r| r.path.clone())
            .collect(),
        |_| {},
    );
    if s.linked && !report.stopped {
        add_registered(&mut report, s, cancel, None)
    }
    group_tasks(&mut report.trees, s);
    crate::discovery::group_projects(&mut report.trees);
    report
}

pub fn scan(s: &Settings, cancel: &AtomicBool, found: impl FnMut(&Tree)) -> Report {
    let roots = s
        .roots
        .iter()
        .filter(|r| !r.paused)
        .map(|r| r.path.clone())
        .collect();
    let report = walk(s, cancel, roots, found);
    finish(report, s, cancel, None)
}

/// Filesystem events are hints. Re-validate new Git roots, refresh only affected
/// worktrees and reuse the existing manifest index for source-only edits.
pub fn refresh(
    s: &Settings,
    cancel: &AtomicBool,
    old: Vec<Tree>,
    paths: BTreeSet<PathBuf>,
) -> Report {
    let mut reuse = Reuse::default();
    for t in old {
        reuse.old.insert(t.path.clone(), t);
    }
    let mut discover = BTreeSet::new();
    let mut git_roots = BTreeMap::new();
    let mut shared = BTreeMap::<_, Vec<_>>::new();
    for tree in reuse.old.values() {
        git_roots.insert(tree.git.as_path(), &tree.path);
        shared
            .entry(tree.common.as_path())
            .or_default()
            .push(&tree.path);
    }
    for path in paths {
        if s.excluded_path(&path) {
            continue;
        }
        let metadata = path.symlink_metadata().ok();
        let dir = metadata.as_ref().is_some_and(|m| m.is_dir());
        let dot = path
            .ancestors()
            .find(|p| p.file_name().is_some_and(|n| n == ".git"));
        if let Some(git) = dot {
            if let Some(p) = git.parent()
                && (!reuse.old.contains_key(p) || !git.exists() || (path == git && git.is_file()))
            {
                reuse.structure.insert(p.to_owned());
                if s.includes(p) && p.is_dir() && git.exists() {
                    discover.insert(p.to_owned());
                }
            }
        } else if dir || metadata.is_none() {
            reuse.structure.insert(path.clone());
            if dir && s.includes(&path) && !reuse.old.contains_key(&path) {
                discover.insert(path.clone());
            }
        }
        if let Some(p) = path.ancestors().find(|p| reuse.old.contains_key(*p)) {
            reuse.dirty.insert(p.to_owned());
            // Rebuild the affected project's modules when a build descriptor changes.
            // Editing a regular source file only requires refreshing Git status.
            if dot.is_none()
                && !dir
                && s.includes(p)
                && let Some(file) = path.file_name().and_then(|n| n.to_str())
                && let Some(folder) = path.parent().and_then(|parent| parent.strip_prefix(p).ok())
                && !excluded(folder)
            {
                let module_file = matches!(file, "pom.xml" | "Cargo.toml" | "package.json");
                let root_marker = folder.as_os_str().is_empty()
                    && (matches!(
                        file,
                        "go.mod"
                            | "go.work"
                            | "build.gradle"
                            | "settings.gradle"
                            | "build.gradle.kts"
                            | "settings.gradle.kts"
                            | "CMakeLists.txt"
                            | "meson.build"
                            | "configure.ac"
                            | "pyproject.toml"
                            | "setup.py"
                            | "Chart.yaml"
                            | "index.html"
                            | "angular.json"
                            | "svelte.config.js"
                    ) || file.starts_with("vite.config.")
                        || file.starts_with("next.config.")
                        || s.rules
                            .keys()
                            .any(|k| k == file || k.starts_with('.') && file.ends_with(k)));
                if module_file || root_marker {
                    discover.insert(p.to_owned());
                }
            }
        }
        for dir in path.ancestors() {
            if let Some(root) = git_roots.get(dir) {
                reuse.dirty.insert((*root).clone());
            }
            if let Some(roots) = shared.get(dir)
                && path.strip_prefix(dir).is_ok_and(|r| {
                    r.starts_with("refs")
                        || r == Path::new("packed-refs")
                        || r == Path::new("config")
                })
            {
                reuse.dirty.extend(roots.iter().copied().cloned());
            }
        }
        for (root, _) in reuse
            .old
            .range(path.clone()..)
            .take_while(|(p, _)| p.starts_with(&path))
        {
            reuse.dirty.insert(root.clone());
        }
    }
    let mut report = walk(s, cancel, discover.into_iter().collect(), |_| {});
    let discovered: HashSet<_> = report.trees.iter().map(|t| t.path.clone()).collect();
    // A freshly inspected tree has no change summary yet.
    reuse.dirty.extend(discovered.iter().cloned());
    for (path, t) in &reuse.old {
        if t.via.is_some() || discovered.contains(path) || !s.includes(path) {
            continue;
        }
        if cancel.load(Ordering::Relaxed) {
            report.stopped = true;
            break;
        }
        if reuse.unchanged(path).is_some() {
            report.trees.push(t.clone());
            continue;
        }
        if !path.join(".git").try_exists().unwrap_or(true) {
            continue;
        }
        match inspect(path) {
            Ok(mut next) => {
                next.detected.clone_from(&t.detected);
                next.modules.clone_from(&t.modules);
                report.trees.push(next);
            }
            Err(e) => report.errors.push(format!("{} · {e}", path.display())),
        }
    }
    finish(report, s, cancel, Some(&reuse))
}

fn finish(mut report: Report, s: &Settings, cancel: &AtomicBool, reuse: Option<&Reuse>) -> Report {
    if s.linked && !report.stopped {
        add_registered(&mut report, s, cancel, reuse)
    }
    group_tasks(&mut report.trees, s);
    crate::discovery::group_projects(&mut report.trees);
    // Keep status I/O off the UI thread, including the launcher's identity check.
    // Bound simultaneous index reads on large workspaces. Each worker owns a
    // disjoint slice, so completion order never changes the displayed order.
    let collect = |trees: &mut [Tree]| {
        for t in trees {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            if reuse.and_then(|r| r.unchanged(&t.path)).is_none() {
                t.changes = crate::changes::read(t);
            }
        }
    };
    let size = report.trees.len().div_ceil(3).max(8);
    std::thread::scope(|scope| {
        let mut groups = report.trees.chunks_mut(size);
        let first = groups.next().unwrap_or_default();
        for group in groups {
            scope.spawn(move || collect(group));
        }
        collect(first);
    });
    report.stopped |= cancel.load(Ordering::Relaxed);
    report
}
