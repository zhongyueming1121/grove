use super::view::*;
use super::*;
impl Grove {
    pub(super) fn sub(&self, s: impl Into<String>) -> Div {
        text(s)
            .text_color(rgb(self.pal[3]))
            .text_size(self.unit(11.5))
            .font_weight(FontWeight::SEMIBOLD)
            .mt(self.unit(9.))
            .flex_none()
    }
    pub(super) fn field(&self, i: usize) -> Div {
        div().w_full().flex_none().child(
            Input::new(&self.fields[i])
                .id(("field", i))
                .small()
                .cleanable(true),
        )
    }
    fn items(&self) -> Vec<(String, String, bool)> {
        let s = self.cfg();
        let f = &self.filter;
        let mut items = vec![];
        let mut add = |k: &str, v: &str, on: bool| items.push((k.to_owned(), v.to_owned(), on));
        match &self.panel {
            Panel::Menu("period") => {
                for (k, v) in [tr("最近提交"), tr("创建时间")].iter().enumerate() {
                    add(&format!("basis:{k}"), v, s.created == (k == 1))
                }
                for (k, p) in [Period::All, Period::Week, Period::Month, Period::Unknown]
                    .iter()
                    .enumerate()
                {
                    add(&format!("range:{k}"), p.title(), *p == f.period)
                }
                add(
                    "form:date",
                    tr("自定义时间段…"),
                    matches!(f.period, Period::Between(..)),
                )
            }
            Panel::Menu("groups") if f.task_view() => {
                add("iteration-groups:0", tr("平铺任务"), !s.by_iteration);
                add("iteration-groups:1", tr("按迭代分组"), s.by_iteration);
                add("only-changed", tr("只显示有改动的项目"), f.changed_only);
                add("expand-all", tr("展开全部"), false);
                add("collapse-all", tr("折叠全部"), false);
            }
            Panel::Menu("groups") => {
                for (i, g) in GROUPS.iter().enumerate() {
                    add(&format!("group:{i}"), tr(g), s.group == i)
                }
            }
            Panel::Menu("sort") => {
                for (i, g) in SORTS.iter().enumerate() {
                    let g = tr(g);
                    if f.task_view() && (1..=4).contains(&i) || !f.task_view() && i >= 7 {
                        continue;
                    }
                    add(
                        &format!("sort:{i}"),
                        &format!(
                            "{g}{}",
                            if f.active_sort(s) != i {
                                ""
                            } else if s.desc {
                                "  ↓"
                            } else {
                                "  ↑"
                            }
                        ),
                        f.active_sort(s) == i,
                    )
                }
            }
            Panel::Menu("languages") => {
                add("lang:", tr("全部语言"), f.lang.is_empty());
                for lang in self
                    .trees
                    .iter()
                    .map(|t| t.language(s))
                    .collect::<BTreeSet<_>>()
                {
                    add(
                        &format!("lang:{lang}"),
                        i18n::project_type(lang),
                        f.lang == lang,
                    )
                }
            }
            Panel::Menu("iterations") => {
                add("iteration:", tr("全部迭代"), f.iteration.is_empty());
                for val in self
                    .trees
                    .iter()
                    .map(|t| t.iteration(s.prefix).0)
                    .collect::<BTreeSet<_>>()
                {
                    let v = if val.is_empty() { "—" } else { val };
                    add(&format!("iteration:{v}"), v, f.iteration == v)
                }
            }
            Panel::Menu("crumbs") => {
                add("home", tr(SCOPES[f.scope]), false);
                if let Some(i) = self.selected {
                    let t = &self.trees[i];
                    if !t.task_key().is_empty() {
                        add("crumbtask", &t.task_title, false)
                    }
                    add("crumbrepo", &t.repo, false);
                    add("path", &name(&t.path), false)
                }
            }
            Panel::Apps(_) => {
                add("browse-app", tr("浏览本地应用…"), false);
                if self.draft.is_some() {
                    add("use:", tr("恢复默认关联"), false)
                }
                let typed = self.field_values[0].trim();
                let path = Path::new(typed);
                if path.is_absolute()
                    && path
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case(launcher::APP_EXT))
                {
                    add(
                        "local-app",
                        &tr_format!("使用 {}", "Use {}", name(path)),
                        false,
                    );
                }
                let query = typed.to_lowercase();
                let choices = self
                    .app_list
                    .keys()
                    .chain(s.commands.keys())
                    .map(String::as_str)
                    .chain([
                        launcher::FILE_MANAGER,
                        "IntelliJ IDEA",
                        "GoLand",
                        "WebStorm",
                        "CLion",
                        "Visual Studio Code",
                        "Cursor",
                        "Zed",
                        "Sublime Text",
                        if cfg!(windows) {
                            "Visual Studio"
                        } else {
                            "Xcode"
                        },
                        "PyCharm",
                        "RustRover",
                    ])
                    .collect::<BTreeSet<_>>();
                for name in choices
                    .into_iter()
                    .filter(|a| i18n::app_name(a).to_lowercase().contains(&query))
                {
                    add(&format!("use:{name}"), &i18n::app_name(name), false)
                }
            }
            _ => (),
        }
        items
    }
    fn quick_option(&self, k: usize, i: usize, cx: &Cx) -> Div {
        let cfg = self.cfg();
        let t = &self.trees[i];
        let it = t.iteration(cfg.prefix).0;
        let label = format!(
            "{}   {}  /  {}",
            if it.is_empty() { "—" } else { it },
            t.title(),
            t.repo
        );
        row().w_full().h(self.unit(34.)).flex_none().child(
            self.btn(format!("choose:{k}"), label, k == self.menu_index, cx)
                .h(self.unit(29.))
                .w_full()
                .child(flex())
                .child(
                    text(format!(
                        "{}  ·  {}",
                        i18n::project_type(t.language(cfg)),
                        i18n::app_name(cfg.app(t))
                    ))
                    .text_size(self.unit(11.))
                    .max_w(self.unit(175.)),
                ),
        )
    }
    pub(super) fn sheet(&self, cx: &Cx) -> impl IntoElement + use<> {
        let p = self.pal;
        let l = &self.layout;
        let (title, width): (&str, f32) = match &self.panel {
            Panel::None => ("", 0.),
            Panel::Settings | Panel::Actions => unreachable!("{}", tr("专用面板")),
            Panel::Quick => (tr("快速打开"), 610.),
            Panel::About => (tr("关于 Grove"), 335.),
            Panel::Help => (tr("Grove 帮助"), 446.),
            Panel::Label => (tr("标签文件"), 550.),
            Panel::Iteration => (tr("编辑迭代"), 536.),
            Panel::Cleanup => (tr("清理工作树"), 594.),
            Panel::Sessions => (tr("AI 会话"), 576.),
            Panel::Terminals => (tr("任务终端"), 528.),
            Panel::Form(k) if k == "session-link" => (tr("关联 AI 会话"), 490.),
            Panel::Form(k) if k.starts_with("session-name:") => (tr("会话显示名称"), 430.),
            Panel::Apps(_) => (tr("选择应用"), 475.),
            Panel::Errors => (tr("扫描与本地数据"), 560.),
            Panel::Form(_) => (tr("编辑"), 490.),
            Panel::Stale => (tr("旧标签 · 待复核"), 440.),
            Panel::Path => (tr("工作树路径"), 480.),
            Panel::Menu(k) => (
                match *k {
                    "period" => tr("时间依据与范围"),
                    "groups" => tr("展示方式"),
                    "iterations" => tr("迭代"),
                    "languages" => tr("语言"),
                    "sort" => tr("排序方式"),
                    _ => tr("导航层级"),
                },
                275.,
            ),
        };
        let mut card = col()
            .w(self.unit(width.min(l.width - 26.)))
            .max_h(self.unit(l.height - 48.))
            .bg(rgb(p[1]))
            .border_1()
            .border_color(rgb(p[4]))
            .rounded(self.unit(11.))
            .shadow_lg()
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        card = card
            .child(
                row()
                    .h(self.unit(38.))
                    .flex_none()
                    .px(self.unit(12.))
                    .bg(rgb(p[0]))
                    .child(text(title).font_weight(FontWeight::SEMIBOLD))
                    .child(flex())
                    .when(!self.maintenance.removing(), |d| {
                        d.child(self.sym("cancel", "window-close", tr("关闭"), cx))
                    }),
            )
            .child(self.line());
        let mut main = col()
            .flex_shrink(1.)
            .min_h_0()
            .gap(self.unit(6.))
            .p(self.unit(14.));
        if matches!(self.panel, Panel::Apps(_)) {
            main = main.child(self.muted(tr_format!(
                "搜索应用名称，或粘贴 .{} 的完整路径",
                "Search apps or paste the full path to a .{}",
                launcher::APP_EXT
            )));
        }
        if matches!(self.panel, Panel::Quick | Panel::Apps(_)) {
            main = main.child(self.field(0))
        }
        let mut page = col().gap(self.unit(5.)).w_full();
        match &self.panel {
            Panel::About => {
                page = page
                    .items_center()
                    .py(self.unit(14.))
                    .child(img(self.logo.clone()).size(self.unit(76.)))
                    .child(
                        text("Grove")
                            .font_weight(FontWeight::BOLD)
                            .text_size(self.unit(21.))
                            .line_height(self.unit(28.)),
                    )
                    .child(
                        self.btn(
                            "copy-version",
                            tr_format!("版本 {}   ⧉", "Version {}   ⧉", env!("CARGO_PKG_VERSION")),
                            false,
                            cx,
                        )
                        .text_color(rgb(p[3])),
                    )
                    .child(text("All your worktrees, in one place").mt(self.unit(9.)))
                    .child(self.muted("所有工作树，尽在一处"))
            }
            Panel::Help => {
                for (action, label, hint) in [
                    ("quick", tr("快速打开"), "⌘K"),
                    ("settings", tr("设置"), "⌘,"),
                    ("about", tr("关于 Grove"), ""),
                ] {
                    page = page.child(
                        self.btn(action, label, false, cx)
                            .child(flex())
                            .when(self.prefs.shortcuts, |d| {
                                d.child(self.muted(shortcut(hint)))
                            }),
                    )
                }
                page = page.child(self.line())
                    .child(self.sub(tr("键盘操作")))
                    .when(self.prefs.shortcuts, |d| d
                        .child(shortcut(tr("⌘F 搜索　 ⌘R 刷新　 ↑ ↓ 移动　 回车打开")))
                        .child(shortcut(tr("空格收藏任务　 Esc 返回　 ⌘[ 后退　 ⌘] 前进"))))
                    .when(!self.prefs.shortcuts, |d| d
                        .child(tr("↑ ↓ 移动　 回车打开　 Esc 返回"))
                        .child(self.muted(tr("应用快捷键已关闭，可在「设置 → 键盘快捷键」中开启。"))))
                    .child(self.sub(tr("我的任务")))
                    .child(tr("点标题查看任务详情，在顶部收藏或取消收藏。点箭头展开项目。选中任务按回车继续开发。可在任务设置中选择打开内容。"))
                    .child(self.sub(tr("编辑迭代")))
                    .child(tr("点详情中的迭代或铅笔。任务默认选中全部可编辑成员，工作树默认只改当前项。保存只更新本地标签，清除指定后可回退到分支前缀。"))
                    .child(self.sub(tr("交付检查与维护")))
                    .child(tr("在任务详情点「清理…」可查看整组工作树并只读核对 origin。勾选后确认移除，保留分支和任务记录。扫描不到的任务可在「历史任务」中查找。"))
                    .child(self.sub(tr("本次改动")))
                    .child(tr("搜索「有改动」「未提交」或「已提交」，可用空格加上任务名。仅拉取或检出的仓库不计入。提交记录来自本机，切换分支或清理记录后可能不完整。"))
                    .child(self.sub(tr("工作区与扫描")))
                    .child(tr("在设置中添加工作区。智能扫描可找到 Git 登记的目录外工作树。其他工具单独克隆的项目可添加到额外扫描目录。进入扫描详情核对来源。"))
                    .child(self.sub(tr("关联多个 AI 工具")))
                    .child(tr("将额外目录归入同一工作区，为同一任务写入相同的 taskId 和 taskName。在 AI 标签设置中复制通用提示词。Grove 不读取会话内容。"))
            }
            Panel::Label => {
                if let Some(i) = self.selected {
                    let t = &self.trees[i];
                    page = page
                        .child(text("worktree-label.json").font_weight(FontWeight::SEMIBOLD))
                        .child(self.muted(tr_format!(
                            "{} · 只读预览",
                            "{} · Read-only preview",
                            t.tag.status()
                        )))
                        .child(
                            div()
                                .text_size(self.unit(11.))
                                .text_color(rgb(p[3]))
                                .child(display(&t.git.join("worktree-label.json"))),
                        )
                        .child(
                            div()
                                .bg(rgb(p[0]))
                                .rounded(self.unit(6.))
                                .p(self.unit(12.))
                                .font_family(if cfg!(windows) { "Consolas" } else { "Menlo" })
                                .text_size(self.unit(11.5))
                                .child(self.label_text.clone()),
                        );
                }
            }
            Panel::Iteration => page = self.iteration_page(page, cx),
            Panel::Cleanup => page = self.cleanup_page(page, cx),
            Panel::Sessions => page = self.session_page(page, cx),
            Panel::Terminals => page = self.terminal_page(page, cx),
            Panel::Form(kind) => page = self.form_page(page, kind, cx),
            Panel::Quick => {
                let mut summary = vec![tr_format!("{} 个工作树", "{} worktrees", self.quick.len())];
                if self.filter.period != Period::All {
                    summary.push(self.filter.period.title().into());
                }
                for v in [
                    self.filter.iteration.as_str(),
                    i18n::project_type(&self.filter.lang),
                ] {
                    if !v.is_empty() {
                        summary.push(v.to_owned());
                    }
                }
                main = main.child(
                    self.muted(summary.join("  ·  "))
                        .id("quick-count")
                        .aria_label(self.quick.len().to_string())
                        .test_support(),
                );
                if self.quick.is_empty() {
                    page = page.child(self.muted(
                        if self.scan.is_some() && searches_changes(&self.field_values[0]) {
                            tr("正在检查工作树改动…")
                        } else {
                            tr("没有匹配的工作树")
                        },
                    ))
                }
            }
            Panel::Errors => {
                page = page.child(self.status.label());
                for e in &self.errors {
                    page = page.child(e.clone())
                }
                page = page.child(self.btn("retry", tr("重新扫描"), true, cx))
            }
            Panel::Stale => {
                if let Some(i) = self.selected
                    && let Tag::Stale(old) = &self.trees[i].tag
                {
                    page = page
                        .child(old.name.clone())
                        .child(old.purpose.clone())
                        .child(old.features.join(" · "))
                        .child(old.reference.clone())
                        .child(self.btn("repair", tr("复制补标指令"), false, cx))
                }
            }
            Panel::Path => {
                if let Some(i) = self.selected {
                    page = page
                        .child(self.trees[i].id())
                        .child(self.btn("copy", tr("复制路径"), false, cx))
                        .child(self.btn("reveal", tr(launcher::REVEAL), false, cx))
                        .child(self.btn("locate", tr("定位当前行"), false, cx))
                }
            }
            _ => {
                for (k, v, on) in self.items() {
                    page = page.child(
                        self.btn(k, v, false, cx)
                            .h(self.unit(28.))
                            .flex_none()
                            .child(flex())
                            .when(on, |d| d.child(icon("check", p[5], l.z))),
                    )
                }
            }
        }
        let mut scroller = col()
            .id("sheet-content")
            .track_scroll(&self.sheet_scroll)
            .min_h_0()
            .max_h(self.unit((l.height - 190.).clamp(112., 440.)))
            .overflow_y_scroll();
        if self.panel == Panel::Quick && !self.quick.is_empty() {
            let h = (l.height - 190.)
                .clamp(78., 440.)
                .min(self.quick.len() as f32 * 34.);
            main = main.child(
                uniform_list(
                    "quick-results",
                    self.quick.len(),
                    cx.processor(|v, range: std::ops::Range<usize>, _, cx| {
                        range
                            .filter_map(|k| v.quick.get(k).map(|&i| v.quick_option(k, i, cx)))
                            .collect::<Vec<_>>()
                    }),
                )
                .track_scroll(&self.quick_scroll)
                .w_full()
                .h(self.unit(h))
                .min_h_0(),
            );
        } else {
            scroller = scroller.child(page.flex_none());
            main = main.child(scroller);
        }
        card = card.child(main);
        if self.panel == Panel::Iteration {
            card = card.child(self.line()).child(self.iteration_footer(cx));
        }
        if self.panel == Panel::Cleanup {
            card = card.child(self.line()).child(self.cleanup_footer(cx));
        }
        if matches!(self.panel, Panel::Label | Panel::Form(_)) {
            let label = self.panel == Panel::Label;
            card = card.child(self.line()).child(
                row()
                    .flex_none()
                    .h(self.unit(46.))
                    .px(self.unit(14.))
                    .gap(self.unit(8.))
                    .when(label, |d| {
                        d.child(self.btn("repair", tr("复制补标指令"), false, cx))
                    })
                    .child(flex())
                    .when(!label, |d| {
                        d.child(self.btn("escape", tr("取消"), false, cx))
                    })
                    .child(
                        self.btn(
                            if label { "escape" } else { "apply" },
                            if label { tr("完成") } else { tr("确定") },
                            true,
                            cx,
                        )
                        .px(self.unit(20.)),
                    ),
            );
        }
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x0e101845))
            .id("overlay")
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, _, w, cx| v.act("cancel", w, cx)),
            )
            .child(card)
    }
}
