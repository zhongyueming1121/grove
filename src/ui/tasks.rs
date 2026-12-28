use super::view::*;
use super::*;
use gpui_kit::component::tooltip::Tooltip;

impl Grove {
    fn task_width(&self) -> f32 {
        let l = &self.layout;
        l.width - if l.overlay { 0. } else { l.left + l.right }
    }
    pub(super) fn task_header(&self, cx: &Cx) -> Div {
        let p = self.pal;
        let width = self.task_width();
        let compact = width <= 560.;
        let s = self.cfg();
        let sort = self.filter.active_sort(s);
        let button = |i: usize, title: &str| {
            let arrow = if sort != i {
                ""
            } else if s.desc {
                " ↓"
            } else {
                " ↑"
            };
            self.btn(format!("sort:{i}"), format!("{title}{arrow}"), false, cx)
                .h(self.unit(22.))
                .px_0()
                .text_size(self.unit(11.5))
        };
        let time = if sort == 7 {
            7
        } else {
            5 + usize::from(s.created)
        };
        row()
            .h(self.unit(26.))
            .flex_none()
            .border_y_1()
            .border_color(rgb(p[4]))
            .pl(self.unit(if compact { 27. } else { 34. }))
            .pr(self.unit(12.))
            .text_color(rgb(p[3]))
            .child(button(0, tr("迭代")).w(self.unit(if compact { 68. } else { 82. })))
            .child(button(8, tr("任务 / 项目")).flex_1())
            .when(width > 445., |d| {
                d.child(button(time, tr(SORTS[time])).justify_end())
            })
    }
    pub(super) fn task_row(&self, n: usize, t: &TaskRow, pinned: bool, cx: &Cx) -> AnyElement {
        let p = self.pal;
        let width = self.task_width();
        let compact = width <= 560.;
        let it = &t.iteration;
        let tint = if it.is_empty() {
            p[3]
        } else {
            p[9 + it.bytes().map(usize::from).sum::<usize>() % 3]
        };
        let count = if t.total == 0 {
            tr("未检出").into()
        } else if t.matched < t.total {
            format!("{}/{}", t.matched, t.total)
        } else {
            t.total.to_string()
        };
        let cmd = format!("task-detail:{n}");
        let phase = self
            .cfg()
            .task_info
            .get(&t.identity)
            .map_or(tr(PHASES[0]), TaskInfo::status);
        let fold = if t.total == 0 {
            cmd.clone()
        } else {
            format!("task-fold:{n}")
        };
        let toggle = fold.clone();
        let has_members = t.total > 0;
        let hint = if t.modified > 0 {
            tr_format!(
                "{} · {count} · 改动 {}",
                "{} · {count} · Changed {}",
                t.title,
                t.modified
            )
        } else {
            format!("{} · {count}", t.title)
        };
        row()
            .id(SharedString::from(if pinned {
                format!("sticky:{n}")
            } else {
                cmd.clone()
            }))
            .aria_label(hint.clone())
            .w_full()
            .h(self.unit(self.layout.row + 7.))
            .flex_none()
            .cursor_pointer()
            .pl(self.unit(if compact { 8. } else { 10. }))
            .pr(self.unit(12.))
            .border_b_1()
            .border_color(rgb(p[4]).opacity(0.7))
            .bg(rgb(if self.active_task == t.identity {
                p[4]
            } else if t.open {
                p[0]
            } else {
                p[1]
            }))
            .hover(move |d| d.bg(rgb(p[4])))
            .child(
                row()
                    .id(SharedString::from(if pinned {
                        format!("sticky-fold:{n}")
                    } else {
                        format!("task-fold:{n}")
                    }))
                    .aria_label(if t.total == 0 {
                        tr("任务记录")
                    } else if t.open {
                        tr("折叠任务")
                    } else {
                        tr("展开任务")
                    })
                    .h_full()
                    .on_click(cx.listener(move |v, e: &ClickEvent, w, cx| {
                        cx.stop_propagation();
                        if e.click_count() % 2 == 1 {
                            v.act(&fold, w, cx)
                        }
                    }))
                    .test_support()
                    .w(self.unit(if compact { 19. } else { 24. }))
                    .flex_none()
                    .child(icon(
                        if t.total == 0 {
                            "file-text"
                        } else if t.open {
                            "chevron-down"
                        } else {
                            "chevron-right"
                        },
                        p[3],
                        self.layout.z * 0.9,
                    )),
            )
            .child(
                text(if it.is_empty() { "—" } else { it })
                    .text_color(rgb(tint))
                    .text_size(self.unit(if compact { 10.8 } else { 11.4 }))
                    .font_family(if cfg!(windows) { "Consolas" } else { "Menlo" })
                    .w(self.unit(if compact { 68. } else { 82. }))
                    .flex_none(),
            )
            .child(
                text(&t.title)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(self.unit(12.2)),
            )
            .child(self.muted(count).ml(self.unit(6.)).flex_none())
            .when(t.modified > 0, |d| {
                d.child(
                    self.muted(tr_format!("改动 {}", "Changed {}", t.modified))
                        .ml(self.unit(8.))
                        .text_color(rgb(p[5]))
                        .flex_none(),
                )
            })
            .child(flex())
            .child(
                self.muted(phase)
                    .text_color(rgb(if phase == tr(PHASES[0]) { p[3] } else { p[6] }))
                    .mr(self.unit(10.))
                    .flex_none(),
            )
            .when(width > 445., |d| {
                d.child(
                    self.muted(stamp(
                        if self.filter.active_sort(self.cfg()) == 7 {
                            t.recent
                        } else {
                            t.stamp
                        },
                        "%m-%d %H:%M",
                    ))
                    .text_size(self.unit(if compact { 10.7 } else { 11.5 }))
                    .flex_none(),
                )
            })
            .tooltip(move |w, cx| Tooltip::new(hint.clone()).build(w, cx))
            .on_click(cx.listener(move |v, e: &ClickEvent, w, cx| {
                if has_members && e.click_count().is_multiple_of(2) {
                    v.act(&toggle, w, cx);
                } else {
                    v.act(&cmd, w, cx);
                }
            }))
            .test_support()
            .into_any_element()
    }
    pub(super) fn task_member(&self, r: Stateful<Div>, i: usize, on: bool, cx: &Cx) -> AnyElement {
        let t = &self.trees[i];
        let p = self.pal;
        let width = self.task_width();
        let compact = width <= 560.;
        let branch = width > 710.;
        let app = i18n::app_name(self.cfg().app(t));
        let hint = tr_format!("用 {app} 打开 {}", "Open {} in {app}", t.id());
        let role = t.title();
        let role = role
            .split_once('·')
            .map_or(role.as_str(), |(_, s)| s.trim());
        let dim = if on { p[8] } else { p[3] };
        let split = if branch { 0.39 } else { 0.63 };
        let name_width = (width - if compact { 140. } else { 180. }) * split;
        let mut member = r
            .h(self.unit(self.layout.row + 1.))
            .flex_1()
            .min_w_0()
            .pl(self.unit(if compact { 27. } else { 34. }))
            .pr_0()
            .gap(self.unit(4.))
            .child(
                row()
                    .min_w_0()
                    .gap(self.unit(7.))
                    .font_weight(FontWeight::MEDIUM)
                    .when(width > 445., |d| d.w(self.unit(name_width)).flex_none())
                    .when(width <= 445., |d| d.flex_1())
                    .child(
                        div()
                            .size(self.unit(7.))
                            .rounded_full()
                            .flex_none()
                            .bg(rgb(lang_color(t.language(self.cfg())))),
                    )
                    .child(text(&self.results.member_names[&i]))
                    .children(self.change_badge(t, on, format!("change:{i}"))),
            );
        if width > 445. {
            member = member.child(
                text(role)
                    .text_color(rgb(dim))
                    .text_size(self.unit(11.8))
                    .when(branch, |d| d.w(self.unit(name_width * 0.58)).flex_none())
                    .when(!branch, |d| d.flex_1()),
            );
        }
        if branch {
            let color = if on { p[8] } else { p[5] };
            member = member.child(
                row()
                    .gap(self.unit(5.))
                    .min_w_0()
                    .flex_1()
                    .text_color(rgb(color))
                    .child(icon(
                        if t.branch.is_empty() {
                            "git-commit-horizontal"
                        } else {
                            "git-branch"
                        },
                        color,
                        self.layout.z * 0.9,
                    ))
                    .child(text(t.revision()).text_size(self.unit(11.8))),
            );
        }
        let open = row()
            .id(("launch-member", i))
            .aria_label(tr_format!("用 {app} 打开", "Open in {app}"))
            .w(self.unit(if compact { 95. } else { 115. }))
            .h(self.unit(22.))
            .flex_none()
            .justify_end()
            .text_color(rgb(dim))
            .gap(self.unit(6.))
            .pr(self.unit(7.))
            .rounded(self.unit(4.))
            .hover(|d| d.bg(rgb(0x808080).opacity(0.2)))
            .child(text(app).text_size(self.unit(if compact { 11. } else { 11.8 })))
            .child(icon("external-link", dim, self.layout.z * 0.83))
            .tooltip(move |w, cx| Tooltip::new(hint.clone()).build(w, cx))
            .on_click(cx.listener(move |v, _, w, cx| {
                cx.stop_propagation();
                v.choose(i);
                v.act("open", w, cx)
            }))
            .test_support();
        let path = t.id();
        row()
            .flex_none()
            .h(self.unit(self.layout.row + 3.))
            .ml(self.unit(if compact { 11. } else { 16. }))
            .pl(self.unit(2.))
            .mr(self.unit(6.))
            .border_l_1()
            .border_color(rgb(p[4]))
            .child(
                member
                    .tooltip(move |w, cx| Tooltip::new(path.clone()).build(w, cx))
                    .child(open)
                    .test_support(),
            )
            .into_any_element()
    }
    pub(super) fn task_list(&self, cx: &Cx) -> Div {
        let rows = &self.results.rows;
        let top = self
            .task_scroll
            .logical_scroll_top()
            .item_ix
            .min(rows.len().saturating_sub(1));
        let mut body = col().flex_1().min_h_0().relative().overflow_hidden().child(
            list(
                self.task_scroll.clone(),
                cx.processor(|v, n, _, cx| v.table_row(n, cx)),
            )
            .size_full(),
        );
        if matches!(rows.get(top), Some(Row::Tree(_)))
            && let Some((n, Row::Task(task))) = rows[..top]
                .iter()
                .enumerate()
                .rev()
                .find(|(_, r)| matches!(r, Row::Task(_)))
        {
            body = body.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .child(self.task_row(n, task, true, cx)),
            );
        }
        body
    }
}
