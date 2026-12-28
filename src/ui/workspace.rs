use super::view::*;
use super::*;

#[derive(Default)]
pub(super) struct WorkspaceUi {
    pub expanded: Option<usize>,
    pub rules: bool,
    pub rescan: bool,
    advanced: bool,
    suggestions: Option<Vec<(String, PathBuf)>>,
    pub detail: Option<usize>,
    page: usize,
}
fn title(r: &Root) -> String {
    if r.alias.is_empty() {
        name(&r.path)
    } else {
        r.alias.clone()
    }
}
fn short(p: &Path) -> String {
    p.strip_prefix(home_dir())
        .map(|r| format!("~/{}", display(r)))
        .unwrap_or_else(|_| display(p))
}
fn tasks(rows: &[&Tree]) -> usize {
    rows.iter()
        .map(|t| &t.task_identity)
        .filter(|id| !id.is_empty())
        .collect::<BTreeSet<_>>()
        .len()
}
fn candidates(s: &Settings) -> Vec<(String, PathBuf)> {
    // Probe only conventional worktree directories, never session databases or chats.
    let home = home_dir();
    let mut paths = vec![
        (
            "Codex",
            std::env::var_os("CODEX_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".codex"))
                .join("worktrees"),
        ),
        ("Cursor", home.join(".cursor/worktrees")),
        ("Claude Code", home.join(".claude/worktrees")),
        ("OpenCode", home.join(".local/share/opencode/worktree")),
    ];
    for r in s.roots.iter().filter(|r| !r.paused && !r.extra) {
        paths.push(("Claude Code", r.path.join(".claude/worktrees")));
    }
    let mut found = BTreeSet::new();
    paths
        .into_iter()
        .filter_map(|(label, p)| {
            let p = dunce::canonicalize(p).ok()?;
            (p.is_dir()
                && !s.includes(&p)
                && !s.excluded_path(&p)
                && p != home
                && p.parent().is_some()
                && found.insert(p.clone()))
            .then(|| (label.into(), p))
        })
        .collect()
}
impl Grove {
    pub(super) fn workspace_action(&mut self, op: &str, arg: &str, cx: &mut Cx) {
        let Some(s) = self.draft.as_mut() else { return };
        let (key, choice) = arg.split_once(':').unwrap_or((arg, ""));
        let i = key.parse::<usize>().unwrap_or_default();
        let ui = &mut self.workspace_ui;
        let mut preview = false;
        match op {
            "ws-more" => ui.expanded = (ui.expanded != Some(i)).then_some(i),
            "ws-pause" => {
                s.roots[i].paused = !s.roots[i].paused;
                preview = true;
            }
            "ws-reveal" => {
                if let Err(e) = launcher::reveal(&s.roots[i].path) {
                    self.toast(e.to_string(), cx)
                }
            }
            "ws-owner" => {
                s.roots[i].owner = choice
                    .parse::<usize>()
                    .ok()
                    .and_then(|j| s.roots.get(j))
                    .map(|r| r.path.clone());
                preview = true;
            }
            "ws-advanced" => ui.advanced = !ui.advanced,
            "ws-rules" => ui.rules = !ui.rules,
            "ws-rescan" => {
                ui.rescan = true;
                preview = true;
            }
            "ws-mode" => {
                if s.linked != (i == 0) {
                    s.linked = i == 0;
                    preview = true;
                }
            }
            "ws-unexclude" => {
                if let Some(p) = s.exclusions.iter().nth(i).cloned() {
                    s.exclusions.remove(&p);
                    preview = true;
                }
            }
            "ws-discover" => {
                ui.suggestions = if ui.suggestions.is_some() {
                    None
                } else {
                    Some(candidates(s))
                }
            }
            "ws-suggest" => {
                if let Some((_, p)) = ui.suggestions.as_ref().and_then(|v| v.get(i)) {
                    if let Err(e) = s.add_extra(p) {
                        self.toast(e.to_string(), cx);
                        return;
                    }
                    ui.suggestions = None;
                    preview = true;
                }
            }
            "ws-detail" | "ws-page" => {
                if op == "ws-detail" {
                    ui.detail = arg.parse().ok();
                    ui.page = 0;
                } else {
                    ui.page = i;
                }
                self.settings_scroll.set_offset(Point::default());
            }
            _ => (),
        }
        if preview {
            self.preview_scope(cx)
        }
    }
    pub(super) fn workspace_page(&self, mut page: Div, cx: &Cx) -> Div {
        let s = self.cfg();
        let ui = &self.workspace_ui;
        let rows: Vec<_> = self.draft_trees().collect();
        let waiting =
            self.preview_scan.is_some() || self.scan.is_some() && self.preview_report.is_none();
        let errors: Vec<_> = if let Some(report) = &self.preview_report {
            report.errors.iter().collect()
        } else {
            self.errors
                .iter()
                .filter(|e| scan_error(e) || watch_error(e))
                .collect()
        };
        let outside = rows.iter().filter(|t| !s.includes(&t.path)).count();
        let unassigned = rows.iter().filter(|t| t.task_key().is_empty()).count();
        let n = tasks(&rows);
        if let Some(kind) = ui.detail {
            return self.scan_details(page, kind, rows, errors, cx);
        }
        for extra in [false, true] {
            let (section, add, manual) = if extra {
                (tr("额外扫描目录"), "browse-extra", "form:extra")
            } else {
                (tr("工作区目录"), "browse-root", "form:root")
            };
            page = page.child(
                row()
                    .mt(self.unit(if extra { 16. } else { 0. }))
                    .child(text(section).font_weight(FontWeight::SEMIBOLD))
                    .child(flex())
                    .child(self.btn(manual, tr("输入路径…"), false, cx))
                    .child(self.outline(add, tr("＋ 添加"), cx)),
            );
            let mut empty = true;
            for (i, r) in s.roots.iter().enumerate().filter(|(_, r)| r.extra == extra) {
                empty = false;
                let subset: Vec<_> = rows
                    .iter()
                    .copied()
                    .filter(|t| s.source(t.via.as_ref().unwrap_or(&t.path)) == Some(r))
                    .collect();
                let status = if r.paused {
                    tr("已暂停").into()
                } else if waiting {
                    tr("核对中…").into()
                } else {
                    tr_format!(
                        "{} 个任务 · {} 棵工作树",
                        "{} tasks · {} worktrees",
                        tasks(&subset),
                        subset.len()
                    )
                };
                page = page.child(
                    self.setting_line()
                        .child(
                            col()
                                .flex_1()
                                .min_w_0()
                                .child(text(title(r)))
                                .child(self.muted(short(&r.path))),
                        )
                        .child(self.muted(status))
                        .child(self.sym(&format!("ws-more:{i}"), "ellipsis", tr("目录操作"), cx)),
                );
                if ui.expanded == Some(i) {
                    page = page
                        .child(
                            row()
                                .flex_wrap()
                                .my(self.unit(5.))
                                .child(self.btn(
                                    format!("form:alias:{i}"),
                                    tr("修改名称"),
                                    false,
                                    cx,
                                ))
                                .child(self.btn(
                                    format!("ws-reveal:{i}"),
                                    tr(launcher::REVEAL),
                                    false,
                                    cx,
                                ))
                                .child(self.btn(
                                    format!("ws-pause:{i}"),
                                    if r.paused {
                                        tr("恢复扫描")
                                    } else {
                                        tr("暂停扫描")
                                    },
                                    false,
                                    cx,
                                ))
                                .child(self.btn(format!("remove:{i}"), tr("移除"), false, cx)),
                        )
                        .child(self.hint(tr("暂停或移除只影响扫描范围，不会删除磁盘上的文件。")));
                }
                if extra {
                    let mut options =
                        vec![(format!("ws-owner:{i}:none"), tr("独立识别").to_string())];
                    let mut index = 0;
                    for (j, base) in s.roots.iter().enumerate().filter(|(_, b)| !b.extra) {
                        if r.owner.as_ref() == Some(&base.path) {
                            index = options.len();
                        }
                        options.push((format!("ws-owner:{i}:{j}"), title(base)));
                    }
                    page = page.child(
                        self.setting_line()
                            .child(self.muted(tr("相同任务号归入")))
                            .child(flex())
                            .child(self.dropdown(&format!("owner-{i}"), options, index, 195., cx)),
                    );
                }
            }
            if extra {
                page = page.child(
                    row()
                        .mt(self.unit(6.))
                        .flex_wrap()
                        .when(empty, |d| {
                            d.child(self.muted(tr("补充 Git 未登记的独立克隆。")))
                        })
                        .child(flex())
                        .child(
                            self.btn(
                                "ws-discover",
                                if ui.suggestions.is_some() {
                                    tr("收起建议")
                                } else {
                                    tr("发现 AI 工作目录…")
                                },
                                false,
                                cx,
                            )
                            .text_color(rgb(self.pal[6])),
                        ),
                );
                if let Some(paths) = &ui.suggestions {
                    if paths.is_empty() {
                        page = page.child(
                            self.hint(tr("常用位置没有其他可添加的工作目录。可手动输入路径。")),
                        );
                    }
                    for (i, (label, p)) in paths.iter().enumerate() {
                        page = page.child(
                            self.setting_line()
                                .child(text(label))
                                .child(self.muted(short(p)).flex_1().min_w_0())
                                .child(self.outline(&format!("ws-suggest:{i}"), tr("添加"), cx)),
                        );
                    }
                }
            } else if empty {
                page = page.child(self.hint(tr("选择存放项目的上层目录，重叠路径自动去重。")));
            }
        }
        page = page
            .child(self.sub(tr("扫描方式")))
            .child(
                self.setting_line()
                    .child(self.btn("ws-mode:0", tr("智能扫描"), s.linked, cx))
                    .child(self.btn("ws-mode:1", tr("指定目录"), !s.linked, cx))
                    .child(self.scan_help()),
            )
            .child(self.hint(if s.linked {
                if s.nested {
                    tr("跟随 Git 登记，检查关联工作树及其嵌套仓库。")
                } else {
                    tr("跟随 Git 登记，发现目录外的关联工作树。")
                }
            } else {
                tr("仅扫描上方已启用的目录，不向外查找。")
            }))
            .child(self.checkbox("pref:automatic", tr("自动检测工作树变化"), s.automatic, cx))
            .child(row().mt(self.unit(7.)).child(self.btn(
                "ws-advanced",
                if ui.advanced {
                    tr("⌄  高级设置")
                } else {
                    tr("›  高级设置")
                },
                false,
                cx,
            )));
        if ui.advanced {
            if s.linked {
                page = page
                    .child(self.setting_line().child(self.checkbox(
                        "pref:nested",
                        tr("检查关联工作树里的嵌套仓库"),
                        s.nested,
                        cx,
                    )))
                    .when(s.nested, |d| {
                        d.child(
                            self.options(
                                tr("向下检查深度"),
                                "nested-depth",
                                &[tr("2 层"), tr("4 层（默认）"), tr("8 层"), tr("12 层")],
                                NESTED_DEPTHS
                                    .iter()
                                    .position(|n| *n == s.nested_depth)
                                    .unwrap_or(1),
                                cx,
                            ),
                        )
                        .child(self.hint(tr(
                            "从已登记的关联工作树向下查找，不跟随嵌套仓库的其他工作树。",
                        )))
                    });
            }
            page = page.child(
                self.setting_line()
                    .child(text(tr("排除目录")))
                    .child(flex())
                    .child(self.btn("form:exclude", tr("输入路径…"), false, cx))
                    .child(self.outline("browse-exclude", tr("＋ 添加"), cx)),
            );
            for (i, p) in s.exclusions.iter().enumerate() {
                page = page.child(
                    self.setting_line()
                        .child(text(short(p)).min_w_0().flex_1())
                        .child(self.btn(format!("ws-unexclude:{i}"), tr("取消排除"), false, cx)),
                );
            }
        }
        let count = if waiting {
            tr("正在核对扫描范围…").to_string()
        } else {
            tr_format!(
                "{n} 个任务 · {} 棵工作树",
                "{n} tasks · {} worktrees",
                rows.len()
            )
        };
        page = page.child(
            self.setting_line()
                .mt(self.unit(9.))
                .child(
                    text(count.clone())
                        .font_weight(FontWeight::SEMIBOLD)
                        .id("scan-count")
                        .aria_label(count)
                        .test_support(),
                )
                .child(flex())
                .child(self.btn("ws-rescan", tr("重新扫描"), false, cx))
                .child(self.btn("ws-detail:0", tr("扫描详情  ›"), false, cx)),
        );
        if !waiting {
            let before: Vec<_> = self.trees.iter().collect();
            let dt = n as isize - tasks(&before) as isize;
            let dw = rows.len() as isize - before.len() as isize;
            if dt != 0 || dw != 0 {
                page = page.child(
                    self.hint(tr_format!(
                        "保存后  任务 {dt:+}  ·  工作树 {dw:+}，磁盘文件不变。",
                        "After saving   Tasks {dt:+} · Worktrees {dw:+}. Files stay on disk."
                    ))
                    .text_color(rgb(self.pal[6])),
                );
            }
            page = page.child(
                row().flex_wrap().mt(self.unit(5.)).children(
                    [
                        (tr("目录内"), rows.len() - outside),
                        (tr("目录外"), outside),
                        (tr("未关联"), unassigned),
                        (tr("异常"), errors.len()),
                    ]
                    .into_iter()
                    .enumerate()
                    .map(|(i, (k, num))| {
                        self.btn(
                            format!("ws-detail:{}", i + 1),
                            format!("{k} {num}  ›"),
                            false,
                            cx,
                        )
                        .text_color(rgb(self.pal[3]))
                    }),
                ),
            );
        }
        page
    }
    fn scan_details(
        &self,
        mut page: Div,
        kind: usize,
        mut rows: Vec<&Tree>,
        errors: Vec<&String>,
        cx: &Cx,
    ) -> Div {
        const PAGE: usize = 16;
        page = page
            .child(
                row()
                    .child(self.btn("ws-detail", tr("‹  返回"), false, cx))
                    .child(flex())
                    .child(self.muted(tr("同一路径只显示一次"))),
            )
            .child(
                row().flex_wrap().my(self.unit(10.)).children(
                    [
                        tr("全部"),
                        tr("目录内"),
                        tr("目录外"),
                        tr("未关联"),
                        tr("异常"),
                    ]
                    .iter()
                    .enumerate()
                    .map(|(i, k)| self.btn(format!("ws-detail:{i}"), *k, kind == i, cx)),
                ),
            );
        let s = self.cfg();
        rows.retain(|t| match kind {
            1 => s.includes(&t.path),
            2 => !s.includes(&t.path),
            3 => t.task_key().is_empty(),
            _ => true,
        });
        if matches!(kind, 0 | 2) {
            let nested = rows.iter().filter(|t| t.container.is_some()).count();
            let linked = rows
                .iter()
                .filter(|t| t.via.is_some() && t.container.is_none())
                .count();
            page = page.child(self.hint(tr_format!(
                "目录外来源    Git 登记 {linked}    嵌套仓库 {nested}",
                "Outside    Git {linked}    Nested {nested}"
            )));
        }
        rows.sort_by_key(|t| (&t.via, &t.path));
        let total = if kind == 4 { errors.len() } else { rows.len() };
        let last = total.saturating_sub(1) / PAGE;
        let at = self.workspace_ui.page.min(last);
        page = page.child(
            row()
                .child(self.muted(tr_format!(
                    "共 {total} 项  ·  第 {} / {} 页",
                    "{total} items · Page {} / {}",
                    at + 1,
                    last + 1
                )))
                .child(flex())
                .when(at > 0, |d| {
                    d.child(self.btn(format!("ws-page:{}", at - 1), tr("上一页"), false, cx))
                })
                .when(at < last, |d| {
                    d.child(self.btn(format!("ws-page:{}", at + 1), tr("下一页"), false, cx))
                }),
        );
        if kind == 4 {
            for e in errors.into_iter().skip(at * PAGE).take(PAGE) {
                page = page.child(self.hint(e.clone()));
            }
        } else {
            for t in rows.into_iter().skip(at * PAGE).take(PAGE) {
                let (source, via) = if let Some(c) = &t.container {
                    (tr("嵌套仓库"), short(c))
                } else if let Some(p) = &t.via {
                    (tr("Git 登记"), short(p))
                } else {
                    (
                        tr("目录扫描"),
                        s.source(&t.path).map(title).unwrap_or_default(),
                    )
                };
                let task = if t.task_title.is_empty() {
                    tr("未关联任务")
                } else {
                    &t.task_title
                };
                let state = if t.unverified {
                    tr("待核对")
                } else if t.task_source.is_empty() {
                    tr("无任务号")
                } else {
                    tr(&t.task_source)
                };
                page = page.child(
                    col()
                        .py(self.unit(9.))
                        .gap(self.unit(3.))
                        .border_b_1()
                        .border_color(rgb(self.pal[4]))
                        .child(
                            row()
                                .child(
                                    text(format!("{task} · {}", t.repo_label()))
                                        .flex_1()
                                        .min_w_0(),
                                )
                                .child(
                                    self.muted(
                                        if t.task.is_empty() || t.unverified || t.task == task {
                                            state.to_string()
                                        } else {
                                            format!("{state} · {}", t.task)
                                        },
                                    )
                                    .max_w(self.unit(197.))
                                    .truncate(),
                                ),
                        )
                        .child(div().text_size(self.unit(11.5)).child(short(&t.path)))
                        .child(
                            div()
                                .text_color(rgb(self.pal[3]))
                                .text_size(self.unit(11.5))
                                .child(format!("{source} · {via}")),
                        ),
                );
            }
        }
        page
    }
}
