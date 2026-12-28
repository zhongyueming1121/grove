use super::view::*;
use super::*;

impl Grove {
    pub(super) fn task_hints() -> [&'static str; 4] {
        [
            tr("接下来要做什么？"),
            tr("补充说明"),
            tr("等待谁或什么条件？"),
            tr("自动选择目标分支"),
        ]
    }
    pub(super) fn task_fields(w: &mut Window, cx: &mut Cx) -> Vec<Field> {
        Self::task_hints()
            .into_iter()
            .enumerate()
            .map(|(i, hint)| {
                let input = cx.new(|cx| InputState::new(w, cx).placeholder(hint));
                cx.subscribe(&input, move |v, field, e, cx| {
                    if !matches!(e, InputEvent::Change) || v.active_task.is_empty() {
                        return;
                    }
                    let value = field.read(cx).value().to_string();
                    let m = v.prefs.task_info.entry(v.active_task.clone()).or_default();
                    let target = match i {
                        0 => &mut m.next,
                        1 => &mut m.note,
                        3 => &mut m.target,
                        _ => &mut m.waiting,
                    };
                    if *target != value {
                        *target = value;
                        m.edited = Local::now().timestamp();
                        if i == 3 {
                            v.delivery.reset();
                        }
                        v.save();
                        cx.notify();
                    }
                })
                .detach();
                input
            })
            .collect()
    }
    pub(super) fn members(&self) -> Vec<&Tree> {
        let mut rows: Vec<_> = self
            .trees
            .iter()
            .filter(|t| !self.active_task.is_empty() && t.task_identity == self.active_task)
            .collect();
        rows.sort_by(|a, b| member_order(a, b));
        rows
    }
    pub(super) fn select_task(&mut self, id: String, w: &mut Window, cx: &mut Cx) {
        if id.is_empty() {
            return;
        }
        if id != self.active_task {
            self.task_docs.clear();
            self.task_web.clear();
            self.document_stamp = None;
        }
        self.active_task = id;
        self.selection_version = self.selection_version.wrapping_add(1);
        self.promote_visible();
        self.discover_sessions(cx);
        self.maintenance.reset();
        self.maintenance.show = false;
        self.delivery.reset();
        self.delivery.show = false;
        self.info_scroll.set_offset(Point::default());
        if self.layout.right == 0. && self.filter.scope != HISTORY {
            // A newly opened detail pane can cover the second click on a narrow window.
            // Select immediately, but only reveal the pane if no other action follows.
            let identity = self.active_task.clone();
            self.pending_detail = Some(cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(450))
                    .await;
                let _ = this.update(cx, |v, cx| {
                    if v.active_task == identity && v.panel == Panel::None && v.batch.is_none() {
                        v.reveal_task_detail();
                        cx.notify();
                    }
                });
            }));
        } else {
            self.reveal_task_detail();
        }
        let info = self
            .prefs
            .task_info
            .get(&self.active_task)
            .cloned()
            .unwrap_or_default();
        for (field, value) in
            self.task_inputs
                .iter()
                .zip([info.next, info.note, info.waiting, info.target])
        {
            set_input(field, &value, w, cx)
        }
        self.focus.focus(w, cx);
    }
    pub(super) fn load_documents(&mut self, cx: &mut Cx) {
        self.documents_job.take();
        if self.active_task.is_empty() {
            return;
        }
        let task = self.active_task.clone();
        let rows: Vec<Tree> = self
            .members()
            .into_iter()
            .filter(|t| !t.unverified)
            .cloned()
            .collect();
        if rows.is_empty() {
            return;
        }
        let prefs = self.prefs.clone();
        let old = self.document_stamp.clone();
        self.documents_job = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(45))
                .await;
            let (docs, stamp, links) = cx
                .background_executor()
                .spawn(async move {
                    let docs = grove::hub::documents(&rows.iter().collect::<Vec<_>>(), &prefs);
                    let stamp = docs.first().and_then(|p| {
                        let meta = p.symlink_metadata().ok()?;
                        Some((p.clone(), meta.modified().ok()?, meta.len()))
                    });
                    let links = (stamp.is_none() || stamp != old).then(|| {
                        docs.first()
                            .map(|p| grove::resume::links(p))
                            .unwrap_or_default()
                    });
                    (docs, stamp, links)
                })
                .await;
            let _ = this.update(cx, |v, cx| {
                if task != v.active_task {
                    return;
                }
                v.task_docs = docs;
                v.document_stamp = stamp;
                if let Some(links) = links {
                    v.task_web = links;
                }
                cx.notify();
            });
        }));
    }
    fn reveal_task_detail(&mut self) {
        self.show_info = Some(true);
        if self.layout.width < 900. {
            self.show_side = Some(false);
        }
    }
    pub(super) fn task_action(&mut self, op: &str, n: usize, w: &mut Window, cx: &mut Cx) {
        if self.active_task.is_empty() {
            return;
        }
        if op == "task-doc" {
            if let Some(doc) = self.task_docs.get(n)
                && let Err(e) = grove::hub::open_doc(doc)
            {
                self.toast(e.to_string(), cx)
            }
            return;
        }
        let m = self
            .prefs
            .task_info
            .entry(self.active_task.clone())
            .or_default();
        match op {
            "phase" if n < PHASES.len() => m.select_phase(n),
            "pending-acceptance" => m.pending_acceptance = !m.pending_acceptance,
            _ => return,
        }
        m.edited = Local::now().timestamp();
        self.close(w, cx);
        self.save();
        self.rebuild(false);
    }
    pub(super) fn task_inspector(&self, side: Div, cx: &Cx) -> Div {
        let rows = self.members();
        let Some(first) = rows.first() else {
            return self.history_panel(side, cx);
        };
        let info = self
            .prefs
            .task_info
            .get(&self.active_task)
            .cloned()
            .unwrap_or_default();
        let p = self.pal;
        let options = PHASES
            .iter()
            .enumerate()
            .map(|(i, v)| (format!("phase:{i}"), tr(v).to_owned()))
            .collect();
        let versions = rows
            .iter()
            .map(|t| t.iteration(self.prefs.prefix).0)
            .filter(|s| !s.is_empty())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>()
            .join(" · ");
        let favorite = self.prefs.task_stars.contains(&self.active_task);
        let heading = row()
            .h(self.unit(37.))
            .flex_none()
            .px(self.unit(12.))
            .gap(self.unit(6.))
            .child(text(tr("任务详情")).font_weight(FontWeight::SEMIBOLD))
            .child(flex())
            .child(
                self.btn(
                    "detail-favorite",
                    if favorite {
                        tr("取消收藏")
                    } else {
                        tr("收藏")
                    },
                    false,
                    cx,
                )
                .text_color(rgb(p[6]))
                .flex_none(),
            )
            .child(self.btn("task-cleanup", tr("清理…"), false, cx).flex_none());
        let mut side = side.child(heading).child(self.line());
        let tabs = row()
            .flex_none()
            .p(self.unit(6.))
            .gap(self.unit(4.))
            .child(
                self.btn(
                    "task-overview",
                    tr("概览"),
                    !self.delivery.show && !self.maintenance.show,
                    cx,
                )
                .flex_1()
                .justify_center(),
            )
            .child(
                self.btn("task-delivery", tr("交付检查"), self.delivery.show, cx)
                    .flex_1()
                    .justify_center(),
            )
            .child(
                self.btn("maintenance", tr("维护"), self.maintenance.show, cx)
                    .flex_1()
                    .justify_center(),
            );
        side = side.child(tabs);
        if self.maintenance.show {
            return self.maintenance_panel(side, cx);
        }
        if self.delivery.show {
            return self.delivery_panel(side, cx);
        }
        let mut body = col()
            .id("task-summary")
            .track_scroll(&self.info_scroll)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(self.unit(12.))
            .gap(self.unit(6.))
            .child(
                div()
                    .text_size(self.unit(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .flex_none()
                    .child(first.task_title.clone()),
            )
            .child(
                row()
                    .flex_none()
                    .gap(self.unit(6.))
                    .child(
                        self.iteration_link(
                            "edit-task-iteration",
                            if versions.is_empty() {
                                tr("未指定迭代")
                            } else {
                                &versions
                            },
                            p[5],
                            cx,
                        )
                        .flex_1()
                        .min_w_0(),
                    )
                    .child(self.dropdown("phase", options, info.phase_index(), 90., cx)),
            )
            .when(!first.task.is_empty(), |d| {
                d.child(self.muted(&first.task).flex_none())
            })
            .child(self.line());
        let changes = rows.iter().filter(|t| t.changes.has_changes()).count();
        let checking = rows.iter().any(|t| t.checking || t.unverified);
        let status = if checking {
            if self.scan.is_some() {
                tr("正在检查改动…")
            } else {
                tr("待重新扫描")
            }
            .to_owned()
        } else {
            tr_format!(
                "改动 {changes} · 未提交 {}",
                "Changed {changes} · Uncommitted {}",
                rows.iter().filter(|t| t.changes.has_pending()).count()
            )
        };
        let commits = rows
            .iter()
            .filter(|t| t.changes.committed == Some(true))
            .count();
        body = body
            .child(
                row()
                    .flex_none()
                    .child(
                        text(tr_format!("{} 个项目", "{} projects", rows.len()))
                            .font_weight(FontWeight::MEDIUM),
                    )
                    .child(flex())
                    .child(
                        self.muted(status.clone())
                            .id("task-check-status")
                            .aria_label(status)
                            .test_support(),
                    ),
            )
            .child(
                self.muted(tr_format!(
                    "{}最近提交 {}",
                    "{}Last commit {}",
                    if checking {
                        String::new()
                    } else {
                        tr_format!("已提交 {commits} · ", "Committed {commits} · ")
                    },
                    stamp(rows.iter().filter_map(|t| t.changed).max(), "%m-%d %H:%M")
                ))
                .flex_none(),
            );
        body = self.session_summary(body, cx);
        for (i, label) in [(2, tr("等待原因")), (0, tr("下一步")), (1, tr("备注"))] {
            if i == 2 && !info.is_waiting() {
                continue;
            }
            body = body.child(self.sub(label)).child(
                div()
                    .flex_none()
                    .child(Input::new(&self.task_inputs[i]).id(("memo", i)).small()),
            );
        }
        if info.edited > 0 {
            body = body.child(
                self.muted(tr_format!(
                    "上次修改  {}",
                    "Last edited  {}",
                    stamp(Some(info.edited), "%m-%d %H:%M")
                ))
                .flex_none(),
            );
        }
        if !self.task_docs.is_empty() {
            body = body.child(self.sub(tr("任务资料")));
            for (i, path) in self.task_docs.iter().enumerate() {
                body = body.child(
                    self.btn(
                        format!("task-doc:{i}"),
                        if name(path) == "task.md" {
                            tr("任务记录").to_string()
                        } else {
                            name(path)
                        },
                        false,
                        cx,
                    )
                    .text_color(rgb(p[6]))
                    .flex_none(),
                );
            }
        }
        for (i, url) in self.task_web.iter().enumerate() {
            body = body.child(
                self.btn(
                    format!("task-link:{i}"),
                    format!("↗ {}", url.trim_start_matches("https://")),
                    false,
                    cx,
                )
                .text_color(rgb(p[6]))
                .flex_none(),
            );
        }
        body = body.child(self.sub(tr("最近提交")));
        let mut recent = rows.clone();
        recent.sort_by_key(|t| std::cmp::Reverse(t.changed));
        for t in recent.into_iter().filter(|t| t.changed.is_some()).take(5) {
            body = body.child(
                row()
                    .flex_none()
                    .gap(self.unit(8.))
                    .child(self.muted(stamp(t.changed, "%m-%d %H:%M")).flex_none())
                    .child(text(t.repo_label())),
            );
        }
        side.child(body).child(self.line()).child(
            col()
                .flex_none()
                .p(self.unit(8.))
                .gap(self.unit(5.))
                .child(
                    row()
                        .gap(self.unit(3.))
                        .child(
                            self.btn("copy-context", tr("复制上下文"), false, cx)
                                .flex_1()
                                .justify_center(),
                        )
                        .child(
                            self.btn(
                                "open-changed",
                                if checking {
                                    tr("改动检查中").to_owned()
                                } else {
                                    tr_format!("打开改动项 {changes}", "Open changed ({changes})")
                                },
                                false,
                                cx,
                            )
                            .flex_1()
                            .justify_center(),
                        ),
                )
                .child(self.resume_buttons(cx)),
        )
    }
    pub(super) fn resume_task(&mut self, changed_only: bool, cx: &mut Cx) {
        if self.maintenance.show || self.delivery.show {
            self.toast(tr("返回任务概览后继续开发"), cx);
            return;
        }
        if self.queue_open {
            return;
        }
        if (changed_only || self.prefs.resume.changed)
            && self.members().iter().any(|t| t.unverified || t.checking)
        {
            self.toast(tr("改动检查中，请稍后再试"), cx);
            return;
        }
        let s = self.prefs.clone();
        let rows = self.members();
        let Some(&first) = rows.first() else {
            return;
        };
        let mut targets = grove::resume::targets(&rows, &s, changed_only)
            .into_iter()
            .cloned()
            .collect::<Vec<_>>();
        let base = targets.first().unwrap_or(first).clone();
        let mut docs = self.task_docs.first().cloned();
        let mut links = self.task_web.clone();
        let lookup = (docs.is_none() && !changed_only && (s.resume.record || s.resume.links))
            .then(|| rows.into_iter().cloned().collect::<Vec<_>>());
        let id = self.active_task.clone();
        let extra = !changed_only
            && (s.resume.folder || s.resume.record || s.resume.terminal || s.resume.links);
        if targets.is_empty() && !extra {
            self.toast(
                if changed_only {
                    tr("未检测到有改动的项目")
                } else {
                    tr("请先在任务设置中选择恢复内容")
                },
                cx,
            );
            return;
        }
        self.queue_open = true;
        let job = cx.background_executor().spawn(async move {
            let mut errors = vec![];
            targets.retain(|tree| match launcher::launch(tree, &s, s.app(tree)) {
                Ok(_) => true,
                Err(e) => {
                    errors.push(format!("{} · {e}", tree.repo));
                    false
                }
            });
            if extra {
                if let Some(members) = lookup {
                    docs = grove::hub::documents(&members.iter().collect::<Vec<_>>(), &s)
                        .into_iter()
                        .next();
                    links = docs
                        .as_deref()
                        .map(grove::resume::links)
                        .unwrap_or_default();
                }
                errors.extend(grove::resume::extra_actions(
                    &s,
                    docs.as_deref(),
                    &base,
                    &links,
                ));
            }
            (targets, errors)
        });
        cx.spawn(async move |this, cx| {
            let (opened, errors) = job.await;
            let _ = this.update(cx, |v, cx| {
                v.queue_open = false;
                let now = Local::now().timestamp();
                if let Some(t) = opened.first() {
                    v.prefs.opened(t, now);
                }
                if !opened.is_empty() || errors.is_empty() {
                    v.prefs.task_info.entry(id).or_default().last_open = now;
                    if let Some(s) = v.draft.as_mut() {
                        s.task_info.clone_from(&v.prefs.task_info);
                    }
                    v.save();
                    v.rebuild(false);
                }
                let message = if let Some(first) = errors.first() {
                    tr_format!(
                        "已打开 {} 个项目 · {} 项失败 · {first}",
                        "Opened {} projects · {} failed · {first}",
                        opened.len(),
                        errors.len()
                    )
                } else {
                    tr_format!(
                        "已恢复任务 · 打开 {} 个项目",
                        "Task resumed · Opened {} projects",
                        opened.len()
                    )
                };
                v.errors.extend(errors);
                v.toast(message, cx);
            });
        })
        .detach();
    }
}
