use super::view::*;
use super::*;
use grove::delivery::{Check, Mode, check, checklist};

#[derive(Default)]
pub(super) struct Delivery {
    pub show: bool,
    pub rows: Vec<Check>,
    pub mode: Option<Mode>,
    pub running: bool,
    serial: u64,
    cancel: Option<Arc<AtomicBool>>,
}
impl Delivery {
    pub fn reset(&mut self) {
        self.serial = self.serial.wrapping_add(1);
        if let Some(c) = self.cancel.take() {
            c.store(true, Ordering::Relaxed);
        }
        self.running = false;
        self.rows.clear();
        self.mode = None;
    }
}
impl Grove {
    pub(super) fn delivery_action(&mut self, op: &str, cx: &mut Cx) {
        self.maintenance.show = false;
        self.maintenance.reset();
        if self.active_task.is_empty() {
            return;
        }
        match op {
            "task-overview" => {
                self.delivery.show = false;
                self.info_scroll.set_offset(Point::default());
                return;
            }
            "task-delivery" => {
                self.delivery.show = true;
                self.info_scroll.set_offset(Point::default());
                if self.delivery.mode.is_some() {
                    return;
                }
            }
            "copy-check" => {
                if !self.delivery.rows.is_empty() {
                    let source = match self.delivery.mode {
                        Some(Mode::Local) => tr("本地引用"),
                        _ => "origin",
                    };
                    copy(
                        format!(
                            "{source} · {}\n{}",
                            stamp(
                                self.delivery.rows.last().map(|c| c.checked),
                                "%Y-%m-%d %H:%M"
                            ),
                            checklist(&self.delivery.rows)
                        ),
                        cx,
                    );
                    self.toast(tr("已复制交付清单"), cx);
                }
                return;
            }
            _ => {}
        }
        self.delivery.reset();
        let mode = match op {
            "check-origin" => Mode::Remote,
            _ => Mode::Local,
        };
        let token = self.delivery.serial;
        self.delivery.mode = Some(mode);
        self.delivery.running = true;
        let cancel = Arc::new(AtomicBool::new(false));
        self.delivery.cancel = Some(cancel.clone());
        let s = self.prefs.clone();
        let id = self.active_task.clone();
        let target = s
            .task_info
            .get(&id)
            .map(|v| v.target.clone())
            .unwrap_or_default();
        let members = self.members().into_iter().cloned().collect::<Vec<_>>();
        let worker = cx.background_executor().spawn(async move {
            let mut all = vec![];
            for chunk in members.chunks(4) {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                std::thread::scope(|scope| {
                    let jobs = chunk
                        .iter()
                        .map(|t| scope.spawn(|| check(t, &s, &target, mode)))
                        .collect::<Vec<_>>();
                    for job in jobs {
                        if let Ok(c) = job.join() {
                            all.push(c);
                        }
                    }
                });
            }
            all
        });
        cx.spawn(async move |this, cx| {
            let all = worker.await;
            let _ = this.update(cx, |v, cx| {
                if token == v.delivery.serial {
                    v.delivery.running = false;
                    if v.active_task == id {
                        v.delivery.rows = all;
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }
    pub(super) fn delivery_panel(&self, side: Div, cx: &Cx) -> Div {
        let d = &self.delivery;
        let pending = self
            .prefs
            .task_info
            .get(&self.active_task)
            .is_some_and(|task| task.pending_acceptance);
        let s = match d.mode {
            Some(Mode::Remote) => tr("远端核对"),
            Some(Mode::Local) => tr("本地跟踪引用"),
            None => tr("请重新检查"),
        };
        let mut body=col().id("checks").track_scroll(&self.info_scroll).overflow_y_scroll().min_h_0().flex_1()
          .px(self.unit(11.)).gap(self.unit(6.))
          .child(self.checkbox("pending-acceptance", tr("待验收"), pending, cx))
          .child(self.sub(tr("合入目标 · 整个任务")))
          .child(div().flex_none().child(Input::new(&self.task_inputs[3]).id("target-branch").small().cleanable(true)))
          .child(self.hint(tr("留空按各项目迭代/dev、origin 默认分支、main 依次选择。核对只读远端引用，不拉取代码。")))
          .child(row().flex_none().gap(self.unit(4.)).child(self.btn("check-local",tr("本地"),false,cx))
             .child(self.btn("check-origin",tr("核对远端"),false,cx)))
          .child(self.line())
          .child(self.sub(if d.running{tr_format!("{s} · 检查中…", "{s} · Checking…")}else{format!("{s}  {}",stamp(d.rows.last().map(|c|c.checked),"%m-%d %H:%M"))}));
        for c in &d.rows {
            body = body
                .child(
                    col()
                        .flex_none()
                        .gap(self.unit(3.))
                        .py(self.unit(4.))
                        .child(text(&c.repo).font_weight(FontWeight::SEMIBOLD))
                        .child(self.hint(format!("{} → {}", c.branch, c.target)))
                        .child(div().text_size(self.unit(11.7)).child(c.summary())),
                )
                .child(self.line());
        }
        side.child(body).child(self.line()).child(
            div().p(self.unit(9.)).flex_none().child(
                self.btn("copy-check", tr("复制交付清单"), true, cx)
                    .w_full()
                    .justify_center(),
            ),
        )
    }
}
