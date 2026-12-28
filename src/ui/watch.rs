use super::*;
use notify::{PathOp, Watcher};
use std::sync::{Mutex, mpsc};

#[derive(Default)]
struct Pending {
    paths: BTreeSet<PathBuf>,
    overflow: bool,
    warning: Option<String>,
}

pub(super) struct Monitor {
    paths: BTreeSet<PathBuf>,
    sender: mpsc::Sender<BTreeSet<PathBuf>>,
    pending: Arc<Mutex<Pending>>,
    last_full: Instant,
}

impl Monitor {
    pub fn new() -> Self {
        let (sender, worker) = mpsc::channel::<BTreeSet<PathBuf>>();
        let pending = Arc::new(Mutex::new(Pending::default()));
        let queue = pending.clone();
        // Installing recursive watches can block on a slow volume. Keep both
        // installation and teardown away from the window thread.
        std::thread::spawn(move || {
            let mut active = None;
            for mut paths in &worker {
                while let Ok(next) = worker.try_recv() {
                    paths = next;
                }
                if paths.is_empty() {
                    active = None;
                    *queue.lock().unwrap() = Pending::default();
                    continue;
                }
                let events = queue.clone();
                let result =
                    notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                        let mut q = events.lock().unwrap();
                        match event {
                            Ok(e) if !e.need_rescan() => {
                                if e.kind.is_access() || q.overflow {
                                    return;
                                }
                                for p in e.paths {
                                    if p.file_name().is_some_and(|n| {
                                        n.to_string_lossy().starts_with("Grove.sqlite3")
                                            || n == "index.lock"
                                    }) {
                                        continue;
                                    }
                                    if q.paths.len() >= 2048 {
                                        q.overflow = true;
                                        break;
                                    }
                                    q.paths.insert(p);
                                }
                            }
                            _ => q.overflow = true,
                        }
                    });
                let mut watcher = match result {
                    Ok(w) => w,
                    Err(err) => {
                        queue.lock().unwrap().warning = Some(tr_format!(
                            "监听不可用，定期核对 · {err}",
                            "Watcher unavailable. Checking periodically · {err}"
                        ));
                        continue;
                    }
                };
                let ops = paths
                    .into_iter()
                    .filter(|p| p.is_dir())
                    .map(PathOp::watch_recursive)
                    .collect();
                let result = watcher.update_paths(ops);
                queue.lock().unwrap().warning = Some(if result.is_ok() {
                    String::new()
                } else {
                    tr("部分目录无法监听，定期核对").into()
                });
                drop(active.replace(watcher));
            }
        });
        Self {
            paths: BTreeSet::new(),
            sender,
            pending,
            last_full: Instant::now(),
        }
    }
    pub fn configure(&mut self, s: &Settings, trees: &[Tree]) {
        let mut paths = BTreeSet::new();
        if s.automatic {
            for root in s.roots.iter().filter(|r| !r.paused) {
                paths.insert(root.path.clone());
            }
            for t in trees.iter().filter(|t| t.in_scope(s) && !t.unverified) {
                if t.via.is_some() && t.path.parent().is_some() && t.path != home_dir() {
                    paths.insert(t.path.clone());
                }
                paths.insert(t.common.clone());
            }
            let mut compact = BTreeSet::<PathBuf>::new();
            for p in paths {
                if !p.ancestors().skip(1).any(|a| compact.contains(a)) {
                    compact.insert(p);
                }
            }
            paths = compact;
        }
        if paths != self.paths {
            self.paths = paths;
            let _ = self.sender.send(self.paths.clone());
        }
    }
    pub fn full_scan(&mut self) {
        self.last_full = Instant::now();
    }
}

impl Grove {
    pub(super) fn subscribe_updates(cx: &mut Cx) {
        cx.spawn(async move |view, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(900))
                    .await;
                if view.update(cx, |v, cx| v.flush_updates(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
    }
    pub(super) fn flush_updates(&mut self, cx: &mut Cx) {
        if !self.prefs.automatic
            || self.monitor.paths.is_empty()
            || self.scan.is_some()
            || self.panel != Panel::None
            || self.batch.is_some()
            || self.queue_open
            || self.delivery.show
            || self.maintenance.show
        {
            return;
        }
        let mut q = std::mem::take(&mut *self.monitor.pending.lock().unwrap());
        if let Some(warning) = q.warning {
            self.errors.retain(|v| !watch_error(v));
            if !warning.is_empty() {
                self.errors
                    .push(tr_format!("监听 · {warning}", "Watch · {warning}"));
            }
            cx.notify();
        }
        if q.overflow || self.monitor.last_full.elapsed() >= Duration::from_secs(900) {
            self.start_scan(cx);
            return;
        }
        q.paths.retain(|p| !self.prefs.excluded_path(p));
        if !q.paths.is_empty() {
            self.run_scan(Some(q.paths), cx);
        }
    }
}
