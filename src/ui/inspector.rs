use super::view::*;
use super::*;
use gpui_kit::component::tooltip::Tooltip;

impl Grove {
    fn section(&self, title: &str, count: usize, id: &str, action: &str, cx: &Cx) -> Div {
        let p = self.pal;
        row()
            .flex_none()
            .h(self.unit(30.))
            .px(self.unit(12.))
            .gap(self.unit(6.))
            .border_y_1()
            .border_color(rgb(p[4]))
            .bg(rgb(p[0]).opacity(0.42))
            .child(text(title).font_weight(FontWeight::SEMIBOLD))
            .child(self.muted(count.to_string()))
            .child(flex())
            .child(
                self.btn(id, action, false, cx)
                    .px(self.unit(2.))
                    .text_color(rgb(p[3]))
                    .text_size(self.unit(11.))
                    .when(self.task_origin.is_none(), |d| {
                        d.child(icon("chevron-right", p[3], self.layout.z * 0.9))
                    }),
            )
    }
    fn meta(&self, k: &str, value: &str, element: impl IntoElement) -> Div {
        row()
            .items_start()
            .flex_none()
            .px(self.unit(14.))
            .mb(self.unit(7.))
            .child(
                self.muted(k)
                    .w(self.unit(if i18n::english() { 78. } else { 39. }))
                    .flex_none(),
            )
            .child(
                flex()
                    .id(SharedString::from(format!("detail-{k}")))
                    .aria_label(value.to_owned())
                    .child(element)
                    .test_support(),
            )
    }
    fn metadata(&self, t: &Tree, cx: &Cx) -> Div {
        let p = self.pal;
        let (it, source) = t.iteration(self.cfg().prefix);
        let tone = if it.is_empty() {
            p[3]
        } else {
            p[9 + it.bytes().map(usize::from).sum::<usize>() % 3]
        };
        let it = if it.is_empty() { "—" } else { it };
        let mono = if cfg!(windows) { "Consolas" } else { "Menlo" };
        let pair = |a: &str, b: &str, color| {
            row()
                .flex_wrap()
                .gap(self.unit(7.))
                .child(text(a).font_family(mono).text_color(rgb(color)))
                .child(self.muted(b))
        };
        let branch = if t.branch.is_empty() {
            tr("分离 HEAD")
        } else {
            &t.branch
        };
        let created = stamp(t.created, "%Y-%m-%d %H:%M");
        let path = display(&t.path);
        let changes = if (t.unverified || t.checking) && self.scan.is_some() {
            tr("检查中…").to_owned()
        } else if t.unverified {
            tr("待重新扫描").to_owned()
        } else {
            t.changes.detail()
        };
        let link = |id: &str, label: &str| {
            self.btn(id.to_owned(), label.to_owned(), false, cx)
                .text_color(rgb(p[5]))
                .px_0()
                .h(self.unit(18.))
                .min_w_0()
        };
        let mut meta = col()
            .flex_none()
            .mb(self.unit(5.))
            .text_size(self.unit(11.8))
            .child(self.meta(
                tr("仓库"),
                t.repo_label(),
                div().child(t.repo_label().to_owned()),
            ))
            .child(self.meta(
                tr("迭代"),
                &format!("{it}  ·  {source}"),
                row().flex_wrap().gap(self.unit(6.))
                    .child(self.iteration_link("edit-tree-iteration", if it == "—" { tr("未指定") } else { it }, tone, cx))
                    .when(it != "—",|d|d.child(self.muted(source))),
            ))
            .child(
                self.meta(
                    tr("分支"),
                    branch,
                    row()
                        .items_start()
                        .gap(self.unit(5.))
                        .text_color(rgb(p[5]))
                        .child(
                            icon(
                                if t.branch.is_empty() {
                                    "git-commit-horizontal"
                                } else {
                                    "git-branch"
                                },
                                p[5],
                                self.layout.z,
                            )
                            .mt(self.unit(2.)),
                        )
                        .child(flex().child(branch.to_owned())),
                ),
            )
            .child(self.meta(
                tr("创建"),
                &created,
                pair(
                    &created,
                    if t.created.is_some() {
                        tr("文件夹")
                    } else {
                        tr("不可用")
                    },
                    p[2],
                ),
            ))
            .child(self.meta(
                tr("提交"),
                t.short(),
                pair(t.short(), &stamp(t.changed, "%m-%d %H:%M"), p[2]),
            ))
            .child(self.meta(
                tr("改动"),
                &changes,
                div().child(changes.clone())
                    .id("change-help")
                    .tooltip(|w, cx| Tooltip::new(tr("未提交包括暂存、未暂存和未跟踪文件。已提交依据本工作树当前检出的本地 Git 记录判断。刷新后更新。")).build(w, cx)),
            ));
        if !t.task.is_empty() {
            let hint = if t.task_hint.is_empty() {
                t.task_title.clone()
            } else {
                tr_format!(
                    "{}\n另有候选 {}",
                    "{}\nOther candidates {}",
                    t.task_title,
                    t.task_hint
                )
            };
            meta = meta.child(
                self.meta(
                    if i18n::english() { "Task" } else { "任务" },
                    &t.task,
                    row()
                        .flex_wrap()
                        .gap(self.unit(6.))
                        .child(link("task-id", &t.task))
                        .child(
                            self.muted(tr(&t.task_source))
                                .id("task-source")
                                .tooltip(move |w, cx| Tooltip::new(hint.clone()).build(w, cx)),
                        ),
                ),
            );
        }
        if let Some(via) = &t.via {
            let origin = display(via);
            meta = meta.child(self.meta(
                tr("来源"),
                &origin,
                div().child(if let Some(parent) = &t.container {
                    tr_format!(
                        "嵌套仓库 · {} · 关联自 {origin}",
                        "Nested repo · {} · Linked from {origin}",
                        display(parent)
                    )
                } else {
                    tr_format!(
                        "目录外 · Git 登记于 {origin}",
                        "External · Registered at {origin}"
                    )
                }),
            ));
        }
        meta = meta
            .child(
                self.meta(
                    tr("路径"),
                    &path,
                    div()
                        .font_family(mono)
                        .text_size(self.unit(11.4))
                        .child(path.clone()),
                ),
            )
            .child(
                self.meta(
                    tr("标签"),
                    t.tag.status(),
                    row()
                        .gap(self.unit(10.))
                        .child(link(
                            if matches!(t.tag, Tag::Stale(_)) {
                                "stale"
                            } else {
                                "label"
                            },
                            t.tag.status(),
                        ))
                        .child(self.muted(if t.main {
                            tr("主工作树")
                        } else {
                            tr("附加工作树")
                        })),
                ),
            );
        if t.tag.valid().is_none() {
            meta = meta.child(
                div()
                    .ml(self.unit(53.))
                    .child(link("repair", tr("复制补标指令"))),
            );
        }
        meta
    }
    pub(super) fn inspector(&self, cx: &Cx) -> Div {
        let p = self.pal;
        let s = self.cfg();
        let side = col()
            .w(self.unit(self.layout.right - 3.))
            .flex_none()
            .h_full()
            .bg(rgb(p[1]))
            .text_size(self.unit(12.))
            .overflow_hidden();
        if !self.active_task.is_empty() {
            return self.task_inspector(side, cx);
        }
        let Some(i) = self.selected else {
            return side
                .child(self.muted(tr("未选择工作树")).m(self.unit(15.)))
                .when(self.task_origin.is_some(), |d| {
                    d.child(self.btn("same-task", tr("‹ 返回原列表"), false, cx))
                });
        };
        let t = &self.trees[i];
        let side = side
            .child(
                row()
                    .h(self.unit(37.))
                    .flex_none()
                    .px(self.unit(12.))
                    .gap(self.unit(5.))
                    .child(
                        text(tr("工作树详情"))
                            .text_size(self.unit(12.5))
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(flex())
                    .child(self.sym("actions", "ellipsis", tr("更多操作"), cx)),
            )
            .child(self.line());
        let mut info = col()
            .flex_none()
            .pt(self.unit(12.))
            .pb(self.unit(10.))
            .px(self.unit(14.))
            .gap(self.unit(6.))
            .when(!t.task_title.is_empty(), |d| {
                d.child(self.muted(t.task_title.clone()).text_size(self.unit(11.)))
            })
            .when(t.task_conflict, |d| {
                d.child(
                    div()
                        .text_color(rgb(p[10]))
                        .child(tr("任务名冲突，请核对同一任务的标签。")),
                )
            })
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(self.unit(14.))
                    .line_height(self.unit(21.))
                    .child(t.title()),
            );
        if let Some(label) = t.tag.valid() {
            info = info
                .child(
                    div()
                        .text_color(rgb(p[3]))
                        .line_height(self.unit(19.))
                        .child(label.purpose.clone()),
                )
                .child(
                    row()
                        .flex_wrap()
                        .gap(self.unit(6.))
                        .children(label.features.iter().map(|f| {
                            text(f)
                                .text_color(rgb(p[5]))
                                .bg(rgb(p[5]).opacity(0.18))
                                .rounded(self.unit(4.))
                                .text_size(self.unit(11.))
                                .px(self.unit(5.))
                        })),
                );
        } else {
            info = info.child(self.muted(tr_format!(
                "{} · 显示 Git 信息",
                "{} · Showing Git details",
                t.tag.status()
            )))
        }
        let mut content = col()
            .id("inspector")
            .track_scroll(&self.info_scroll)
            .overflow_y_scroll()
            .min_h_0()
            .flex_1()
            .child(info)
            .child(self.metadata(t, cx));
        let mut related: Vec<_> = self
            .trees
            .iter()
            .enumerate()
            .filter(|(_, u)| !t.task_key().is_empty() && u.task_key() == t.task_key())
            .collect();
        related.sort_by(|(_, a), (_, b)| member_order(a, b));
        if !related.is_empty() {
            content = content.child(
                self.section(
                    tr("同一任务"),
                    related.len(),
                    "same-task",
                    if self.task_origin.is_some() {
                        tr("‹ 返回原列表")
                    } else {
                        tr("只看此任务")
                    },
                    cx,
                )
                .mb(self.unit(5.)),
            );
            let single = related.len() == 1;
            for &(k, u) in &related {
                let title = grove::discovery::short_location(
                    u,
                    related
                        .iter()
                        .map(|(_, t)| *t)
                        .filter(|v| v.repository() == u.repository()),
                );
                let path = u.path.clone();
                let tip = tr_format!(
                    "{}\n双击用 {} 打开",
                    "{}\nDouble-click to open in {}",
                    display(&path),
                    i18n::app_name(s.app(u))
                );
                content = content.child(
                    row()
                        .id(SharedString::from(format!("related:{k}")))
                        .aria_label(u.title())
                        .h(self.unit(26.))
                        .flex_none()
                        .mx(self.unit(6.))
                        .px(self.unit(8.))
                        .gap(self.unit(7.))
                        .rounded(self.unit(4.))
                        .cursor_pointer()
                        .when(k == i, |d| {
                            d.bg(rgb(p[5]).opacity(0.18))
                                .text_color(rgb(p[5]))
                                .font_weight(FontWeight::SEMIBOLD)
                        })
                        .when(k != i, |d| d.hover(move |d| d.bg(rgb(p[4]))))
                        .child(icon(
                            if k == i { "check" } else { "folders" },
                            if k == i { p[5] } else { p[3] },
                            self.layout.z * 0.93,
                        ))
                        .child(text(title).flex_1())
                        .children(self.change_badge(u, false, format!("related-change:{k}")))
                        .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx))
                        .child(self.muted(i18n::project_type(u.language(s))))
                        .on_click(cx.listener(move |v, e: &ClickEvent, w, cx| {
                            if v.trees.get(k).is_none_or(|t| t.path != path) {
                                return;
                            }
                            // Windows can report a double click on a different row
                            // when the inspector reflows between mouse events.
                            if e.click_count() == 2
                                && v.filter.selection == path
                                && v.last_member.as_ref() == Some(&path)
                            {
                                v.act("open", w, cx);
                            } else {
                                v.act(&format!("related:{k}"), w, cx);
                                v.last_member = Some(path.clone());
                            }
                        }))
                        .test_support(),
                );
            }
            if single {
                content = content.child(
                    row()
                        .px(self.unit(13.))
                        .child(self.muted(tr("未发现其他关联工作树")))
                        .child(flex())
                        .child(self.btn("quick", tr("快速打开"), false, cx)),
                );
            }
        }
        let open = tr_format!("用 {} 打开", "Open in {}", i18n::app_name(s.app(t)));
        let launch = row()
            .flex_1()
            .min_w_0()
            .rounded(self.unit(5.))
            .overflow_hidden()
            .bg(rgb(p[7]))
            .text_color(rgb(p[8]))
            .child(
                self.btn("open", open, true, cx)
                    .min_w_0()
                    .flex_1()
                    .justify_center()
                    .h(self.unit(27.))
                    .child(text("↵").flex_none()),
            )
            .child(
                row()
                    .id("once")
                    .aria_label(tr("仅本次使用其他应用"))
                    .size(self.unit(27.))
                    .flex_none()
                    .cursor_pointer()
                    .justify_center()
                    .border_l_1()
                    .border_color(rgb(p[8]).opacity(0.25))
                    .hover(move |d| d.bg(rgb(p[8]).opacity(0.1)))
                    .child(icon("chevron-down", p[8], self.layout.z))
                    .on_click(cx.listener(|v, _, w, cx| v.act("once", w, cx)))
                    .test_support(),
            );
        side.child(content).child(self.line()).child(
            col()
                .flex_none()
                .py(self.unit(9.))
                .px(self.unit(10.))
                .gap(self.unit(6.))
                .child(
                    row()
                        .gap(self.unit(5.))
                        .child(launch)
                        .child(self.sym("reveal", "folder-open", tr(launcher::REVEAL), cx))
                        .child(self.sym("copy", "copy", tr("复制路径"), cx)),
                ),
        )
    }
}
