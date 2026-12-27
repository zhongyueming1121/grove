//! Startup is speculative. Only the complete inventory may retire an old path.
use super::*;
use crate::changes::Changes;
use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

pub enum Progress {
    Inventory(Vec<Tree>),
    Status(PathBuf, Changes),
}

/// UI selection may change after the scan has started. Workers take the next
/// job at dispatch time and never hold this lock while accessing the disk.
#[derive(Clone, Default)]
pub struct Priority(Arc<Mutex<Vec<PathBuf>>>);

impl Priority {
    pub fn promote(&self, paths: Vec<PathBuf>) {
        *self.0.lock().unwrap() = paths;
    }
    fn take(&self) -> Vec<PathBuf> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

fn inspect_fast(path: &Path, settings: &Settings) -> Option<Tree> {
    if !settings.includes(path)
        || !path
            .join(".git")
            .symlink_metadata()
            .is_ok_and(|m| m.is_dir() || m.is_file())
        || dunce::canonicalize(path).ok().as_deref() != Some(path)
    {
        return None;
    }
    let mut tree = inspect(path).ok()?;
    // Determine the opener from top-level descriptors. Deep modules are
    // collected later, even in a directory skipped by this first pass.
    let mut files = Candidates::default();
    if let Ok(entries) = fs::read_dir(path) {
        for e in entries.flatten() {
            if e.file_type().is_ok_and(|f| f.is_file())
                && let Some(file) = e.file_name().to_str()
            {
                files.file(&e.path(), Path::new(""), file, settings);
            }
        }
    }
    files.finish(&mut tree);
    Some(tree)
}

fn grouped(s: &Settings, mut trees: Vec<Tree>) -> Vec<Tree> {
    group_tasks(&mut trees, s);
    crate::discovery::group_projects(&mut trees);
    for t in &mut trees {
        t.checking = true;
    }
    trees
}

fn early(s: &Settings, cancel: &AtomicBool, known: &[Tree], send: &impl Fn(Progress)) -> Vec<Tree> {
    let mut report = Report::default();
    let mut seen = HashSet::new();
    let roots: Vec<_> = s
        .roots
        .iter()
        .filter(|r| {
            !r.paused
                && s.includes(&r.path)
                && dunce::canonicalize(&r.path).as_ref().ok() == Some(&r.path)
        })
        .map(|r| &r.path)
        .collect();
    for path in &roots {
        if cancel.load(Ordering::Relaxed) {
            return vec![];
        }
        if seen.insert((*path).clone())
            && let Some(t) = inspect_fast(path, s)
        {
            report.trees.push(t)
        }
    }
    let mut sent = false;
    if known.is_empty() && !report.trees.is_empty() {
        let mut first = Report {
            trees: report.trees.clone(),
            ..Default::default()
        };
        if s.linked {
            let mut direct = s.clone();
            direct.nested = false;
            add_registered(&mut first, &direct, cancel, None);
        }
        send(Progress::Inventory(grouped(s, first.trees)));
        sent = true;
    }
    // Cached external paths require registration proof again. Never admit
    // them as ordinary roots because they used to appear in the database.
    for old in known.iter().filter(|t| t.via.is_none()) {
        if cancel.load(Ordering::Relaxed) {
            return vec![];
        }
        if seen.insert(old.path.clone())
            && let Some(mut t) = inspect_fast(&old.path, s)
        {
            if same_checkout(&t, old) {
                t.modules.clone_from(&old.modules);
                t.detected.clone_from(&old.detected);
            }
            report.trees.push(t);
        }
    }
    let mut dirs: VecDeque<_> = roots.into_iter().map(|p| (p.clone(), 0)).collect();
    let start = Instant::now();
    // Breadth first, bounded by time and directory count. These limits apply
    // only to the preview, never to the definitive walk.
    'walk: while let Some((dir, depth)) = dirs.pop_front() {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if cancel.load(Ordering::Relaxed) {
                return vec![];
            }
            if seen.len() >= 25_000 || start.elapsed() > Duration::from_millis(550) {
                break 'walk;
            }
            let path = entry.path();
            if entry.file_name() == ".git"
                || excluded(Path::new(&entry.file_name()))
                || !entry.file_type().is_ok_and(|f| f.is_dir())
                || s.excluded_path(&path)
            {
                continue;
            }
            if seen.insert(path.clone())
                && let Some(t) = inspect_fast(&path, s)
            {
                report.trees.push(t);
                if !sent
                    && known.is_empty()
                    && (report.trees.len() >= 12 || start.elapsed() >= Duration::from_millis(90))
                {
                    send(Progress::Inventory(grouped(s, report.trees.clone())));
                    sent = true;
                }
            }
            if depth < 3 {
                dirs.push_back((path, depth + 1));
            }
        }
    }
    if s.linked {
        add_registered(&mut report, s, cancel, None);
    }
    grouped(s, report.trees)
}

fn same_checkout(a: &Tree, b: &Tree) -> bool {
    a.identity == b.identity
        && a.git == b.git
        && a.common == b.common
        && a.branch == b.branch
        && a.sha == b.sha
}

fn collect(
    trees: &[Tree],
    s: &Settings,
    cancel: &AtomicBool,
    priority: &Priority,
    emit: &(impl Fn(Progress) + Sync),
) -> HashMap<PathBuf, Changes> {
    let mut order: Vec<_> = (0..trees.len()).collect();
    order.sort_by_key(|&i| {
        (
            !s.task_stars.contains(&trees[i].task_identity),
            std::cmp::Reverse(trees[i].changed),
        )
    });
    let queue = Mutex::new(VecDeque::from(order));
    let results = Mutex::new(HashMap::new());
    let worker = || {
        while !cancel.load(Ordering::Relaxed) {
            let Some(i) = ({
                let mut jobs = queue.lock().unwrap();
                let paths = priority.take();
                if !paths.is_empty() {
                    let rank: HashMap<_, _> =
                        paths.into_iter().enumerate().map(|(i, p)| (p, i)).collect();
                    jobs.make_contiguous()
                        .sort_by_key(|&i| rank.get(&trees[i].path).copied().unwrap_or(usize::MAX));
                }
                jobs.pop_front()
            }) else {
                break;
            };
            let t = &trees[i];
            let changes = crate::changes::read(t);
            results.lock().unwrap().insert(t.path.clone(), changes);
            emit(Progress::Status(t.path.clone(), changes));
        }
    };
    std::thread::scope(|scope| {
        for _ in 1..trees.len().min(3) {
            scope.spawn(worker);
        }
        worker();
    });
    results.into_inner().unwrap()
}

/// Publish only grouped, actionable batches. Keep the expensive inventory and
/// index reads concurrent. A revision or checkout change invalidates early results.
pub fn progressive(
    s: &Settings,
    cancel: &AtomicBool,
    known: &[Tree],
    priority: &Priority,
    emit: impl Fn(Progress) + Sync,
) -> Report {
    let early = early(s, cancel, known, &emit);
    if cancel.load(Ordering::Relaxed) {
        return Report {
            stopped: true,
            ..Default::default()
        };
    }
    if !early.is_empty() {
        emit(Progress::Inventory(early.clone()));
    }
    let (mut report, changes) = std::thread::scope(|scope| {
        let status = scope.spawn(|| collect(&early, s, cancel, priority, &emit));
        let report = inventory(s, cancel);
        (report, status.join().unwrap())
    });
    let by_path: HashMap<_, _> = early.iter().map(|t| (&t.path, t)).collect();
    let mut remaining = vec![];
    for t in &mut report.trees {
        if let Some(old) = by_path.get(&t.path)
            && same_checkout(t, old)
            // Status depends on whether the main clone is assigned, not on
            // the display group, which can change when a deeper root appears.
            && old.task_key().is_empty() == t.task_key().is_empty()
            && let Some(c) = changes.get(&t.path)
        {
            t.changes = *c;
        } else {
            t.checking = true;
            remaining.push(t.clone());
        }
    }
    if !remaining.is_empty() && !report.stopped && report.errors.is_empty() {
        emit(Progress::Inventory(report.trees.clone()));
    }
    let late = collect(&remaining, s, cancel, priority, &emit);
    for t in report.trees.iter_mut().filter(|t| t.checking) {
        if let Some(c) = late.get(&t.path) {
            t.changes = *c;
            t.checking = false;
        }
    }
    report.stopped |= cancel.load(Ordering::Relaxed);
    report
}
