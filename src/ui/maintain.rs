use super::view::*;
use super::*;
use gpui_kit::component::tooltip::Tooltip;
use grove::maintenance::{Assessment, assess, remove_selected, size};

struct Outcome {
    task: String,
    repo: String,
    path: String,
    error: Option<String>,
}

#[derive(Default, PartialEq)]
enum Step {
    #[default]
    Choose,
    Confirm,
    Removing,
    Done,
}

#[derive(Default)]
pub(super) struct Maintenance {
    pub show: bool,
    serial: u64,
    rows: Vec<Assessment>,
    selected: BTreeSet<usize>,
    checking: bool,
    cancel: Option<Arc<AtomicBool>>,
    step: Step,
    current: usize,
    task: String,
    title: String,
    total: usize,
    report: Vec<Outcome>,
    batch: bool,
}
impl Maintenance {
    pub fn removing(&self) -> bool {
        self.step == Step::Removing
    }
    pub fn reset(&mut self) {
        if let Some(flag) = self.cancel.take() {
            flag.store(true, Ordering::Relaxed);
        }
        *self = Self {
            serial: self.serial.wrapping_add(1),
            show: self.show,
            ..Default::default()
        };
    }
    fn eligible(&self) -> BTreeSet<usize> {
        self.rows
            .iter()
            .enumerate()
            .filter_map(|(i, a)| a.eligible().then_some(i))
            .collect()
    }
    fn summary(&self) -> String {
        let bytes = self.selected.iter().map(|&i| self.rows[i].bytes).sum();
        tr_format!(
            "已选 {} 棵 · 预计释放 {}",
            "{} selected · Estimated savings {}",
            self.selected.len(),
            size(bytes)
        )
    }
}
impl Grove {
    pub(super) fn maintain(&mut self, remote: bool, w: &mut Window, cx: &mut Cx) {
        if self.scan.is_some() {
            self.toast(tr("扫描完成后可检查工作树"), cx);
            return;
        }
        let members = if let Some(b) = &self.batch {
            b.indices().map(|i| self.trees[i].clone()).collect()
        } else {
            self.members().into_iter().cloned().collect::<Vec<_>>()
        };
        let Some(first) = members.first() else { return };
        let keep_unchecked: BTreeSet<_> = self
            .maintenance
            .rows
            .iter()
            .enumerate()
            .filter(|(i, a)| {
                self.panel == Panel::Cleanup
                    && a.eligible()
                    && !self.maintenance.selected.contains(i)
            })
            .map(|(_, a)| a.path.clone())
            .collect();
        self.maintenance.reset();
        if remote {
            self.show(Panel::Cleanup, w, cx);
        } else {
            self.delivery.show = false;
            self.maintenance.show = true;
            self.info_scroll.set_offset(Point::default());
        }
        let m = &mut self.maintenance;
        m.batch = self.batch.is_some();
        m.title = if let Some(b) = &self.batch {
            if b.tasks {
                tr_format!(
                    "批量删除 · {} 个任务",
                    "Bulk delete · {} tasks",
                    b.picked.len()
                )
            } else {
                tr("批量删除工作树").to_owned()
            }
        } else {
            first.task_title.clone()
        };
        m.task.clone_from(&self.active_task);
        m.total = members.len();
        let token = m.serial;
        let cancel = Arc::new(AtomicBool::new(false));
        m.cancel = Some(cancel.clone());
        m.checking = true;
        let s = self.prefs.clone();
        let (tx, mut rx) = futures::channel::mpsc::unbounded();
        let job = cx.background_executor().spawn(async move {
            // Bound parallel origin checks. Keep member order stable regardless of latency.
            let next = std::sync::atomic::AtomicUsize::new(0);
            std::thread::scope(|scope| {
                for _ in 0..members.len().min(4) {
                    scope.spawn(|| {
                        while !cancel.load(Ordering::Relaxed) {
                            let i = next.fetch_add(1, Ordering::Relaxed);
                            let Some(t) = members.get(i) else { break };
                            let target = s
                                .task_info
                                .get(&t.task_identity)
                                .map_or("", |m| m.target.as_str());
                            let result = assess(t, &s, target, remote);
                            if tx.unbounded_send((i, result)).is_err() {
                                break;
                            }
                        }
                    });
                }
            });
        });
        cx.spawn(async move |this, cx| {
            let mut rows = vec![];
            while let Some(item) = rx.next().await {
                rows.push(item);
                let _ = this.update(cx, |v, cx| {
                    if v.maintenance.serial == token {
                        v.maintenance.total -= 1;
                        cx.notify();
                    }
                });
            }
            job.await;
            rows.sort_by_key(|(i, _)| *i);
            let _ = this.update(cx, |v, cx| {
                let m = &mut v.maintenance;
                if token == m.serial && m.task == v.active_task {
                    m.checking = false;
                    m.rows = rows.into_iter().map(|(_, a)| a).collect();
                    m.total = m.rows.len();
                    m.selected = m.eligible();
                    m.selected
                        .retain(|&i| !keep_unchecked.contains(&m.rows[i].path));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn cleanup_action(&mut self, op: &str, i: usize, w: &mut Window, cx: &mut Cx) {
        let m = &mut self.maintenance;
        if m.step == Step::Removing {
            if op == "cleanup-stop"
                && let Some(flag) = &m.cancel
            {
                flag.store(true, Ordering::Relaxed);
            }
            return;
        }
        match op {
            "cancel" | "escape" | "cleanup-close" | "close-window" | "quit" => {
                m.reset();
                m.show = false;
                self.close(w, cx);
            }
            "cleanup-recheck"
                if self.scan.is_none()
                    && (self.batch.is_some() || !self.active_task.is_empty()) =>
            {
                self.maintain(true, w, cx)
            }
            "cleanup-reveal" if m.step == Step::Choose && i < m.rows.len() => {
                let t = &m.rows[i].tree;
                if let Err(e) =
                    launcher::validate(t, &self.prefs).and_then(|path| launcher::reveal(&path))
                {
                    self.toast(e.to_string(), cx);
                }
            }
            "cleanup-back" if m.step == Step::Confirm => {
                m.step = Step::Choose;
                self.sheet_scroll.set_offset(Point::default());
            }
            "cleanup-item"
                if m.step == Step::Choose && m.rows.get(i).is_some_and(Assessment::eligible) =>
            {
                if !m.selected.insert(i) {
                    m.selected.remove(&i);
                }
            }
            "cleanup-all" if m.step == Step::Choose => {
                let eligible = m.eligible();
                if m.selected == eligible {
                    m.selected.clear();
                } else {
                    m.selected = eligible;
                }
            }
            "cleanup-review" if m.step == Step::Choose && !m.selected.is_empty() && !m.checking => {
                m.step = Step::Confirm;
                self.sheet_scroll.set_offset(Point::default());
            }
            "cleanup-confirm"
                if m.step == Step::Confirm
                    && !m.selected.is_empty()
                    && self.scan.is_none()
                    && m.task == self.active_task =>
            {
                m.step = Step::Removing;
                m.current = 1;
                let cancel = Arc::new(AtomicBool::new(false));
                m.cancel = Some(cancel.clone());
                let (tx, mut rx) = futures::channel::mpsc::unbounded();
                self.sheet_scroll.set_offset(Point::default());
                let s = self.prefs.clone();
                let selected = m
                    .selected
                    .iter()
                    .map(|&i| m.rows[i].clone())
                    .collect::<Vec<_>>();
                let job = cx.background_executor().spawn(async move {
                    let results = remove_selected(&selected, &s, |i| {
                        !cancel.load(Ordering::Relaxed) && tx.unbounded_send(i + 1).is_ok()
                    });
                    selected
                        .into_iter()
                        .zip(results)
                        .map(|(a, r)| Outcome {
                            repo: a.tree.repo_label().to_owned(),
                            path: a.tree.id(),
                            task: a.tree.task_identity,
                            error: r.err().map(|err| err.to_string()),
                        })
                        .collect::<Vec<_>>()
                });
                cx.spawn(async move |this, cx| {
                    while let Some(position) = rx.next().await {
                        if this
                            .update(cx, |v, cx| {
                                v.maintenance.current = position;
                                cx.notify();
                            })
                            .is_err()
                        {
                            return;
                        }
                    }
                    let report = job.await;
                    let _ = this.update(cx, |v, cx| {
                        let m = &v.maintenance;
                        let title = m.title.clone();
                        let total = m.total;
                        let batch = m.batch;
                        for item in &report {
                            if item.error.is_none()
                                && let Some(h) = v.prefs.history.get_mut(&item.task)
                            {
                                h.removed.insert(item.path.clone());
                            }
                        }
                        v.save();
                        v.start_scan(cx);
                        let m = &mut v.maintenance;
                        m.show = false;
                        m.title = title;
                        m.batch = batch;
                        m.total = total;
                        m.step = Step::Done;
                        m.report = report;
                        cx.notify();
                    });
                })
                .detach();
            }
            _ => {}
        }
    }

    pub(super) fn maintenance_panel(&self, side: Div, cx: &Cx) -> Div {
        let m = &self.maintenance;
        let mut body = col()
            .id("maintenance-panel")
            .track_scroll(&self.info_scroll)
            .overflow_y_scroll()
            .min_h_0()
            .flex_1()
            .p(self.unit(11.))
            .gap(self.unit(6.));
        let total = m.rows.iter().map(|r| r.bytes).sum();
        body = body
            .child(self.sub(if m.checking {
                tr("正在统计…").into()
            } else {
                tr_format!("文件大小合计  {}", "Total file size  {}", size(total))
            }))
            .child(self.hint(tr(
                "按文件大小估算，排除 Git 管理目录与嵌套仓库。清理前会只读核对 origin。",
            )))
            .child(
                row()
                    .flex_none()
                    .gap(self.unit(4.))
                    .child(self.btn("disk", tr("重新统计"), false, cx))
                    .child(self.btn("audit-clean", tr("清理工作树…"), false, cx)),
            );
        for a in &m.rows {
            body = body
                .child(self.line())
                .child(
                    row()
                        .flex_none()
                        .child(text(a.tree.repo_label()).font_weight(FontWeight::SEMIBOLD))
                        .child(flex())
                        .child(self.muted(size(a.bytes)).flex_none()),
                )
                .child(self.hint(display(&a.path)));
        }
        side.child(body)
    }

    pub(super) fn cleanup_page(&self, mut page: Div, cx: &Cx) -> Div {
        let m = &self.maintenance;
        let p = self.pal;
        page = page.child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .child(m.title.clone()),
        );
        if m.checking {
            return page.child(self.hint(tr_format!(
                "正在检查本地文件并只读核对 origin，还剩 {} 棵…",
                "Checking files and reading origin. {} left…",
                m.total
            )));
        }
        if m.step == Step::Done {
            let succeeded = m.report.iter().filter(|r| r.error.is_none()).count();
            let message = tr_format!(
                "已清理 {succeeded} 棵 · 未移除 {} 棵 · 未选择 {} 棵",
                "Removed {succeeded} · Kept {} · Not selected {}",
                m.report.len() - succeeded,
                m.total - m.report.len()
            );
            page = page.child(
                self.hint(&message)
                    .id("cleanup-result")
                    .aria_label(message)
                    .test_support(),
            );
            for Outcome {
                repo, path, error, ..
            } in &m.report
            {
                page = page
                    .child(self.line())
                    .child(row().child(text(repo)).child(flex()).child(self.muted(
                        if error.is_some() {
                            tr("未移除")
                        } else {
                            tr("已清理")
                        },
                    )))
                    .child(self.hint(path).my_0());
                if let Some(error) = error {
                    page = page.child(self.hint(error).my_0().text_color(rgb(p[6])));
                }
            }
            return page;
        }
        let choosing = m.step == Step::Choose;
        if choosing {
            let count = m.eligible().len();
            let total = m.rows.iter().map(|a| a.bytes).sum();
            page = page
                .child(self.muted(tr_format!(
                    "{} 棵工作树 · 合计 {}{}",
                    "{} worktrees · Total {}{}",
                    m.total,
                    size(total),
                    if self.batch.as_ref().is_some_and(|b| !b.tasks) {
                        ""
                    } else {
                        tr(" · 包含所选任务中筛选隐藏的项目")
                    }
                )))
                .child(
                    row()
                        .gap(self.unit(8.))
                        .child(text(tr_format!(
                            "可清理 {count} 棵 · 受保护 {} 棵",
                            "Eligible {count} · Protected {}",
                            m.total - count
                        )))
                        .child(flex())
                        .when(count > 0, |d| {
                            d.child(
                                self.btn(
                                    "cleanup-all",
                                    if count == m.selected.len() {
                                        tr("取消全选")
                                    } else {
                                        tr("全选可清理项")
                                    },
                                    false,
                                    cx,
                                )
                                .text_color(rgb(p[5])),
                            )
                        })
                        .child(self.btn("cleanup-recheck", tr("重新检查"), false, cx)),
                );
        } else {
            let title = if m.removing() {
                tr_format!(
                    "正在逐棵复查并移除 · {} / {}",
                    "Rechecking and removing · {} / {}",
                    m.current,
                    m.selected.len()
                )
            } else {
                tr_format!(
                    "确认永久移除以下 {} 棵工作树？",
                    "Permanently remove these {} worktrees?",
                    m.selected.len()
                )
            };
            page = page.child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                .child(self.hint(tr("将删除列出的目录和各自的 worktree-label.json，无法从 Grove 恢复。保留本地分支、主仓、远端和任务记录。复查未通过的工作树将跳过。")));
        }
        for (i, a) in m.rows.iter().enumerate() {
            if !choosing && !m.selected.contains(&i) {
                continue;
            }
            let mut head = row().gap(self.unit(6.)).min_w_0();
            if choosing && a.eligible() {
                head = head.child(self.checkbox(
                    format!("cleanup-item:{i}"),
                    "",
                    m.selected.contains(&i),
                    cx,
                ));
            } else if choosing {
                head = head.child(icon("lock", p[3], self.layout.z));
            }
            let status = if !a.eligible() {
                tr("保留").into()
            } else if a.tree.branch.is_empty() {
                tr("分离 HEAD · 已核实提交").into()
            } else if a.tree.changes.committed == Some(false) {
                tr("本次未提交代码").into()
            } else {
                tr("已合入").to_owned()
            };
            head = head
                .child(
                    text(a.tree.repo_label())
                        .flex_1()
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .child(
                    self.muted(status)
                        .flex_none()
                        .text_color(rgb(if a.eligible() { p[5] } else { p[3] })),
                )
                .child(
                    self.muted(size(a.bytes))
                        .w(self.unit(76.))
                        .text_right()
                        .flex_none(),
                );
            let revision = if a.tree.branch.is_empty() {
                a.tree.short().to_string()
            } else {
                format!("{} · {}", a.tree.revision(), a.tree.short())
            };
            let task = if m.batch && !a.tree.task_title.is_empty() {
                format!("{} · ", a.tree.task_title)
            } else {
                String::new()
            };
            let mut item = col()
                .flex_none()
                .gap(self.unit(2.))
                .child(head)
                .child(self.muted(format!("{task}{revision}  →  origin/{}", a.target)));
            if !a.eligible() {
                item = item.child(
                    div()
                        .text_size(self.unit(12.))
                        .text_color(rgb(p[6]))
                        .child(a.reasons.join(" · ")),
                );
            }
            let path = a.tree.id();
            let short = self
                .prefs
                .source(&a.path)
                .and_then(|r| a.path.strip_prefix(&r.path).ok())
                .filter(|p| !p.as_os_str().is_empty())
                .map(|v| format!("…/{}", display(v)))
                .unwrap_or_else(|| path.clone());
            let label = if choosing {
                self.muted(short)
            } else {
                self.hint(&path).my_0()
            };
            let line = label
                .id(SharedString::from(format!("cleanup-path:{i}")))
                .aria_label(path.clone())
                .tooltip(move |w, cx| Tooltip::new(path.clone()).build(w, cx))
                .test_support();
            item = if choosing && !a.eligible() {
                item.child(row().child(line).child(flex()).child(self.sym(
                    &format!("cleanup-reveal:{i}"),
                    "folder-open",
                    tr(launcher::REVEAL),
                    cx,
                )))
            } else {
                item.child(line)
            };
            page = page.child(self.line()).child(item);
        }
        if choosing {
            page = page.child(
                self.hint(tr(
                    "只读核对 origin，目标分支可在「交付检查」中调整。预计释放量按文件大小估算。",
                ))
                .mb_0(),
            );
        }
        page
    }

    pub(super) fn cleanup_footer(&self, cx: &Cx) -> Div {
        let m = &self.maintenance;
        let mut footer = row()
            .flex_none()
            .h(self.unit(46.))
            .px(self.unit(14.))
            .gap(self.unit(8.))
            .bg(rgb(self.pal[0]));
        if m.step == Step::Done {
            footer = footer.child(self.muted(tr("本地分支和任务记录已保留")).flex_1());
            if !m.batch && self.scan.is_none() && !self.active_task.is_empty() {
                footer = footer.child(self.btn("cleanup-recheck", tr("重新检查"), false, cx));
            }
            return footer.child(self.btn("cleanup-close", tr("完成"), true, cx));
        }
        if m.checking {
            return footer
                .child(flex())
                .child(self.btn("cleanup-close", tr("取消"), false, cx));
        }
        let summary = m.summary();
        footer = footer.child(
            self.muted(&summary)
                .flex_1()
                .id("cleanup-status")
                .aria_label(summary)
                .test_support(),
        );
        match m.step {
            Step::Choose => footer
                .child(self.btn("cleanup-close", tr("取消"), false, cx))
                .when(!m.selected.is_empty(), |d| {
                    d.child(
                        self.btn("cleanup-review", tr("移除所选…"), true, cx)
                            .px(self.unit(13.)),
                    )
                }),
            Step::Confirm => footer
                .child(
                    self.btn(
                        "cleanup-confirm",
                        tr_format!("确认移除 {} 棵", "Remove {} now", m.selected.len()),
                        true,
                        cx,
                    )
                    .bg(rgb(0xb73530))
                    .text_color(rgb(0xffffff))
                    .px(self.unit(12.)),
                )
                .child(self.btn("cleanup-back", tr("返回修改"), false, cx))
                .child(self.btn("cleanup-close", tr("取消"), false, cx)),
            Step::Removing if m.cancel.as_ref().is_some_and(|f| f.load(Ordering::Relaxed)) => {
                footer.child(self.muted(tr("当前项完成后停止")))
            }
            Step::Removing if m.current < m.selected.len() => {
                footer.child(self.btn("cleanup-stop", tr("停止后续清理"), false, cx))
            }
            Step::Removing => footer.child(self.muted(tr("正在清理，请稍候…"))),
            Step::Done => unreachable!(),
        }
    }
    pub(super) fn history_panel(&self, side: Div, cx: &Cx) -> Div {
        let Some(h) = self.prefs.history.get(&self.active_task) else {
            return side;
        };
        let m = self
            .prefs
            .task_info
            .get(&self.active_task)
            .cloned()
            .unwrap_or_default();
        let mut body=col().id("history-panel").track_scroll(&self.info_scroll).overflow_y_scroll().flex_1().min_h_0().p(self.unit(12.)).gap(self.unit(5.))
          .child(self.sub(tr("历史任务")))
          .child(div().font_weight(FontWeight::SEMIBOLD).child(h.title.clone()))
          .child(self.hint(m.status()))
          .child(self.hint(tr("本次扫描未找到任务工作树。以下是历史记录，无法恢复文件。重新识别到同一任务后将自动沿用备注和状态。")));
        body = self.session_summary(body, cx);
        for (i, title) in [(0, tr("下一步")), (1, tr("备注")), (2, tr("等待原因"))] {
            if i == 2 && m.waiting.is_empty() {
                continue;
            }
            body = body.child(self.sub(title)).child(
                div()
                    .flex_none()
                    .child(Input::new(&self.task_inputs[i]).id(("memo", i)).small()),
            );
        }
        body = body.child(self.sub(tr("上次检出的项目")));
        for (path, title) in &h.members {
            body = body
                .child(self.line())
                .child(self.hint(if h.removed.contains(path) {
                    tr_format!("{title} · 已清理", "{title} · Removed")
                } else {
                    title.clone()
                }))
                .child(self.hint(path));
        }
        side.child(body)
    }
}
