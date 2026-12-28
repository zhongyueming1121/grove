use super::view::*;
use super::*;
use anyhow::{Result, ensure};
use gpui_kit::component::tooltip::Tooltip;

impl Grove {
    pub(super) fn stop_preview(&mut self) {
        if let Some(old) = self.preview_scan.take() {
            old.store(true, Ordering::Relaxed)
        }
        self.preview_report = None;
    }
    pub(super) fn preview_scope(&mut self, cx: &mut Cx) {
        self.stop_preview();
        let Some(s) = self.draft.clone() else { return };
        let flag = Arc::new(AtomicBool::new(false));
        self.preview_scan = Some(flag.clone());
        let cancel = flag.clone();
        let current = &self.prefs;
        let subset = self.scan.is_none()
            && !self.workspace_ui.rescan
            && s.roots == current.roots
            && s.exclusions == current.exclusions
            && (!s.linked
                || current.linked
                    && (!s.nested || current.nested && s.nested_depth <= current.nested_depth))
            && !self.errors.iter().any(|e| scan_error(e))
            && !self.trees.iter().any(|t| t.unverified);
        let snapshot = subset.then(|| self.trees.clone());
        let task = cx.background_executor().spawn(async move {
            match snapshot {
                Some(trees) => scan::narrowed_inventory(&s, trees),
                None => scan::inventory(&s, &cancel),
            }
        });
        cx.spawn(async move |view, cx| {
            let report = task.await;
            let _ = view.update(cx, |v, cx| {
                if v.preview_scan
                    .as_ref()
                    .is_some_and(|f| Arc::ptr_eq(f, &flag))
                {
                    v.preview_report = Some(report);
                    v.preview_scan = None;
                    cx.notify()
                }
            });
        })
        .detach();
    }
    pub(super) fn draft_trees(&self) -> impl Iterator<Item = &Tree> {
        let s = self.cfg();
        self.preview_report
            .as_ref()
            .map_or(&self.trees, |r| &r.trees)
            .iter()
            .filter(|t| t.in_scope(s))
    }
    fn task_rules_page(&self, mut page: Div, cx: &Cx) -> Div {
        let s = self.cfg();
        let rows = self.draft_trees();
        let waiting = self.preview_scan.is_some();
        page = page.child(
            self.setting_line()
                .child(self.btn(
                    "ws-rules",
                    if self.workspace_ui.rules {
                        tr("⌄  任务识别规则")
                    } else {
                        tr("›  任务识别规则")
                    },
                    false,
                    cx,
                ))
                .child(flex())
                .child(self.muted(tr("标签优先 · 分支与目录补充"))),
        );
        if !self.workspace_ui.rules {
            return page;
        }
        page=page.child(self.hint(tr("先读有效标签，再看 task/ 分支，其余按下列顺序匹配。{task} 取一段目录名，** 匹配任意层级。")));
        let mut matched = vec![Vec::new(); s.task_rules.len()];
        for t in rows {
            if t.tag.valid().is_some_and(|l| !l.task_id.trim().is_empty())
                || t.branch.starts_with("task/")
            {
                continue;
            }
            for (i, rule) in s.task_rules.iter().enumerate() {
                if let Some(id) = rule.capture_in(t, s) {
                    matched[i].push(id);
                    break;
                }
            }
        }
        for (i, rule) in s.task_rules.iter().enumerate() {
            let hint = if !rule.enabled {
                tr("已停用").to_owned()
            } else if waiting {
                tr("核对中…").to_owned()
            } else if let Some(first) = matched[i].first() {
                tr_format!(
                    "{} 棵匹配　示例 {first}",
                    "{} matches · e.g. {first}",
                    matched[i].len()
                )
            } else {
                tr("0 棵匹配").into()
            };
            page = page.child(
                self.setting_line()
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .child(self.checkbox(
                                format!("task-toggle:{i}"),
                                &rule.pattern,
                                rule.enabled,
                                cx,
                            ))
                            .child(self.muted(hint).ml(self.unit(21.))),
                    )
                    .when(i > 0, |d| {
                        d.child(self.btn(format!("task-up:{i}"), tr("上移"), false, cx))
                    })
                    .when(i + 1 < s.task_rules.len(), |d| {
                        d.child(self.btn(format!("task-down:{i}"), tr("下移"), false, cx))
                    })
                    .child(self.btn(format!("form:task-rule:{i}"), tr("编辑"), false, cx))
                    .child(self.btn(format!("task-remove:{i}"), tr("移除"), false, cx)),
            );
        }
        page.child(row().mt(self.unit(12.)).child(self.outline(
            "form:task-rule:new",
            tr("＋ 添加规则"),
            cx,
        )))
    }
    pub(super) fn scan_help(&self) -> impl IntoElement + use<> {
        let id = "linked-tree-help";
        let tip = "linked-tree-tip";
        let help = tr(
            "智能扫描会核对 Git 登记，寻找同一本地仓库在其他位置的工作树。独立克隆可用额外目录补充。指定目录模式仅扫描已添加的位置。",
        );
        let p = self.pal;
        let z = self.layout.z;
        row()
            .id(id)
            .aria_label(help)
            .size(self.unit(22.))
            .justify_center()
            .flex_none()
            .rounded(self.unit(4.))
            .hover(move |d| d.bg(rgb(p[4]).opacity(0.45)))
            .child(icon("circle-question-mark", p[3], z))
            .tooltip(move |window, cx| {
                Tooltip::element(move |_, _| {
                    div()
                        .id(tip)
                        .aria_label(help)
                        .w(px(276. * z))
                        .text_size(px(12. * z))
                        .line_height(px(18. * z))
                        .child(help)
                        .test_support()
                })
                .bg(rgb(p[1]))
                .text_color(rgb(p[2]))
                .border_color(rgb(p[4]))
                .py(px(7. * z))
                .px(px(10. * z))
                .build(window, cx)
            })
            .tooltip_show_delay(Duration::from_millis(300))
            .test_support()
    }

    pub(super) fn options(
        &self,
        label: &str,
        cmd: &'static str,
        values: &[&str],
        active: usize,
        cx: &Cx,
    ) -> Div {
        self.setting_line()
            .child(text(label))
            .child(flex())
            .child(self.select_option(cmd, values, active, cx))
    }
    pub(super) fn settings_page(&self, mut page: Div, cx: &Cx) -> Div {
        let s = self.cfg();
        let p = self.pal;
        if self.tab == 3 {
            page = page.child(
                row()
                    .mb(self.unit(10.))
                    .gap(self.unit(4.))
                    .child(
                        self.btn("by-language", tr("按语言"), !self.project_tab, cx)
                            .px(self.unit(17.)),
                    )
                    .child(
                        self.btn("by-project", tr("按项目"), self.project_tab, cx)
                            .px(self.unit(17.)),
                    ),
            );
        }
        match self.tab {
            1 => {
                page = page
                    .child(self.options(
                        tr("界面缩放"),
                        "zoom",
                        &["90%", "100%", "110%", "125%", "150%"],
                        ZOOMS.iter().position(|v| *v == s.zoom).unwrap_or(1),
                        cx,
                    ))
                    .child(self.hint(tr_format!("窗口可用空间约 {} × {}。文字、图标和控件同步缩放。", "Available space is about {} × {}. Text, icons and controls scale together.",
                        self.layout.width as u32, self.layout.height as u32
                    )))
                    .child(self.options(
                        tr("列表密度"),
                        "density",
                        &[tr("紧凑 · 23 px"), tr("标准 · 27 px"), tr("宽松 · 31 px")],
                        s.density,
                        cx,
                    ));
                page = self.theme_page(page, cx);
            }
            0 => {
                page = page
                    .child(self.options(
                        "界面语言 / Language",
                        "ui-language",
                        &["简体中文", "English"],
                        usize::from(s.language == Language::English),
                        cx,
                    ))
                    .child(self.options(
                        tr("主视图"),
                        "surface",
                        &[tr("任务"), tr("工作树")],
                        usize::from(!s.task_view),
                        cx,
                    ))
                    .child(self.options(tr("工作树分组"), "group", &GROUPS, s.group, cx))
                    .child(self.options(
                        tr("侧栏页签"),
                        "sidebar",
                        &[tr("仓库"), tr("任务"), tr("迭代")],
                        if s.iteration_tab {
                            2
                        } else {
                            s.task_tab as usize
                        },
                        cx,
                    ))
                    .child(self.options(
                        tr("任务分组"),
                        "task-groups",
                        &[tr("平铺任务"), tr("按迭代分组")],
                        s.by_iteration as usize,
                        cx,
                    ))
                    .child(self.options(
                        tr("时间依据"),
                        "time",
                        &[tr("最近提交"), tr("创建时间")],
                        s.created as usize,
                        cx,
                    ))
                    .child(self.hint(tr("记住视图、分组、侧栏和时间依据。重启清空搜索和筛选。")));
                page = page.child(self.sub(tr("布局")));
                for (label, id, action) in [
                    (tr("左右分栏"), "pref:panes", tr("还原栏宽")),
                    (tr("工作树列宽"), "pref:widths", tr("还原列宽")),
                ] {
                    page = page.child(
                        self.setting_line()
                            .child(text(label))
                            .child(flex())
                            .child(self.outline(id, action, cx)),
                    )
                }
            }
            2 => page = self.workspace_page(page, cx),
            4 => {
                page=page.child(self.sub(tr("迭代")))
                    .child(self.setting_line().child(self.checkbox("pref:prefix",tr("从分支名前缀解析迭代"),s.prefix,cx)))
                    .child(self.hint(tr("优先使用标签中的 iteration，缺失时才读取分支开头的四段数字。")))
                    .child(self.sub(tr("继续开发")))
                    .child(self.hint(tr("默认打开上次使用的项目。首次优先选择有未提交改动的项目。同一路径只打开一次。")));
                for (key, label, on) in [
                    ("last", tr("打开上次使用的项目"), s.resume.last),
                    ("changed", tr("打开所有有改动的项目"), s.resume.changed),
                    ("record", tr("打开任务记录"), s.resume.record),
                    ("folder", tr("打开任务工作区目录"), s.resume.folder),
                    ("terminal", tr("在任务工作区打开终端"), s.resume.terminal),
                    (
                        "links",
                        tr("打开任务记录中的 HTTPS 链接（最多 8 个）"),
                        s.resume.links,
                    ),
                ] {
                    if key == "terminal" && !cfg!(any(target_os = "macos", windows)) {
                        continue;
                    }
                    page = page.child(self.setting_line().child(self.checkbox(
                        format!("pref:resume-{key}"),
                        label,
                        on,
                        cx,
                    )));
                }
                page = self.task_rules_page(page, cx);
            }
            3 if !self.project_tab => {
                page = page.child(self.hint(tr(
                    "按项目类型指定默认应用。已单独设置的项目保留自己的打开方式。",
                )));
                for lang in LANGS
                    .into_iter()
                    .chain(s.rules.values().map(String::as_str))
                    .collect::<BTreeSet<_>>()
                {
                    page = page.child(
                        self.setting_line()
                            .min_h(self.unit(34.))
                            .py(self.unit(3.))
                            .child(
                                div()
                                    .size(self.unit(7.))
                                    .rounded_full()
                                    .bg(rgb(lang_color(lang))),
                            )
                            .child(text(i18n::project_type(lang)))
                            .child(flex())
                            .child(
                                self.btn(
                                    format!("apps:lang:{lang}"),
                                    i18n::app_name(s.default_app(lang)),
                                    false,
                                    cx,
                                )
                                .w(self.unit(184.))
                                .border_1()
                                .border_color(rgb(p[4]))
                                .h(self.unit(27.))
                                .child(flex())
                                .child(icon(
                                    "chevron-down",
                                    p[3],
                                    self.layout.z,
                                )),
                            ),
                    )
                }
                page = page.child(self.sub(tr("添加语言或项目类型"))).child(
                    row()
                        .flex_wrap()
                        .mt(self.unit(6.))
                        .child(self.btn("form:rule", tr("＋ 添加识别规则"), false, cx))
                        .child(self.btn("form:command", tr("＋ 命令行应用"), false, cx)),
                );
                for (k, v) in &s.rules {
                    page = page.child(
                        row()
                            .child(text(format!("{k}    →   {v}")))
                            .child(flex())
                            .child(self.btn(format!("delrule:{k}"), tr("移除规则"), false, cx)),
                    )
                }
                for (k, v) in &s.commands {
                    page = page.child(
                        row()
                            .child(text(k))
                            .child(self.muted(display(&v.program)))
                            .child(flex())
                            .child(self.btn(format!("test:{k}"), tr("预览试开"), false, cx))
                            .child(self.btn(format!("delcmd:{k}"), tr("移除"), false, cx)),
                    )
                }
            }
            3 => {
                let mut repos = Map::new();
                for t in self.draft_trees() {
                    repos
                        .entry(t.repository().to_owned())
                        .or_insert_with(Vec::new)
                        .push(t);
                }
                let mut sorted: Vec<_> = repos.into_values().collect();
                sorted.sort_by(|a, b| natural(a[0].repo_label(), b[0].repo_label()));
                let q = self.repo_search.read(cx).value().trim().to_lowercase();
                let total = sorted.len();
                sorted.retain(|members| {
                    members[0].repo_label().to_lowercase().contains(&q)
                        || members.iter().any(|t| t.id().to_lowercase().contains(&q))
                });
                let narrow = self.layout.width < 650.;
                let (tw, aw) = if narrow { (104., 136.) } else { (139., 185.) };
                page = page
                    .child(self.hint(tr(
                        "同一远端的克隆共用打开方式。点击数量查看各工作树的位置。",
                    )))
                    .child(
                        row()
                            .gap(self.unit(10.))
                            .flex_none()
                            .child(
                                flex().child(
                                    Input::new(&self.repo_search)
                                        .id("repo-search")
                                        .small()
                                        .cleanable(true),
                                ),
                            )
                            .child(self.muted(tr_format!(
                                "{} / {} 个项目",
                                "{} / {} projects",
                                sorted.len(),
                                total
                            ))),
                    )
                    .child(
                        self.setting_line()
                            .child(self.muted(tr("项目名称")).flex_1())
                            .child(self.muted(tr("克隆 / 工作树")).w(self.unit(85.)))
                            .child(self.muted(tr("类型")).w(self.unit(tw)))
                            .child(self.muted(tr("打开方式")).w(self.unit(aw))),
                    );
                if sorted.is_empty() {
                    page = page.child(self.hint(if total == 0 {
                        tr("尚未发现项目")
                    } else {
                        tr("没有匹配的项目")
                    }));
                }
                for mut members in sorted {
                    members.sort_by_key(|m| &m.path);
                    let t = members[0];
                    let key = t.repository();
                    let clones = members
                        .iter()
                        .map(|m| &m.common)
                        .collect::<BTreeSet<_>>()
                        .len();
                    let conflict = |prefs: &Map<String>| {
                        !prefs.contains_key(key)
                            && members
                                .iter()
                                .filter_map(|m| prefs.get(m.local_key()))
                                .collect::<BTreeSet<_>>()
                                .len()
                                > 1
                    };
                    let app_conflict = conflict(&s.repo_apps);
                    let type_conflict = conflict(&s.repo_types);
                    let expanded = self.expanded_project == key;
                    let mut choices = vec![(
                        format!("repo-type:{}", serde_json::json!([key, ""])),
                        tr_format!("自动 · {}", "Auto · {}", i18n::project_type(&t.detected)),
                    )];
                    let mut active = 0;
                    for lang in LANGS
                        .into_iter()
                        .chain(s.rules.values().map(String::as_str))
                        .chain(s.repo_types.get(key).map(String::as_str))
                        .collect::<BTreeSet<_>>()
                    {
                        if s.repo_types.get(key).is_some_and(|x| x == lang) {
                            active = choices.len()
                        }
                        choices.push((
                            format!("repo-type:{}", serde_json::json!([key, lang])),
                            i18n::project_type(lang).to_owned(),
                        ));
                    }
                    let app = i18n::app_name(s.app(t));
                    let label = if app_conflict {
                        tr("待确认").to_owned()
                    } else if s.repo_apps.contains_key(key) {
                        app
                    } else {
                        tr_format!("跟随 · {app}", "Default · {app}")
                    };
                    page = page.child(
                        self.setting_line()
                            .child(
                                col()
                                    .flex_1()
                                    .min_w_0()
                                    .child(text(t.repo_label()))
                                    .when(type_conflict || app_conflict, |d| {
                                        d.child(self.muted(tr("待确认 · 展开查看原值")))
                                    }),
                            )
                            .child(
                                self.btn(
                                    format!("locations:{key}"),
                                    format!("{clones} / {}", members.len()),
                                    false,
                                    cx,
                                )
                                .child(icon(
                                    if expanded {
                                        "chevron-up"
                                    } else {
                                        "chevron-down"
                                    },
                                    p[3],
                                    self.layout.z * 0.8,
                                ))
                                .w(self.unit(85.))
                                .flex_none(),
                            )
                            .child(self.dropdown(&format!("type:{key}"), choices, active, tw, cx))
                            .child(
                                self.btn(format!("apps:project:{key}"), label, false, cx)
                                    .w(self.unit(aw))
                                    .flex_none()
                                    .h(self.unit(27.))
                                    .border_1()
                                    .border_color(rgb(p[4]))
                                    .child(flex())
                                    .child(icon("chevron-down", p[3], self.layout.z * 0.9)),
                            ),
                    );
                    if expanded {
                        page = page.child(
                            self.hint(tr_format!(
                                "{clones} 个克隆 · {} 棵工作树",
                                "{clones} clones · {} worktrees",
                                members.len()
                            ))
                            .mb_0(),
                        );
                        for m in members {
                            let mut line = display(&m.path);
                            if app_conflict || type_conflict {
                                line.push_str(&format!(
                                    "　{} · {}",
                                    i18n::project_type(m.language(s)),
                                    i18n::app_name(s.app(m))
                                ))
                            }
                            page = page.child(
                                self.hint(line)
                                    .my_0()
                                    .pl(self.unit(10.))
                                    .text_size(self.unit(11.5)),
                            );
                        }
                    }
                }
            }
            7 => return self.ai_page(page, cx),
            5 => {
                page=page.child(self.hint(tr("taskName 写任务目标，name 写当前工作树的职责。任务目标未知时省略 taskName。AI 只填写明确的迭代。")))
                    .child(div().flex_none().bg(rgb(p[0])).border_1().border_color(rgb(p[4])).rounded(self.unit(6.)).p(self.unit(12.)).line_height(self.unit(20.)).child(tr(AI_RULE)))
                    .child(row().flex_wrap().gap(self.unit(8.)).mt(self.unit(10.))
                        .child(self.outline("copy-ai",tr("复制 AI 提示词"),cx))
                        );
            }
            _ => {
                let enabled = s.shortcuts;
                let state = if enabled {
                    tr("已开启")
                } else {
                    tr("已关闭")
                };
                let toggle = row()
                    .w(self.unit(32.))
                    .h(self.unit(19.))
                    .flex_none()
                    .px(self.unit(2.))
                    .rounded_full()
                    .bg(if enabled {
                        rgb(p[5]).opacity(1.)
                    } else {
                        rgb(p[3]).opacity(0.55)
                    })
                    .when(enabled, |d| d.justify_end())
                    .child(
                        div()
                            .size(self.unit(15.))
                            .rounded_full()
                            .bg(rgb(0xffffff))
                            .shadow_sm(),
                    );
                page = page
                    .child(
                        self.setting_line()
                            .id("pref:shortcuts")
                            .aria_label(tr_format!(
                                "启用应用快捷键，{state}",
                                "App shortcuts, {state}"
                            ))
                            .cursor_pointer()
                            .child(text(tr("启用应用快捷键")).font_weight(FontWeight::SEMIBOLD))
                            .child(flex())
                            .child(toggle)
                            .on_click(cx.listener(|v, _, w, cx| v.act("pref:shortcuts", w, cx)))
                            .test_support(),
                    )
                    .child(self.hint(tr("仅在 Grove 窗口处于前台时生效。")));
                for (label, key) in [
                    (tr("搜索工作树"), tr("⌘F  或  /")),
                    (tr("快速打开项目"), "⌘K"),
                    (tr("收藏或取消收藏任务"), tr("空格")),
                    (tr("切换侧栏 / 详情栏"), "⌘B  /  ⌘I"),
                    (tr("后退 / 前进"), "⌘[  /  ⌘]"),
                    (
                        tr("复制路径"),
                        if cfg!(windows) {
                            "Ctrl+Shift+C"
                        } else {
                            "⌘⇧C"
                        },
                    ),
                    (tr("刷新"), "⌘R"),
                    (tr("设置"), "⌘,"),
                    (tr("帮助"), "F1"),
                ] {
                    page = page.child(
                        self.setting_line()
                            .min_h(self.unit(34.))
                            .when(!enabled, |d| d.opacity(0.48))
                            .child(text(label))
                            .child(flex())
                            .child(
                                self.muted(shortcut(key))
                                    .border_1()
                                    .border_color(rgb(p[4]))
                                    .rounded(self.unit(4.))
                                    .px(self.unit(6.)),
                            ),
                    )
                }
                page = page.child(self.sub(tr("始终可用"))).child(self.hint(tr(
                    "方向键移动，回车确认，Esc 返回。文本编辑和系统窗口操作不受影响。",
                )));
            }
        }
        page
    }
    pub(super) fn form_page(&self, mut page: Div, kind: &str, cx: &Cx) -> Div {
        let (op, _) = kind.split_once(':').unwrap_or((kind, ""));
        let labels: &[&str] = match op {
            "session-link" => &[tr("会话 ID 或 Codex 链接"), tr("显示名称（可选）")],
            "session-name" => &[tr("仅在 Grove 中显示")],
            "date" => &[
                tr("开始日期或时间　YYYY-MM-DD HH:MM"),
                tr("结束日期或时间　包含最后一分钟"),
            ],
            "color" => &[tr("颜色值　#RRGGBB")],
            "root" | "extra" => &[tr("文件夹绝对路径，支持 ~/")],
            "exclude" => &[tr("排除目录的绝对路径，支持 ~/")],
            "alias" => &[tr("目录别名")],
            "task-rule" => &[tr("任务目录规则，例如 **/runs/{task}/**")],

            "rule" => &[tr("完整文件名或扩展名，如 .py"), tr("语言或项目类型")],

            "command" => &[
                tr("应用名称"),
                tr("可执行文件绝对路径"),
                tr("参数 JSON 数组　{path} 为项目路径"),
            ],
            _ => &[],
        };
        if op == "session-link" {
            page = self.session_form(page, cx);
        }
        if op == "test" {
            page = page
                .child(tr("确认使用以下程序与参数实际打开项目？"))
                .child(self.editing.clone())
        }
        for (i, label) in labels.iter().enumerate() {
            page = page.child(self.sub(*label)).child(self.field(i))
        }
        if op == "command" {
            page = page.child(self.btn("browse-exe", tr("选择可执行文件…"), false, cx))
        }
        if op == "color"
            && let Some(c) = theme::hex(&self.field_values[0])
        {
            page = page.child(div().h(self.unit(42.)).rounded(self.unit(6.)).bg(rgb(c)))
        }
        page
    }
    fn form(&mut self, key: &str, w: &mut Window, cx: &mut Cx) {
        if key == "session-link" {
            self.sessions.reset_form();
        }
        let (op, rest) = key.split_once(':').unwrap_or((key, ""));
        let n = rest.parse().unwrap_or(0);
        let s = self.cfg();
        let initial = match op {
            "session-name" => vec![
                self.session_links()
                    .active(&self.sessions.found)
                    .iter()
                    .find(|l| l.id == rest)
                    .map(|l| l.name.clone())
                    .unwrap_or_default(),
            ],
            "color" => vec![format!("#{:06X}", self.pal[n])],
            "alias" => vec![s.roots[n].alias.clone()],
            "task-rule" if rest != "new" => vec![s.task_rules[n].pattern.clone()],
            "date" => {
                let now = Local::now().format("%Y-%m-%d").to_string();
                if let Period::Between(a, b) = self.filter.period {
                    vec![
                        stamp(Some(a), "%Y-%m-%d %H:%M"),
                        stamp(Some(b), "%Y-%m-%d %H:%M"),
                    ]
                } else {
                    vec![now.clone(), now]
                }
            }
            "command" => vec!["".into(), "".into(), "[\"{path}\"]".into()],
            _ => vec![],
        };
        self.form_parent = self.panel.clone();
        self.show(Panel::Form(key.to_owned()), w, cx);
        for i in 0..4 {
            let value = initial.get(i).cloned().unwrap_or_default();
            set_input(&self.fields[i], &value, w, cx);
            self.field_values[i] = value
        }
        if op == "color" {
            self.editing = self.field_values[0].clone()
        }
        if op != "test" {
            focus_input(&self.fields[0], w, cx)
        }
    }
    pub(super) fn preview_color(&mut self) {
        if let Panel::Form(k) = &self.panel
            && let Some(key) = k.strip_prefix("color:")
            && let Ok(i) = key.parse::<usize>()
            && theme::hex(&self.field_values[0]).is_some()
        {
            let id = theme::resolve(self.cfg(), self.dark).0;
            if let Some(s) = &mut self.draft {
                s.colors
                    .entry(id)
                    .or_default()
                    .insert(theme::KEYS[i].to_owned(), self.field_values[0].clone());
            }
        }
    }
    pub(super) fn cancel_form(&mut self, w: &mut Window, cx: &mut Cx) {
        if let Panel::Form(k) = &self.panel
            && k.starts_with("color:")
        {
            self.field_values[0] = self.editing.clone();
            self.preview_color()
        }
        self.show(self.form_parent.clone(), w, cx)
    }
    fn apply_form(&mut self, w: &mut Window, cx: &mut Cx) -> Result<()> {
        let Panel::Form(k) = self.panel.clone() else {
            return Ok(());
        };
        let (op, rest) = k.split_once(':').unwrap_or((&k, ""));
        let n = rest.parse::<usize>().unwrap_or_default();
        let a = self.fields[0].read(cx).value().trim().to_owned();
        let b = self.fields[1].read(cx).value().trim().to_owned();
        if matches!(op, "session-link" | "session-name") {
            ensure!(
                self.form_parent == Panel::Sessions && !self.active_task.is_empty(),
                tr("请重新选择任务")
            );
            if op == "session-name" {
                ensure!(!a.is_empty(), tr("请输入会话显示名称"));
                self.save_session(rest, &a)?;
            } else {
                self.add_manual_session(&a, &b)?;
            }
            self.show(Panel::Sessions, w, cx);
            return Ok(());
        }
        if op == "date" {
            let period = Period::custom(&a, &b)?;
            self.filter.period = period;
            self.filter.expanded = None;
            self.rebuild(true);
            self.close(w, cx);
            return Ok(());
        }
        let current = self.selected;
        let s = self.draft.as_mut().unwrap();
        match op {
            "color" => {
                ensure!(theme::hex(&a).is_some(), tr("请输入 #RRGGBB 颜色值"));
                self.field_values[0] = a;
                self.preview_color()
            }
            "root" | "extra" | "exclude" => {
                let path = if let Some(suffix) = a.strip_prefix("~/") {
                    home_dir().join(suffix)
                } else {
                    PathBuf::from(a)
                };
                ensure!(path.is_absolute(), tr("请输入绝对路径"));
                match op {
                    "extra" => s.add_extra(&path)?,
                    "exclude" => s.exclude(&path)?,
                    _ => s.add_root(&path)?,
                }
            }
            "alias" => s.roots[n].alias = a,
            "task-rule" => {
                let pattern = a.replace('\\', "/");
                ensure!(
                    grove::discovery::TaskRule::valid(&pattern),
                    tr_format!(
                        "请填写一个 {{task}}，不能包含空段或上级路径",
                        "Use one {{task}} and no empty or parent segments"
                    )
                );
                ensure!(
                    !s.task_rules
                        .iter()
                        .enumerate()
                        .any(|(i, r)| (rest == "new" || n != i) && r.pattern == pattern),
                    tr("已存在相同规则")
                );
                if rest == "new" {
                    s.task_rules.push(grove::discovery::TaskRule {
                        pattern,
                        enabled: true,
                    })
                } else {
                    s.task_rules[n].pattern = pattern
                }
            }
            "rule" => {
                ensure!(
                    !a.is_empty() && !a.contains('/') && !b.is_empty(),
                    tr("请填写有效的文件名与语言")
                );
                s.rules.insert(a, b);
            }
            "command" => {
                ensure!(
                    !a.is_empty() && a != launcher::FILE_MANAGER,
                    tr("请填写应用名称")
                );
                let args: Vec<String> = serde_json::from_str(&self.fields[2].read(cx).value())
                    .map_err(|_| anyhow::anyhow!(tr("请填写参数字符串数组")))?;
                let spec = launcher::CommandSpec {
                    program: b.into(),
                    args,
                };
                spec.expanded(Path::new("/Project"))?;
                s.commands.insert(a, spec);
            }
            "test" => {
                let i = current.ok_or_else(|| anyhow::anyhow!(tr("请选择一个项目")))?;
                let t = &self.trees[i];
                launcher::launch(t, s, rest)?;
                self.toast(tr("已发起试开"), cx)
            }
            _ => (),
        }
        self.show(Panel::Settings, w, cx);
        Ok(())
    }
}
impl Grove {
    fn use_app(&mut self, value: &str, w: &mut Window, cx: &mut Cx) {
        let Panel::Apps(scope) = self.panel.clone() else {
            return;
        };
        let path = Path::new(value);
        if path.is_absolute() && !launcher::valid_app(path) {
            self.toast(
                tr_format!(
                    "请选择有效的 .{} 应用",
                    "Choose a valid .{} app",
                    launcher::APP_EXT
                ),
                cx,
            );
            return;
        }
        if scope == "once" {
            self.launch(Some(value.into()), w, cx);
            return;
        }
        let originals = self
            .draft_trees()
            .filter(|t| scope.strip_prefix("project:") == Some(t.repository()))
            .map(|t| t.local_key().to_owned())
            .collect::<BTreeSet<_>>();
        let Some(s) = self.draft.as_mut() else { return };
        let (dict, key) = if let Some(lang) = scope.strip_prefix("lang:") {
            (&mut s.mappings, lang.to_owned())
        } else {
            let Some(key) = scope.strip_prefix("project:") else {
                return;
            };
            for k in originals {
                s.repo_apps.remove(&k);
            }
            (&mut s.repo_apps, key.to_owned())
        };
        if value.is_empty() {
            dict.remove(&key);
        } else {
            dict.insert(key, value.to_owned());
        }
        self.show(Panel::Settings, w, cx)
    }
    fn browse(&mut self, what: &str, w: &mut Window, cx: &mut Cx) {
        let op = what.to_owned();
        let picker = cx.prompt_for_paths(PathPromptOptions {
            directories: matches!(
                what,
                "browse-root" | "browse-extra" | "browse-exclude" | "add-root" | "browse-themes"
            ),
            files: !matches!(
                what,
                "browse-root" | "browse-extra" | "browse-exclude" | "add-root" | "browse-themes"
            ),
            multiple: matches!(
                what,
                "browse-root" | "browse-extra" | "browse-exclude" | "add-root" | "browse-theme"
            ),
            prompt: Some(tr("选择").into()),
        });
        cx.spawn_in(w, async move |this, cx| {
            let result = picker.await;
            let _ = cx.update(|w, cx| {
                this.update(cx, |v, cx| {
                    let paths = match result {
                        Ok(Ok(Some(paths))) => paths,
                        Ok(Err(e)) => {
                            v.toast(e.to_string(), cx);
                            return;
                        }
                        _ => return,
                    };
                    for path in paths {
                        let result: Result<()> = (|| {
                            match op.as_str() {
                                "browse-exe" => set_input(&v.fields[1], &display(&path), w, cx),
                                "browse-app" => v.use_app(&display(&path), w, cx),
                                "add-root" => {
                                    v.prefs.add_root(&path)?;
                                    v.save()
                                }
                                "browse-extra" | "browse-exclude" => {
                                    if let Some(s) = &mut v.draft {
                                        if op == "browse-extra" {
                                            s.add_extra(&path)?
                                        } else {
                                            s.exclude(&path)?
                                        }
                                    }
                                }
                                "browse-root" => {
                                    if let Some(s) = v.draft.as_mut() {
                                        s.add_root(&path)?
                                    }
                                }
                                "browse-theme" => {
                                    let item = theme::read(&path)?;
                                    if let Some(s) = &mut v.draft {
                                        s.theme = name(&path);
                                        s.themes.insert(s.theme.clone(), item);
                                    }
                                }
                                "browse-themes" => v.load_themes(&path, cx),
                                _ => (),
                            }
                            Ok(())
                        })();
                        if let Err(e) = result {
                            v.toast(e.to_string(), cx)
                        }
                    }
                    if matches!(
                        op.as_str(),
                        "browse-root" | "browse-extra" | "browse-exclude"
                    ) {
                        v.preview_scope(cx)
                    }
                    if op == "add-root" {
                        v.start_scan(cx)
                    }
                    cx.notify()
                })
            });
        })
        .detach()
    }
    fn load_themes(&mut self, path: &Path, cx: &mut Cx) {
        if let Some(s) = &mut self.draft {
            let errors = theme::load(path, s);
            if errors.is_empty() {
                self.toast(tr("已加载主题"), cx)
            } else {
                self.toast(errors.join(" · "), cx)
            }
        }
    }
    fn export_theme(&mut self, w: &mut Window, cx: &mut Cx) {
        let (_, t, _) = theme::resolve(self.cfg(), self.dark);
        let path = home_dir();
        let save = cx.prompt_for_new_path(&path, Some("Grove.theme.json"));
        cx.spawn_in(w, async move |this, cx| {
            if let Ok(Ok(Some(file))) = save.await {
                let out = std::fs::write(file, serde_json::to_vec_pretty(&t).unwrap());
                let _ = this.update(cx, |v, cx| {
                    v.toast(
                        out.map(|_| tr("已导出主题").to_owned())
                            .unwrap_or_else(|e| e.to_string()),
                        cx,
                    );
                    cx.notify()
                });
            }
        })
        .detach()
    }
    pub(super) fn preference(&mut self, cmd: &str, w: &mut Window, cx: &mut Cx) {
        let (op, arg) = cmd.split_once(':').unwrap_or((cmd, ""));
        let n = arg.parse::<usize>().unwrap_or(0);
        match op {
            "settings" | "roots" | "project-settings" => {
                self.tab = match op {
                    "roots" => 2,
                    "project-settings" => 3,
                    _ => 0,
                };
                set_input(&self.repo_search, "", w, cx);
                self.expanded_project.clear();
                self.project_tab = op == "project-settings";
                self.workspace_ui = Default::default();
                self.sessions.detect_tools();
                self.draft = Some(self.prefs.clone());
                self.settings_scroll.set_offset(Point::default());
                self.show(Panel::Settings, w, cx)
            }
            "by-language" | "by-project" => {
                self.project_tab = op == "by-project";
                self.settings_scroll.set_offset(Point::default());
            }
            k if k.starts_with("ws-") => self.workspace_action(k, arg, cx),
            "tab" => {
                self.tab = n;
                self.settings_scroll.set_offset(Point::default())
            }
            "save" => {
                if let Some(mut s) = self.draft.take() {
                    s.normalize();
                    if s.ai.hooks != self.prefs.ai.hooks
                        && let Err(error) = self.install_hooks(&s)
                    {
                        self.draft = Some(s);
                        self.toast(error.to_string(), cx);
                        return;
                    }
                    let changed = self.workspace_ui.rescan
                        || s.roots != self.prefs.roots
                        || s.nested != self.prefs.nested
                        || s.nested_depth != self.prefs.nested_depth
                        || s.exclusions != self.prefs.exclusions
                        || s.automatic != self.prefs.automatic
                        || s.rules != self.prefs.rules
                        || s.linked != self.prefs.linked
                        || s.task_rules != self.prefs.task_rules;
                    if changed {
                        self.filter.task.clear();
                        self.filter.repo.clear();
                        self.task_origin = None;
                        self.filter.folded.clear();
                    }
                    if s.task_view != self.prefs.task_view {
                        self.filter.scope = if s.task_view { TASKS } else { 0 };
                        self.filter.expanded = None;
                    }
                    if s.shortcuts != self.prefs.shortcuts {
                        menu(cx, s.shortcuts);
                        self.search.update(cx, |field, cx| {
                            field.set_placeholder(search_hint(s.shortcuts), w, cx)
                        });
                    }
                    let refresh_sessions = self.prefs.discover_sessions != s.discover_sessions
                        || self.prefs.ai != s.ai;
                    self.prefs = s;
                    self.temporary_tab = None;
                    self.save();
                    self.rebuild(false);
                    if refresh_sessions {
                        self.discover_sessions(cx);
                    }
                    if changed {
                        self.start_scan(cx)
                    }
                }
                self.close(w, cx)
            }
            "apps" => self.show(Panel::Apps(arg.into()), w, cx),
            "use" => self.use_app(arg, w, cx),
            "local-app" => {
                let value = self.field_values[0].trim().to_owned();
                self.use_app(&value, w, cx)
            }
            "form" => self.form(arg, w, cx),
            "apply" => {
                let root = matches!(&self.panel,Panel::Form(k) if matches!(k.as_str(),"root"|"extra"|"exclude"));
                if let Err(e) = self.apply_form(w, cx) {
                    self.toast(e.to_string(), cx)
                } else if root {
                    self.preview_scope(cx)
                }
            }
            "reload" => self.load_themes(&data_dir().join("themes"), cx),
            "export" => self.export_theme(w, cx),
            "theme-dir" => {
                if let Err(e) = launcher::open_folder(&data_dir().join("themes")) {
                    self.toast(e.to_string(), cx)
                }
            }
            "add-root" | "browse-root" | "browse-extra" | "browse-exclude" | "browse-theme"
            | "browse-themes" | "browse-app" | "browse-exe" => self.browse(op, w, cx),
            "test" => {
                if let Some(i) = self.selected {
                    let t = &self.trees[i];
                    let target = &t.path;
                    let spec = &self.cfg().commands[arg];
                    self.editing = format!(
                        "{}\n{:?}",
                        spec.program.display(),
                        spec.expanded(target).unwrap_or_default()
                    );
                    self.form(cmd, w, cx)
                } else {
                    self.toast(tr("请先选择一个具体项目"), cx)
                }
            }
            _ => {
                let Some(s) = self.draft.as_mut() else { return };
                match op {
                    "follow" => {
                        s.theme = if s.theme == "跟随系统" {
                            theme::resolve(s, self.dark).0
                        } else {
                            "跟随系统".into()
                        }
                    }
                    "theme" => s.theme = arg.into(),
                    "reset-palette" => {
                        let id = theme::resolve(s, self.dark).0;
                        s.colors.remove(&id);
                    }
                    "repo-type" => {
                        if let Ok([key, value]) = serde_json::from_str::<[String; 2]>(arg) {
                            for t in self
                                .trees
                                .iter()
                                .chain(self.preview_report.iter().flat_map(|r| r.trees.iter()))
                                .filter(|t| t.repository() == key)
                            {
                                s.repo_types.remove(t.local_key());
                            }
                            if value.is_empty() {
                                s.repo_types.remove(&key);
                            } else {
                                s.repo_types.insert(key, value);
                            }
                        }
                    }
                    "remove" => {
                        self.workspace_ui.expanded = None;
                        s.roots.remove(n);
                        s.normalize();
                    }
                    "task-toggle" => s.task_rules[n].enabled = !s.task_rules[n].enabled,
                    "task-up" if n > 0 => s.task_rules.swap(n, n - 1),
                    "task-down" if n + 1 < s.task_rules.len() => s.task_rules.swap(n, n + 1),
                    "task-remove" => {
                        s.task_rules.remove(n);
                    }
                    "locations" => {
                        self.expanded_project = if self.expanded_project == arg {
                            String::new()
                        } else {
                            arg.into()
                        }
                    }
                    "delrule" => {
                        s.rules.remove(arg);
                    }
                    "delcmd" => {
                        s.commands.remove(arg);
                        s.mappings.retain(|_, v| v != arg);
                        s.repo_apps.retain(|_, v| v != arg);
                    }
                    "pref" => {
                        let (key, id) = arg.split_once(':').unwrap_or((arg, ""));
                        let val = id.parse::<usize>().unwrap_or_default();
                        match key {
                            "ui-language" => {
                                s.language = if val == 1 {
                                    Language::English
                                } else {
                                    Language::Chinese
                                }
                            }
                            "surface" => s.task_view = val == 0,
                            "group" => s.group = val,
                            "density" => s.density = val,
                            "sidebar" => {
                                s.task_tab = val == 1;
                                s.iteration_tab = val == 2;
                            }
                            "task-groups" => s.by_iteration = val == 1,
                            "resume-last" => s.resume.last = !s.resume.last,
                            "resume-changed" => s.resume.changed = !s.resume.changed,
                            "resume-record" => s.resume.record = !s.resume.record,
                            "resume-folder" => s.resume.folder = !s.resume.folder,
                            "resume-terminal" => s.resume.terminal = !s.resume.terminal,
                            "resume-links" => s.resume.links = !s.resume.links,
                            "time" => s.change_basis(val == 1),
                            "zoom" => s.zoom = ZOOMS[val],
                            "prefix" => s.prefix = !s.prefix,
                            "discover-sessions" => s.discover_sessions = !s.discover_sessions,
                            "source" if val < 3 => s.ai.enabled[val] = !s.ai.enabled[val],
                            "hook" if val < 2 => s.ai.hooks[val] = !s.ai.hooks[val],
                            "codex-client" => s.ai.codex_cli = val == 1,
                            "claude-client" => s.ai.claude_desktop = val == 1,
                            "terminal-app" => s.ai.system_terminal = val == 1,
                            "terminal-mode" => s.ai.new_window = val == 1,
                            "reuse" => s.ai.reuse = !s.ai.reuse,
                            "task-title" => s.ai.title = !s.ai.title,
                            "shortcuts" => s.shortcuts = !s.shortcuts,
                            "nested" => s.nested = !s.nested,
                            "nested-depth" => s.nested_depth = NESTED_DEPTHS[val],
                            "automatic" => s.automatic = !s.automatic,
                            "linked" => s.linked = !s.linked,
                            "widths" => s.widths = LANES,
                            "panes" => {
                                let defaults = Settings::default();
                                s.side = defaults.side;
                                s.info = defaults.info;
                            }
                            "reset" => match self.tab {
                                0 => s.reset_general(),
                                1 => {
                                    s.theme = "跟随系统".into();
                                    s.colors.clear();
                                    s.zoom = 100;
                                    s.density = 1;
                                }
                                2 => {
                                    s.linked = true;
                                    s.nested = true;
                                    s.nested_depth = 4;
                                    s.automatic = true;
                                    s.exclusions.clear();
                                }
                                3 if self.project_tab => {
                                    s.repo_types.clear();
                                    s.repo_apps.clear();
                                }
                                3 => s.mappings.clear(),
                                4 => {
                                    s.prefix = true;
                                    s.resume = Default::default();
                                    s.task_rules = Settings::default().task_rules;
                                }
                                6 => s.shortcuts = true,
                                7 => {
                                    s.discover_sessions = true;
                                    s.ai = Default::default();
                                }
                                _ => (),
                            },
                            _ => (),
                        }
                    }
                    _ => (),
                }
                self.refresh_language(w, cx);
                if op == "remove"
                    || matches!(cmd, "pref:linked" | "pref:nested")
                    || cmd.starts_with("pref:nested-depth:")
                    || cmd == "pref:reset" && self.tab == 2
                {
                    self.preview_scope(cx)
                }
            }
        }
    }
}
