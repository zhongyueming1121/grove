use super::view::*;
use super::*;
use gpui_kit::component::tooltip::Tooltip;
use grove::iteration::{Snapshot, input};

struct Item {
    tree: Tree,
    checked: bool,
    snapshot: Option<Snapshot>,
    error: String,
    saved: bool,
}
impl Item {
    fn editable(&self) -> bool {
        self.snapshot.is_some() && !self.saved && self.error.is_empty()
    }
    fn changes(&self, value: Option<&str>) -> bool {
        self.checked && self.editable() && self.snapshot.as_ref().is_some_and(|s| s.changes(value))
    }
}

#[derive(Default)]
pub(super) struct Editor {
    title: String,
    rows: Vec<Item>,
    choices: Vec<String>,
    task: bool,
    sync: bool,
    clear: bool,
    loading: bool,
    pub saving: bool,
    generation: u64,
    message: String,
    refresh: bool,
}
impl Editor {
    fn shown(&self) -> &[Item] {
        if self.task || self.sync {
            &self.rows
        } else {
            &self.rows[..self.rows.len().min(1)]
        }
    }
}

impl Grove {
    pub(super) fn iteration_link(&self, id: &'static str, value: &str, color: u32, cx: &Cx) -> Div {
        let label = value.to_owned();
        row().gap(self.unit(5.)).text_color(rgb(color)).child(
            row()
                .id(id)
                .aria_label(tr_format!("编辑迭代 · {label}", "Edit iteration · {label}"))
                .min_w_0()
                .gap(self.unit(5.))
                .cursor_pointer()
                .hover(|d| d.underline())
                .child(text(label))
                .child(icon("pencil", self.pal[3], self.layout.z * 0.89))
                .on_click(cx.listener(move |v, _, w, cx| v.act(id, w, cx)))
                .test_support(),
        )
    }

    pub(super) fn open_iteration(&mut self, task: bool, w: &mut Window, cx: &mut Cx) {
        if self.scan.is_some() {
            self.toast(tr("工作树正在核对，完成后再编辑"), cx);
            return;
        }
        let trees: Vec<_> = if task {
            self.members().into_iter().cloned().collect()
        } else if let Some(i) = self.selected {
            let t = &self.trees[i];
            let mut peers = self
                .trees
                .iter()
                .filter(|u| {
                    !t.task_identity.is_empty()
                        && u.task_identity == t.task_identity
                        && u.path != t.path
                })
                .cloned()
                .collect::<Vec<_>>();
            peers.sort_by(member_order);
            peers.insert(0, t.clone());
            peers
        } else {
            return;
        };
        let Some(first) = trees.first() else { return };
        let title = if task {
            first.task_title.clone()
        } else {
            first.title()
        };
        let value = first.tag.explicit_iteration();
        let initial = if !task || trees.iter().all(|t| t.tag.explicit_iteration() == value) {
            value
        } else {
            ""
        }
        .to_string();
        let mut choices = self
            .trees
            .iter()
            .map(|t| t.iteration(self.prefs.prefix).0.to_owned())
            .filter(|s| input(s).is_ok())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        choices.sort_by(|a, b| natural(b, a));
        let rows = trees
            .into_iter()
            .map(|tree| Item {
                tree,
                checked: true,
                snapshot: None,
                error: String::new(),
                saved: false,
            })
            .collect();
        self.iteration_editor = Editor {
            title,
            rows,
            choices,
            task,
            generation: self.iteration_editor.generation,
            ..Default::default()
        };
        self.show(Panel::Iteration, w, cx);
        self.set_iteration_input(&initial, w, cx);
        self.load_iterations(false, cx);
    }

    fn set_iteration_input(&mut self, value: &str, w: &mut Window, cx: &mut Cx) {
        self.iteration_editor.clear = false;
        set_input(&self.fields[0], value, w, cx);
        self.field_values[0] = value.to_owned();
        focus_input(&self.fields[0], w, cx);
    }

    fn load_iterations(&mut self, retry: bool, cx: &mut Cx) {
        let editor = &mut self.iteration_editor;
        editor.generation += 1;
        let generation = editor.generation;
        editor.loading = true;
        editor.message.clear();
        let settings = self.prefs.clone();
        let batch: Vec<_> = editor
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| !retry || !r.error.is_empty())
            .map(|(i, r)| (i, r.tree.clone()))
            .collect();
        let work = cx.background_executor().spawn(async move {
            batch
                .into_iter()
                .map(|(i, mut t)| {
                    if retry {
                        let latest = Tag::load(&t.git, &t.reference());
                        // Retrying a previous selection must not silently move the write to another task.
                        if latest.valid().map(|l| &l.task_id) != t.tag.valid().map(|l| &l.task_id) {
                            return (i, t, Err(tr("标签归属已变化，请关闭并刷新").to_owned()));
                        }
                        t.tag = latest;
                    }
                    let snapshot = Snapshot::prepare(&t, &settings).map_err(|e| format!("{e:#}"));
                    (i, t, snapshot)
                })
                .collect::<Vec<_>>()
        });
        cx.spawn(async move |view, cx| {
            let results = work.await;
            let _ = view.update(cx, |v, cx| {
                let e = &mut v.iteration_editor;
                if v.panel != Panel::Iteration || generation != e.generation {
                    return;
                }
                e.loading = false;
                for (i, t, result) in results {
                    let r = &mut e.rows[i];
                    match result {
                        Ok(snapshot) => {
                            r.tree = t;
                            r.checked = true;
                            r.snapshot = Some(snapshot);
                            r.error.clear();
                        }
                        Err(reason) => {
                            r.error = reason;
                            r.checked = false;
                            r.snapshot = None;
                            e.refresh = true;
                        }
                    }
                }
                if retry {
                    e.message = tr("请核对重新载入的值，再保存。").into();
                }
                cx.notify();
            });
        })
        .detach();
    }
    pub(super) fn cancel_iteration(&mut self, w: &mut Window, cx: &mut Cx) {
        let editor = std::mem::take(&mut self.iteration_editor);
        self.iteration_editor.generation = editor.generation + 1;
        self.close(w, cx);
        if editor.refresh {
            let paths = editor
                .rows
                .iter()
                .map(|r| r.tree.git.join("worktree-label.json"))
                .collect();
            self.run_scan(Some(paths), cx);
        }
    }
    pub(super) fn edit_iteration(&mut self, op: &str, i: usize, w: &mut Window, cx: &mut Cx) {
        let e = &mut self.iteration_editor;
        e.message.clear();
        match op {
            "iteration-pick" => {
                let value = i
                    .checked_sub(1)
                    .and_then(|n| e.choices.get(n))
                    .cloned()
                    .unwrap_or_default();
                self.set_iteration_input(&value, w, cx)
            }
            "iteration-clear" => {
                e.clear = !e.clear;
                if e.clear {
                    w.focus(&self.focus, cx)
                } else {
                    focus_input(&self.fields[0], w, cx)
                }
            }
            "iteration-sync" => {
                e.sync = !e.sync;
            }
            "iteration-row" => {
                if let Some(r) = e.rows.get_mut(i)
                    && r.editable()
                {
                    r.checked = !r.checked;
                }
            }
            "iteration-all" => {
                let next = e.shown().iter().any(|r| r.editable() && !r.checked);
                for r in &mut e.rows {
                    if r.editable() {
                        r.checked = next;
                    }
                }
            }
            "iteration-retry" if !e.loading => self.load_iterations(true, cx),
            "iteration-save" if !e.loading && self.scan.is_none() => self.save_iterations(w, cx),
            _ => (),
        }
    }
    pub(super) fn iteration_page(&self, mut page: Div, cx: &Cx) -> Div {
        let e = &self.iteration_editor;
        let rows = e.shown();
        let p = self.pal;
        let input_value = self.field_values[0].trim();
        let choices = e
            .choices
            .iter()
            .enumerate()
            .map(|(i, s)| (format!("iteration-pick:{}", i + 1), s.clone()))
            .collect::<Vec<_>>();
        let selected = e.choices.iter().position(|s| s == input_value);
        page = page.child(
            row()
                .gap(self.unit(9.))
                .child(
                    self.muted(if e.task {
                        tr("任务")
                    } else {
                        tr("工作树")
                    })
                    .w(self.unit(if i18n::english() { 72. } else { 44. })),
                )
                .child(text(&e.title).font_weight(FontWeight::SEMIBOLD).flex_1()),
        );
        page = page.child(
            row()
                .gap(self.unit(8.))
                .mt(self.unit(7.))
                .flex_none()
                .child(self.muted(tr("修改为")).w(self.unit(if i18n::english() {
                    72.
                } else {
                    45.
                })))
                .when(!e.clear, |d| {
                    d.child(flex().child(self.field(0)))
                        .when(!choices.is_empty(), |d| {
                            d.child(self.menu_button(
                                "iteration-value",
                                choices,
                                selected,
                                tr("已有迭代").into(),
                                96.,
                                cx,
                            ))
                        })
                })
                .when(e.clear, |d| {
                    d.child(
                        text(tr("移除 iteration 字段，恢复自动识别"))
                            .flex_1()
                            .text_color(rgb(p[5])),
                    )
                })
                .child(
                    self.btn(
                        "iteration-clear",
                        if e.clear {
                            tr("取消清除")
                        } else {
                            tr("清除指定")
                        },
                        false,
                        cx,
                    )
                    .text_color(rgb(p[5])),
                ),
        );
        if !e.task && e.rows.len() > 1 {
            page = page.child(self.checkbox(
                "iteration-sync",
                &tr_format!(
                    "同步修改同一任务的工作树（共 {} 棵）",
                    "Also update worktrees in this task ({} total)",
                    e.rows.len()
                ),
                e.sync,
                cx,
            ));
        }
        let editable = rows.iter().filter(|r| r.editable()).count();
        let selected = rows.iter().filter(|r| r.checked && r.editable()).count();
        page = page
            .child(
                row()
                    .mt(self.unit(6.))
                    .flex_none()
                    .child(self.muted(if rows.len() > 1 {
                        tr_format!(
                            "应用范围    已选 {selected} / {}",
                            "Scope    {selected} / {} selected",
                            rows.len()
                        )
                    } else {
                        tr("当前工作树").to_owned()
                    }))
                    .child(flex())
                    .when(rows.len() > 1 && editable > 0, |d| {
                        d.child(
                            self.btn(
                                "iteration-all",
                                if selected == editable {
                                    tr("取消全选")
                                } else {
                                    tr("全选")
                                },
                                false,
                                cx,
                            )
                            .text_color(rgb(p[5])),
                        )
                    }),
            )
            .child(self.line());
        for (i, r) in rows.iter().enumerate() {
            let t = &r.tree;
            let (value, source) = t.iteration(self.prefs.prefix);
            let current = if value.is_empty() {
                tr("未指定")
            } else {
                value
            };
            let mut source = if !t.tag.explicit_iteration().is_empty() {
                tr("元数据")
            } else {
                source
            };
            if matches!(t.tag, Tag::Missing) {
                source = if value.is_empty() {
                    tr("无标签")
                } else {
                    tr("分支前缀 · 无标签")
                };
            }
            let preview = if e.clear {
                let it = t.inferred_iteration(self.prefs.prefix).0;
                if it.is_empty() { tr("未指定") } else { it }
            } else {
                input_value
            };
            let change =
                r.checked && r.changes((!e.clear).then_some(input_value)) && !preview.is_empty();
            let status = if r.saved {
                tr_format!("已保存 · {current}", "Saved · {current}")
            } else if change {
                format!("{current}  →  {preview}")
            } else {
                current.to_owned()
            };
            let detail = if !r.error.is_empty() {
                r.error.clone()
            } else {
                format!("{source}   ·   {}", t.revision())
            };
            let full_path = display(&t.path);
            let relative = self
                .prefs
                .source(&t.path)
                .and_then(|root| root.path.parent())
                .and_then(|parent| t.path.strip_prefix(parent).ok())
                .map(display)
                .or_else(|| {
                    t.path
                        .strip_prefix(home_dir())
                        .ok()
                        .map(|p| format!("~/{}", display(p)))
                })
                .unwrap_or_else(|| full_path.clone());
            let path = if relative.chars().count() > 66 {
                let start = relative
                    .char_indices()
                    .rev()
                    .nth(61)
                    .map(|(i, _)| i)
                    .unwrap_or(0);
                let tail = &relative[start..];
                match tail.find(std::path::MAIN_SEPARATOR) {
                    Some(n) if n < 26 => format!("…{}", &tail[n..]),
                    _ => format!("…{tail}"),
                }
            } else {
                relative
            };
            let id = format!("iteration-row:{i}");
            page = page.child(
                col()
                    .gap(self.unit(2.))
                    .flex_none()
                    .py(self.unit(4.))
                    .border_b_1()
                    .border_color(rgb(p[4]).opacity(0.55))
                    .child(
                        row()
                            .gap(self.unit(5.))
                            .when(r.editable(), |d| {
                                d.child(self.checkbox(id, "", r.checked, cx))
                            })
                            .when(!r.editable(), |d| {
                                d.child(icon(
                                    if r.saved {
                                        "check"
                                    } else {
                                        "circle-question-mark"
                                    },
                                    p[3],
                                    self.layout.z,
                                ))
                            })
                            .child(
                                text(t.repo_label())
                                    .flex_1()
                                    .font_weight(FontWeight::MEDIUM),
                            )
                            .child(
                                text(&status)
                                    .max_w(self.unit(245.))
                                    .text_color(rgb(if change || r.saved { p[5] } else { p[2] })),
                            ),
                    )
                    .child(
                        div()
                            .ml(self.unit(22.))
                            .text_size(self.unit(11.5))
                            .text_color(rgb(if r.error.is_empty() { p[3] } else { p[6] }))
                            .child(detail.clone())
                            .id(SharedString::from(format!("iteration-state:{i}")))
                            .aria_label(format!("{status} · {detail}"))
                            .test_support(),
                    )
                    .child(
                        self.muted(path)
                            .ml(self.unit(22.))
                            .id(SharedString::from(format!("iteration-path:{i}")))
                            .tooltip(move |w, cx| Tooltip::new(full_path.clone()).build(w, cx)),
                    ),
            );
        }
        if rows
            .iter()
            .any(|r| r.checked && matches!(r.tree.tag, Tag::Missing))
            && !e.clear
        {
            page = page.child(self.muted(tr(
                "无标签时只记录版本、当前 Git 引用和迭代，任务描述待补标。",
            )));
        }
        page = page.child(
            div()
                .text_size(self.unit(11.5))
                .text_color(rgb(p[3]))
                .mt(self.unit(3.))
                .child(if e.clear && self.prefs.prefix {
                    tr("清除后可回退到分支前缀。只修改本地标签，不改 Git 分支。")
                } else {
                    tr("只修改本地标签，不改 Git 分支。自动交付目标随迭代更新。")
                }),
        );
        page
    }
    pub(super) fn iteration_footer(&self, cx: &Cx) -> Div {
        let e = &self.iteration_editor;
        let value = self.field_values[0].trim();
        let disabled = e.loading || e.saving || self.scan.is_some();
        let count = e
            .shown()
            .iter()
            .filter(|r| r.checked && r.changes((!e.clear).then_some(value)))
            .count();
        let status = if e.loading || self.scan.is_some() {
            tr("正在核对标签…").into()
        } else if e.saving {
            tr("正在保存…").into()
        } else if !e.message.is_empty() {
            e.message.clone()
        } else if !e.clear && value.is_empty() {
            tr("输入或选择迭代").into()
        } else if count == 0 {
            tr("没有需要修改的工作树").into()
        } else {
            tr_format!("将修改 {count} 棵工作树", "Will update {count} worktrees")
        };
        row()
            .gap(self.unit(8.))
            .px(self.unit(14.))
            .flex_none()
            .h(self.unit(46.))
            .child(
                self.muted(&status)
                    .flex_1()
                    .id("iteration-status")
                    .aria_label(status)
                    .test_support(),
            )
            .when(
                !disabled && e.shown().iter().any(|r| !r.error.is_empty()),
                |d| {
                    d.child(
                        self.btn("iteration-retry", tr("重新核对"), false, cx)
                            .text_color(rgb(self.pal[5])),
                    )
                },
            )
            .child(self.btn(
                "escape",
                if e.rows.iter().any(|r| r.saved) {
                    tr("完成")
                } else {
                    tr("取消")
                },
                false,
                cx,
            ))
            .child(
                self.btn("iteration-save", tr("保存修改"), true, cx)
                    .px(self.unit(15.))
                    .when(
                        disabled || count == 0 || (!e.clear && value.is_empty()),
                        |d| d.opacity(0.5),
                    ),
            )
    }

    fn save_iterations(&mut self, w: &mut Window, cx: &mut Cx) {
        let e = &mut self.iteration_editor;
        let value = if e.clear {
            None
        } else {
            let text = self.fields[0].read(cx).value();
            match input(&text) {
                Ok(v) => Some(v.to_owned()),
                Err(err) => {
                    e.message = err.to_string();
                    return;
                }
            }
        };
        let writes = e
            .shown()
            .iter()
            .enumerate()
            .filter(|(_, r)| r.changes(value.as_deref()))
            .filter_map(|(i, r)| Some((i, r.snapshot.clone()?)))
            .collect::<Vec<_>>();
        if writes.is_empty() {
            e.message = tr("没有需要修改的工作树").into();
            return;
        }
        // A scan that was already running when the sheet opened may have
        // changed the set of peers. Never apply the draft to a different task.
        if writes.iter().any(|(i, _)| {
            let prior = &e.rows[*i].tree;
            !self.trees.iter().any(|t| {
                t.path == prior.path && !t.unverified && t.task_identity == prior.task_identity
            })
        }) {
            e.message = tr("任务成员已变化，请关闭后重新编辑").into();
            return;
        }
        e.saving = true;
        let settings = self.prefs.clone();
        let work = cx.background_executor().spawn(async move {
            writes
                .into_iter()
                .map(|(i, snapshot)| {
                    (
                        i,
                        snapshot
                            .save(&settings, value.as_deref())
                            .map_err(|e| format!("{e:#}")),
                    )
                })
                .collect::<Vec<_>>()
        });
        cx.spawn_in(w, async move |view, cx| {
            let results = work.await;
            let _ = cx.update(|w, cx| {
                view.update(cx, |v, cx| {
                    let e = &mut v.iteration_editor;
                    e.saving = false;
                    let mut saved = 0;
                    for (i, result) in results {
                        let r = &mut e.rows[i];
                        r.checked = false;
                        r.snapshot = None;
                        match result {
                            Ok(tag) => {
                                r.tree.tag = tag.clone();
                                r.saved = true;
                                saved += 1;
                                if let Some(t) = v.trees.iter_mut().find(|t| t.path == r.tree.path)
                                {
                                    t.tag = tag;
                                }
                            }
                            Err(reason) => {
                                r.error = reason;
                                e.refresh = true;
                            }
                        }
                    }
                    let failures = e.shown().iter().filter(|r| !r.error.is_empty()).count();
                    let summary =
                        tr_format!("已更新 {saved} 棵工作树", "Updated {saved} worktrees");
                    if failures > 0 {
                        e.message = tr_format!(
                            "{summary}，{failures} 棵需核对",
                            "{summary}, {failures} need review"
                        );
                        v.sheet_scroll.set_offset(Point::default());
                    } else {
                        v.cancel_iteration(w, cx);
                        v.toast(summary, cx);
                    }
                    if saved > 0 {
                        v.delivery.reset();
                        v.maintenance.reset();
                        if grove::maintenance::remember(&mut v.prefs, &v.trees) {
                            v.save();
                        }
                        if let Some(db) = &mut v.db
                            && let Err(err) = db.replace(&v.trees)
                        {
                            v.errors.push(err.to_string());
                        }
                        v.invalidate_index();
                        v.rebuild(false);
                        v.reveal_selection();
                    }
                    cx.notify()
                })
            });
        })
        .detach();
    }
}
