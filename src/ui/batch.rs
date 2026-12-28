use super::view::*;
use super::*;
use gpui_kit::component::tooltip::Tooltip;
use grove::cleanup::Batch;

impl Grove {
    pub(super) fn batch_action(&mut self, op: &str, n: usize, w: &mut Window, cx: &mut Cx) {
        if op == "batch-start" {
            if self.filter.scope == HISTORY || self.trees.iter().all(|t| t.unverified) {
                self.toast(tr("正在核实工作树，请稍后选择"), cx);
                return;
            }
            self.maintenance.reset();
            self.maintenance.show = false;
            self.delivery.show = false;
            self.notice.clear();
            self.batch_scroll = UniformListScrollHandle::new();
            self.batch = Some(Batch::new(
                &self.trees,
                &self.prefs,
                &self.filter,
                Local::now(),
            ));
            w.focus(&self.focus, cx);
            return;
        }
        let Some(b) = &mut self.batch else { return };
        match op {
            "escape" | "batch-exit" => {
                self.notice.clear();
                self.batch = None;
                w.focus(&self.focus, cx);
            }
            "batch-item" | "batch-range" => b.toggle(n, op == "batch-range"),
            "batch-all" => {
                if b.items
                    .iter()
                    .all(|c| !c.selectable || b.picked.contains(&c.key))
                {
                    b.clear();
                } else {
                    b.select(false);
                }
            }
            "batch-recommend" => {
                if self.scan.is_some() {
                    self.toast(tr("仍有工作树尚未核实，扫描完成后可用推荐删除"), cx);
                    return;
                }
                b.select(true);
                if let Some(first) = b.items.iter().position(|c| c.recommended) {
                    self.notice.clear();
                    self.batch_scroll
                        .scroll_to_item(first, ScrollStrategy::Nearest);
                } else {
                    self.toast(tr("当前列表没有符合推荐条件的项目"), cx);
                }
            }
            "batch-review" if !b.picked.is_empty() => self.maintain(true, w, cx),
            _ => {}
        }
    }

    pub(super) fn batch_table(&self, b: &Batch, cx: &Cx) -> Div {
        let p = self.pal;
        let width = self.layout.width - self.layout.left;
        let compact = width < 620.;
        let kind = if b.tasks {
            tr("任务")
        } else {
            tr("工作树")
        };
        let total = b.items.iter().filter(|c| c.selectable).count();
        let recommendations = b.items.iter().filter(|c| c.recommended).count();
        let selected = b.picked.len();
        let count = b.indices().count();
        let desc = if b.tasks {
            tr_format!(
                "已选 {selected} 个任务 · {count} 棵工作树",
                "Selected {selected} tasks · {count} worktrees"
            )
        } else {
            tr_format!("已选 {count} 棵工作树", "Selected {count} worktrees")
        };
        let current = match b.latest.len() {
            0 => tr("迭代未知，不自动勾选").to_string(),
            1 => tr_format!(
                "排除最新迭代 {}",
                "Excludes latest iteration {}",
                b.latest.first().unwrap()
            ),
            _ => tr("按工作区排除各自最新迭代").into(),
        };
        let note = if compact {
            tr_format!(
                "超过 1 个月未提交 · {current}",
                "No commits in a month · {current}"
            )
        } else {
            tr_format!(
                "上次提交早于 {}（1 个月前） · {current}",
                "Last commit before {} (one month ago) · {current}",
                stamp(b.before, "%Y-%m-%d %H:%M")
            )
        };
        let mut list = col()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .child(
                row()
                    .px(self.unit(12.))
                    .h(self.unit(40.))
                    .flex_none()
                    .gap(self.unit(7.))
                    .child(
                        text(tr_format!("批量删除{kind}", "Bulk delete · {kind}"))
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(self.muted(b.items.len().to_string()))
                    .child(flex())
                    .child(self.btn(
                        "batch-all",
                        if selected > 0 && selected == total {
                            tr("取消全选")
                        } else {
                            tr("全选")
                        },
                        false,
                        cx,
                    ))
                    .child(
                        self.btn(
                            "batch-recommend",
                            tr_format!(
                                "推荐删除  {recommendations}",
                                "Suggested  {recommendations}"
                            ),
                            false,
                            cx,
                        )
                        .text_color(rgb(p[5]))
                        .bg(rgb(p[5]).opacity(0.10)),
                    ),
            )
            .child(
                div()
                    .px(self.unit(12.))
                    .pb(self.unit(9.))
                    .text_size(self.unit(11.5))
                    .text_color(rgb(p[3]))
                    .child(note),
            )
            .child(
                row()
                    .h(self.unit(26.))
                    .flex_none()
                    .bg(rgb(p[0]))
                    .border_y_1()
                    .border_color(rgb(p[4]))
                    .pl(self.unit(38.))
                    .pr(self.unit(13.))
                    .child(
                        self.muted(tr("迭代"))
                            .w(self.unit(if compact { 74. } else { 100. })),
                    )
                    .child(self.muted(if b.tasks {
                        tr("任务 / 工作树数")
                    } else {
                        tr("工作树 / 分支")
                    }))
                    .child(flex())
                    .when(!b.tasks && !compact, |d| {
                        d.child(self.muted(tr("仓库")).w(self.unit(160.)))
                    })
                    .when(!compact, |d| {
                        d.child(self.muted(tr("建议")).w(self.unit(if i18n::english() {
                            82.
                        } else {
                            60.
                        })))
                    })
                    .child(
                        self.muted(tr("最近提交"))
                            .when(!compact, |d| d.w(self.unit(115.)).text_right()),
                    ),
            );
        if b.items.is_empty() {
            list = list.child(
                col()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .child(self.muted(tr("当前筛选没有匹配项"))),
            );
        } else {
            list = list.child(
                uniform_list(
                    "batch-list",
                    b.items.len(),
                    cx.processor(move |v, range: std::ops::Range<usize>, _, cx| {
                        range
                            .filter_map(|i| v.batch_row(i, compact, cx))
                            .collect::<Vec<_>>()
                    }),
                )
                .track_scroll(&self.batch_scroll)
                .flex_1()
                .min_h_0()
                .w_full(),
            );
        }
        list.child(self.line()).child(
            row()
                .h(self.unit(44.))
                .flex_none()
                .bg(rgb(p[0]))
                .px(self.unit(12.))
                .gap(self.unit(7.))
                .child(
                    text(&desc)
                        .flex_1()
                        .text_size(self.unit(12.))
                        .id("batch-count")
                        .aria_label(desc)
                        .test_support(),
                )
                .child(self.btn("batch-exit", tr("取消"), false, cx))
                .child(
                    self.btn(
                        "batch-review",
                        if self.scan.is_some() {
                            tr("正在核实…")
                        } else {
                            tr("检查所选…")
                        },
                        true,
                        cx,
                    )
                    .px(self.unit(13.))
                    .when(selected == 0 || self.scan.is_some(), |d| d.opacity(0.42)),
                ),
        )
    }

    fn batch_row(&self, i: usize, compact: bool, cx: &Cx) -> Option<AnyElement> {
        let b = self.batch.as_ref()?;
        let c = b.items.get(i)?;
        let tree = &self.trees[c.members[0]];
        let p = self.pal;
        let checked = b.picked.contains(&c.key);
        let label = if b.tasks {
            tr_format!(
                "{} · {} 棵工作树",
                "{} · {} worktrees",
                c.name,
                c.members.len()
            )
        } else {
            format!("{} · {} · {}", c.name, tree.revision(), tree.id())
        };
        let mark = if c.selectable {
            row()
                .size(self.unit(14.))
                .rounded(self.unit(3.))
                .justify_center()
                .border_1()
                .border_color(rgb(if checked { p[5] } else { p[3] }))
                .when(checked, |d| {
                    d.bg(rgb(p[5]))
                        .child(icon("check", p[0], self.layout.z * 0.85))
                })
        } else {
            row().child(icon("lock", p[3], self.layout.z))
        };
        let version = if c.version.is_empty() {
            "—"
        } else {
            &c.version
        };
        let extra = if b.tasks {
            tr_format!("{} 棵", "{} total", c.members.len())
        } else if tree.tag.valid().is_none() {
            String::new()
        } else {
            tree.revision().to_owned()
        };
        Some(
            row()
                .id(SharedString::from(format!("batch-item:{i}")))
                .aria_label(format!(
                    "{} · {label}",
                    if checked {
                        tr("已选")
                    } else if !c.selectable {
                        tr("受保护")
                    } else {
                        tr("未选")
                    }
                ))
                .h(self.unit(self.layout.row + 6.))
                .w_full()
                .px(self.unit(12.))
                .when(checked, |d| d.bg(rgb(p[5]).opacity(0.10)))
                .when(!c.selectable, |d| d.opacity(0.64))
                .when(c.selectable, |d| {
                    d.cursor_pointer()
                        .hover(move |d| d.bg(rgb(p[4])))
                        .on_click(cx.listener(move |v, e: &ClickEvent, w, cx| {
                            if e.click_count() == 1 {
                                w.focus(&v.focus, cx);
                                v.batch_action(
                                    if e.modifiers().shift {
                                        "batch-range"
                                    } else {
                                        "batch-item"
                                    },
                                    i,
                                    w,
                                    cx,
                                );
                                cx.notify();
                            }
                        }))
                })
                .child(row().w(self.unit(26.)).flex_none().child(mark))
                .child(
                    self.muted(version)
                        .w(self.unit(if compact { 74. } else { 100. }))
                        .flex_none(),
                )
                .child(text(&c.name).font_weight(FontWeight::MEDIUM))
                .when(b.tasks || !compact, |d| {
                    d.child(self.muted(extra).ml(self.unit(8.)).max_w(self.unit(200.)))
                })
                .child(flex())
                .when(!b.tasks && !compact, |d| {
                    d.child(
                        self.muted(tree.repo_label())
                            .w(self.unit(160.))
                            .flex_none()
                            .pr(self.unit(9.)),
                    )
                })
                .when(!compact, |d| {
                    d.child(
                        self.muted(if c.recommended {
                            tr("推荐")
                        } else if !c.selectable {
                            tr("保留")
                        } else {
                            ""
                        })
                        .text_color(rgb(if c.selectable { p[5] } else { p[3] }))
                        .w(self.unit(if i18n::english() { 82. } else { 60. }))
                        .flex_none(),
                    )
                })
                .child(
                    self.muted(stamp(
                        c.last,
                        if compact { "%m-%d" } else { "%Y-%m-%d %H:%M" },
                    ))
                    .when(!compact, |d| d.w(self.unit(115.)).text_right())
                    .flex_none(),
                )
                .tooltip(move |w, cx| Tooltip::new(label.clone()).build(w, cx))
                .test_support()
                .into_any_element(),
        )
    }
}
