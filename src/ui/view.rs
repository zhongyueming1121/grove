use super::*;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme, Theme, ThemeMode};
use std::collections::BTreeMap;

const TREE_INSET: f32 = 10.;
struct Item {
    key: String,
    title: String,
    search: String,
    count: usize,
}
pub(super) struct Facets {
    counts: [usize; SCOPES.len()],
    items: [Vec<Item>; 2],
    versions: Vec<Item>,
}
impl Facets {
    fn rows(&self, tasks: bool, versions: bool) -> &[Item] {
        if versions {
            &self.versions
        } else {
            &self.items[usize::from(tasks)]
        }
    }
}

impl Grove {
    fn facets(&self) -> &Facets {
        self.facets.get_or_init(|| {
            let s = self.cfg();
            let mut counts = [0usize; SCOPES.len()];
            let mut tasks_seen = BTreeSet::new();
            for t in &self.trees {
                counts[0] += 1;
                counts[UNLABELED] += usize::from(t.tag.valid().is_none());
                counts[DETACHED] += usize::from(t.branch.is_empty());
                if t.task_key().is_empty() {
                    counts[UNASSIGNED] += 1;
                } else if tasks_seen.insert(t.task_key()) {
                    let info = s.task_info.get(&t.task_identity);
                    counts[TASKS] += 1;
                    counts[FAVORITE_TASKS] += usize::from(s.task_stars.contains(&t.task_identity));
                    counts[RECENT_TASKS] +=
                        usize::from(info.is_some_and(|m| m.edited > 0 || m.last_open > 0));
                }
            }
            let live = BTreeSet::from_iter(self.trees.iter().map(|t| &t.task_identity));
            counts[HISTORY] = s.history.keys().filter(|id| !live.contains(id)).count();
            let mut versions = BTreeMap::<&str, BTreeSet<&str>>::new();
            for t in &self.trees {
                if t.task_key().is_empty() {
                    continue;
                }
                let it = t.iteration(s.prefix).0;
                versions
                    .entry(if it.is_empty() { "—" } else { it })
                    .or_default()
                    .insert(t.task_key());
            }
            let mut entries: Vec<_> = versions.into_iter().collect();
            entries.sort_by(|a, b| {
                (a.0 == "—")
                    .cmp(&(b.0 == "—"))
                    .then_with(|| natural(b.0, a.0))
            });

            let items = [false, true].map(|tasks| {
                sidebar_items(&self.trees, tasks, "")
                    .into_iter()
                    .map(|item| Item {
                        key: item.key.into(),
                        title: item.title.into(),
                        search: format!("{} {}", item.title, item.key).to_lowercase(),
                        count: item.count,
                    })
                    .collect()
            });
            Facets {
                counts,
                items,
                versions: entries
                    .into_iter()
                    .map(|(key, ids)| {
                        let title = if key == "—" {
                            tr("未指定迭代")
                        } else {
                            key
                        };
                        Item {
                            key: key.to_owned(),
                            title: title.to_owned(),
                            search: title.to_lowercase(),
                            count: ids.len(),
                        }
                    })
                    .collect(),
            }
        })
    }
}

struct SidebarItem<'a> {
    key: &'a str,
    title: &'a str,
    count: usize,
    latest: Option<i64>,
}

fn sidebar_items<'a>(trees: &'a [Tree], tasks: bool, query: &str) -> Vec<SidebarItem<'a>> {
    let mut items = BTreeMap::new();
    let query = query.to_lowercase();
    for t in trees {
        let (key, title) = if tasks {
            (t.task_key(), t.task_title.as_str())
        } else {
            (t.repository(), t.repo_label())
        };
        if key.is_empty() {
            continue;
        }
        let item = items.entry(key).or_insert(SidebarItem {
            key,
            title,
            count: 0,
            latest: None,
        });
        item.count += 1;
        item.latest = item.latest.max(t.changed);
    }
    let mut items: Vec<_> = items
        .into_values()
        .filter(|item| {
            query.is_empty()
                || format!("{} {}", item.title, item.key)
                    .to_lowercase()
                    .contains(&query)
        })
        .collect();
    // Stable sort retains task key order for equal timestamps and titles.
    items.sort_by(|a, b| {
        if tasks {
            b.latest
                .cmp(&a.latest)
                .then_with(|| natural(a.title, b.title))
        } else {
            natural(a.title, b.title)
        }
    });
    items
}
pub(super) fn row() -> Div {
    div().flex().flex_row().items_center()
}
pub(super) fn col() -> Div {
    div().flex().flex_col()
}
pub(super) fn text(s: impl Into<String>) -> Div {
    div().min_w_0().truncate().child(s.into())
}
pub(super) fn flex() -> Div {
    div().flex_1().min_w_0()
}
pub(super) fn icon(n: &str, color: u32, z: f32) -> Svg {
    svg()
        .path(format!("icons/{n}.svg"))
        .size(px(14. * z))
        .flex_none()
        .text_color(rgb(color))
}
impl Layout {
    fn make(v: &Grove, w: &Window) -> Self {
        let s = v.cfg();
        let z = s.zoom as f32 / 100.;
        let width = f32::from(w.viewport_size().width) / z;
        let height = f32::from(w.viewport_size().height) / z;
        if v.batch.is_some() {
            Self::fit(
                s,
                width,
                height,
                if width < 760. {
                    Some(false)
                } else {
                    v.show_side
                },
                Some(false),
            )
        } else {
            Self::fit(s, width, height, v.show_side, v.show_info)
        }
    }
    fn fit(s: &Settings, width: f32, height: f32, side: Option<bool>, info: Option<bool>) -> Self {
        let z = s.zoom as f32 / 100.;
        // Keep at least 350 logical points for the table. At very high zoom
        // the side panel floats over the list instead of squeezing its actions.
        let mut left = if side.unwrap_or(width >= 1030.) {
            s.side.min((width * 0.32).max(175.))
        } else {
            0.
        };
        let mut right = if info.unwrap_or(width > 740.) {
            s.info.min((width * 0.44).max(268.))
        } else {
            0.
        };
        if left > 0. && right > 0. && width < 350. + 148. + 238. {
            if side == Some(true) && info != Some(true) {
                right = 0.
            } else {
                left = 0.
            }
        }
        let overlay =
            (left > 0. || right > 0.) && width < 350. + if right > 0. { 238. } else { 148. };
        if overlay {
            if right > 0. {
                right = s.info.min(width - 32.);
            }
            if left > 0. {
                left = s.side.min(width - 32.);
            }
        } else {
            let remaining = width - 350.;
            left = left.min((remaining - right.min(238.)).max(0.));
            right = right.min((remaining - left).max(0.));
        }
        let avail = width - if overlay { 0. } else { left + right } - TREE_INSET - 5.;
        let mut ids = vec![0, 1, 2, 3, 4, 5];
        for (id, limit) in [(3, 490.), (2, 402.), (4, 318.), (5, 220.)] {
            if avail < limit {
                ids.retain(|v| *v != id)
            }
        }
        let mut columns = vec![];
        let mut free = avail;
        for &id in &ids {
            free -= MIN_WIDTH[id]
        }
        let weights = ids
            .iter()
            .map(|&i| s.widths[i] - MIN_WIDTH[i])
            .sum::<f32>()
            .max(1.);
        for i in ids {
            columns.push((
                i,
                MIN_WIDTH[i] + (s.widths[i] - MIN_WIDTH[i]) * free.max(0.) / weights,
            ))
        }
        Self {
            z,
            width,
            height,
            left,
            right,
            overlay,
            columns,
            row: [23., 27., 31.][s.density],
        }
    }
}
impl Grove {
    pub(super) fn change_badge(&self, t: &Tree, selected: bool, id: String) -> Option<AnyElement> {
        let label = t.changes.badge()?;
        let color = if selected {
            self.pal[8]
        } else if t.changes.has_pending() {
            self.pal[11]
        } else {
            self.pal[10]
        };
        let detail = t.changes.detail();
        Some(
            text(label)
                .flex_none()
                .px(self.unit(4.))
                .rounded(self.unit(3.))
                .text_size(self.unit(10.5))
                .line_height(self.unit(16.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(color))
                .bg(rgb(color).opacity(0.12))
                .id(SharedString::from(id))
                .aria_label(detail.clone())
                .tooltip(move |w, cx| Tooltip::new(detail.clone()).build(w, cx))
                .test_support()
                .into_any_element(),
        )
    }
    pub(super) fn unit(&self, n: f32) -> Pixels {
        px(n * self.layout.z)
    }
    pub(super) fn muted(&self, label: impl Into<String>) -> Div {
        text(label)
            .text_color(rgb(self.pal[3]))
            .text_size(self.unit(11.5))
    }
    pub(super) fn btn<A: Into<String>, B: Into<String>>(
        &self,
        id: A,
        label: B,
        active: bool,
        cx: &Cx,
    ) -> impl IntoElement + Styled + ParentElement + use<A, B> {
        let id = id.into();
        let label = label.into();
        let p = self.pal;
        row()
            .id(SharedString::from(id.clone()))
            .aria_label(label.clone())
            .px(self.unit(7.))
            .h(self.unit(24.))
            .rounded(self.unit(5.))
            .gap(self.unit(5.))
            .cursor_pointer()
            .when(active, |d| d.bg(rgb(p[7])).text_color(rgb(p[8])))
            .when(!active, |d| {
                d.hover(move |d| d.bg(rgb(p[4])).text_color(rgb(p[2])))
            })
            .on_click(cx.listener(move |v, _, w, cx| {
                cx.stop_propagation();
                v.act(&id, w, cx)
            }))
            .child(text(label))
            .test_support()
    }
    pub(super) fn sym(
        &self,
        id: &str,
        img: &str,
        label: &str,
        cx: &Cx,
    ) -> impl IntoElement + use<> {
        let p = self.pal;
        let cmd = id.to_owned();
        row()
            .id(SharedString::from(cmd.clone()))
            .aria_label(label.to_owned())
            .cursor_pointer()
            .size(self.unit(25.))
            .justify_center()
            .rounded(self.unit(5.))
            .hover(move |d| d.bg(rgb(p[4])))
            .on_click(cx.listener(move |v, _, w, cx| {
                cx.stop_propagation();
                v.act(&cmd, w, cx)
            }))
            .child(icon(img, p[3], self.layout.z))
            .test_support()
    }
    pub(super) fn line(&self) -> Div {
        div().h(px(1.)).w_full().flex_none().bg(rgb(self.pal[4]))
    }
    fn header(&self, cx: &Cx) -> Div {
        let l = &self.layout;
        let p = self.pal;
        let mut bar = row()
            .flex_none()
            .h(self.unit(41.).max(px(39.)))
            .pl(px(if cfg!(windows) { 10. } else { 82. }))
            .pr(self.unit(10.))
            .gap(self.unit(3.))
            .border_b_1()
            .border_color(rgb(p[4]))
            .bg(rgb(p[0]));
        if !cfg!(windows) && l.width > 700. {
            bar = bar
                .child(img(self.logo.clone()).size(self.unit(22.)))
                .child(
                    text("Grove")
                        .font_weight(FontWeight::SEMIBOLD)
                        .mr(self.unit(8.)),
                )
        }
        bar = bar
            .child(self.sym("side", "panel-left", tr("切换侧栏"), cx))
            .child(self.sym("back", "chevron-left", tr("后退"), cx))
            .child(self.sym("forward", "chevron-right", tr("前进"), cx));
        let mut crumbs = row()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .window_control_area(WindowControlArea::Drag);
        if l.width < 935. {
            crumbs = crumbs.child(self.sym("crumbs", "ellipsis", tr("导航层级"), cx))
        } else {
            crumbs = crumbs.child(self.btn("home", tr(SCOPES[self.filter.scope]), false, cx))
        }
        if let Some(t) = self
            .trees
            .iter()
            .find(|t| !self.active_task.is_empty() && t.task_identity == self.active_task)
        {
            crumbs = crumbs
                .child(icon("chevron-right", p[3], l.z))
                .child(text(&t.task_title).font_weight(FontWeight::SEMIBOLD));
        } else if let Some(i) = self.selected {
            let t = &self.trees[i];
            if l.width >= 1050.
                && (self.cfg().group == 0 || self.filter.task_view())
                && !t.task_key().is_empty()
            {
                crumbs = crumbs.child(icon("chevron-right", p[3], 0.8)).child(
                    self.btn("crumbtask", &t.task_title, false, cx)
                        .max_w(self.unit(155.)),
                )
            }
            if l.width >= 935. {
                crumbs = crumbs.child(icon("chevron-right", p[3], 0.8)).child(
                    self.btn("crumbrepo", t.repo_label(), false, cx)
                        .max_w(self.unit(162.)),
                )
            }
            if l.width >= 630. {
                crumbs = crumbs.child(icon("chevron-right", p[3], 0.8)).child(
                    self.btn("path", name(&t.path), false, cx)
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(icon("chevron-down", p[3], self.layout.z * 0.8)),
                )
            }
        }
        // Leave room for the full Ctrl+F hint at 150% in the smallest
        // Windows client area. The breadcrumb can collapse to its menu.
        let min_search = if cfg!(windows) { 128. } else { 104. };
        bar.child(crumbs)
            .child(
                div()
                    .w(self.unit((l.width * 0.245).clamp(min_search, 306.)))
                    .child(
                        Input::new(&self.search)
                            .id("search")
                            .aria_label(tr("搜索工作树"))
                            .small()
                            .cleanable(true),
                    ),
            )
            .child(self.sym(
                "refresh",
                if self.scan.is_some() {
                    "square"
                } else {
                    "refresh-cw"
                },
                if self.scan.is_some() {
                    tr("停止扫描")
                } else {
                    tr("刷新")
                },
                cx,
            ))
            .child(self.sym("info", "panel-right", tr("工作树详情"), cx))
            .child(self.sym("settings", "settings", tr("设置"), cx))
    }
    fn facet_row(&self, item: &Item, tasks: bool, versions: bool, cx: &Cx) -> AnyElement {
        let (prefix, selected) = if versions {
            ("by-version", &self.filter.iteration)
        } else if tasks {
            ("facet", &self.filter.task)
        } else {
            ("facet", &self.filter.repo)
        };
        self.btn(format!("{prefix}:{}", item.key), &item.title, false, cx)
            .when(*selected == item.key, |d| d.bg(rgb(self.pal[4])))
            .flex_none()
            .child(flex())
            .child(self.muted(item.count.to_string()).flex_none())
            .into_any_element()
    }
    fn sidebar(&self, cx: &Cx) -> Div {
        let p = self.pal;
        let tasks = self.temporary_tab.unwrap_or(self.cfg().task_tab);
        let versions = self.temporary_tab.is_none() && self.cfg().iteration_tab;
        let mut side = col()
            .flex_none()
            .w(self.unit(self.layout.left - 3.))
            .h_full()
            .bg(rgb(p[0]))
            .p(self.unit(7.))
            .gap(self.unit(3.))
            .overflow_hidden();
        let facets = self.facets();
        let counts = facets.counts;
        let query = self.side_q.to_lowercase();
        for i in [
            TASKS,
            FAVORITE_TASKS,
            RECENT_TASKS,
            HISTORY,
            0,
            UNASSIGNED,
            UNLABELED,
            DETACHED,
        ] {
            if i == 0 {
                side = side.child(self.line());
            }
            let title = &tr(SCOPES[i]);
            let n = counts[i];
            let active = self.filter.scope == i
                && self.filter.repo.is_empty()
                && self.filter.task.is_empty();
            let cmd = format!("scope:{i}");
            side = side.child(
                row()
                    .id(SharedString::from(cmd.clone()))
                    .aria_label(title.to_string())
                    .h(self.unit(27.))
                    .flex_none()
                    .px(self.unit(7.))
                    .gap(self.unit(8.))
                    .rounded(self.unit(5.))
                    .cursor_pointer()
                    .when(active, |d| d.bg(rgb(p[4])))
                    .hover(move |d| d.bg(rgb(p[4])))
                    .child(icon(
                        [
                            "grid-2x2",
                            "file-text",
                            "network",
                            "folder",
                            "layers",
                            "star-fill",
                            "rotate-cw",
                            "file-text",
                        ][i],
                        if active { p[5] } else { p[3] },
                        self.layout.z,
                    ))
                    .child(text(*title))
                    .child(flex())
                    .child(self.muted(n.to_string()))
                    .on_click(cx.listener(move |v, _, w, cx| v.act(&cmd, w, cx)))
                    .test_support(),
            )
        }
        side = side
            .child(div().my(self.unit(5.)).child(self.line()))
            .child(
                row()
                    .gap(self.unit(4.))
                    .child(
                        self.btn("repos", tr("仓库"), !tasks && !versions, cx)
                            .flex_1()
                            .justify_center(),
                    )
                    .child(
                        self.btn("iteration-tab", tr("迭代"), versions, cx)
                            .flex_1()
                            .justify_center(),
                    )
                    .child(
                        self.btn("tasks", tr("任务"), tasks && !versions, cx)
                            .flex_1()
                            .justify_center(),
                    ),
            )
            .child(
                div().my(self.unit(3.)).child(
                    Input::new(&self.side_search)
                        .id("side-filter")
                        .small()
                        .cleanable(true),
                ),
            );
        let short = self.layout.height < 515.;
        let items = facets.rows(tasks, versions);
        // Short windows scroll the entire sidebar. A normal window has a
        // dedicated viewport, so construct only the visible facet buttons.
        if !short {
            let hits: Option<Vec<_>> = (!query.is_empty()).then(|| {
                items
                    .iter()
                    .enumerate()
                    .filter_map(|(i, item)| item.search.contains(&query).then_some(i))
                    .collect()
            });
            let count = hits.as_ref().map_or(items.len(), Vec::len);
            let handle = UniformListScrollHandle::new();
            handle.0.borrow_mut().base_handle = self.side_scroll.clone();
            return side.child(
                uniform_list(
                    "facets",
                    count,
                    cx.processor(move |v, range: std::ops::Range<usize>, _, cx| {
                        let items = v.facets().rows(tasks, versions);
                        range
                            .filter_map(|n| {
                                let index = hits.as_ref().map_or(n, |h| h[n]);
                                items
                                    .get(index)
                                    .map(|item| v.facet_row(item, tasks, versions, cx))
                            })
                            .collect::<Vec<_>>()
                    }),
                )
                .track_scroll(&handle)
                .flex_1()
                .min_h_0()
                .w_full(),
            );
        }
        let list = col().id("facets").flex_none().children(
            items
                .iter()
                .filter(|item| item.search.contains(&query))
                .map(|item| self.facet_row(item, tasks, versions, cx)),
        );
        col()
            .w(self.unit(self.layout.left - 3.))
            .h_full()
            .flex_none()
            .bg(rgb(p[0]))
            .child(
                col()
                    .id("short-side")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(side.h_auto().flex_none().child(list)),
            )
    }
    fn separator(&self, i: usize, next: usize, cx: &Cx) -> impl IntoElement + use<> {
        let p = self.pal;
        div()
            .id(SharedString::from(format!("resize-{i}")))
            .aria_label(tr_format!("调整宽度 {i}", "Resize {i}"))
            .w(self.unit(if i >= 6 { 3. } else { 7. }))
            .h_full()
            .flex_none()
            .cursor_col_resize()
            .flex()
            .justify_center()
            .when(i >= 6, |d| d.bg(rgb(p[0])))
            .hover(move |d| d.bg(rgb(p[5])))
            .child(div().w(px(1.)).h_full().bg(rgb(p[4])))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, e: &MouseDownEvent, w, cx| {
                    w.focus(&v.focus, cx);
                    cx.stop_propagation();
                    v.divider = Some(i);
                    if e.click_count >= 2 {
                        v.reset_width(i, next);
                        v.save()
                    } else {
                        v.begin_drag(i, next, e.position.x)
                    }
                    cx.notify()
                }),
            )
            .test_support()
    }
    fn table(&self, cx: &Cx) -> Div {
        if let Some(batch) = &self.batch {
            return self.batch_table(batch, cx);
        }
        let l = &self.layout;
        let p = self.pal;
        let f = &self.filter;
        let cfg = self.cfg();
        let mut top = row()
            .h(self.unit(35.))
            .flex_none()
            .px(self.unit(8.))
            .gap(self.unit(2.));
        let available = l.width - if l.overlay { 0. } else { l.left + l.right };
        let mut switch = row()
            .flex_none()
            .p(self.unit(2.))
            .rounded(self.unit(6.))
            .bg(rgb(p[0]));
        let total = self.trees.len();
        let tasks = self.facets().counts[TASKS];
        for (id, title, n, on) in [
            ("surface:tasks", tr("任务"), tasks, f.task_view()),
            ("surface:trees", tr("工作树"), total, !f.task_view()),
        ] {
            switch = switch.child(
                self.btn(id, title, false, cx)
                    .h(self.unit(21.))
                    .px(self.unit(if available > 560. { 9. } else { 5. }))
                    .text_size(self.unit(12.))
                    .when(on, |d| d.bg(rgb(p[4])).font_weight(FontWeight::SEMIBOLD))
                    .when(!on, |d| d.text_color(rgb(p[3])))
                    .when(available > 560., |d| {
                        d.child(self.muted(n.to_string()).text_size(self.unit(10.5)))
                    }),
            );
        }
        top = top.child(switch).child(flex());
        if f.task_view() && (available > 747. || f.changed_only) {
            top = top.child(self.btn(
                "only-changed",
                if f.changed_only {
                    tr("只看改动 ×")
                } else {
                    tr("只看改动")
                },
                f.changed_only,
                cx,
            ));
        }
        if f.task_view() {
            let opts = std::iter::once(tr("全部状态"))
                .chain(PHASES.map(tr))
                .enumerate()
                .map(|(i, v)| (format!("phase-filter:{i}"), v.into()))
                .collect();
            top = top.child(self.dropdown(
                "phases",
                opts,
                f.phase.map_or(0, |i| i + 1),
                if i18n::english() && f.phase.is_some() && available > 700. {
                    108.
                } else if available > 630. {
                    88.
                } else {
                    65.
                },
                cx,
            ));
        }
        for (cmd, label, active) in [
            (
                "period",
                if f.period == Period::All {
                    if cfg.created {
                        tr("创建时间")
                    } else {
                        tr("最近提交")
                    }
                } else {
                    f.period.title()
                },
                f.period != Period::All,
            ),
            (
                "iterations",
                if f.iteration.is_empty() {
                    tr("迭代")
                } else {
                    &f.iteration
                },
                !f.iteration.is_empty(),
            ),
            (
                "languages",
                if f.lang.is_empty() {
                    tr("语言")
                } else {
                    i18n::project_type(&f.lang)
                },
                !f.lang.is_empty(),
            ),
            (
                "groups",
                if f.task_view() {
                    tr("展开或折叠任务")
                } else {
                    [tr("按任务"), tr("平铺"), tr("按仓库"), tr("按迭代")][cfg.group]
                },
                false,
            ),
        ] {
            if cmd == "groups" && f.task_view() {
                top = top.child(self.sym("groups", "rows-2", tr("展开或折叠任务"), cx));
                continue;
            }
            let tint = if active { p[5] } else { p[3] };
            let glyph = match cmd {
                "period" => Some("calendar-days"),
                "languages" => Some("list-filter"),
                "groups" => Some("rows-2"),
                _ => None,
            };
            let available = l.width - l.left - l.right;
            top = top.child(
                row()
                    .id(cmd)
                    .aria_label(label.to_owned())
                    .h(self.unit(24.))
                    .min_w_0()
                    .px(self.unit(4.))
                    .gap(self.unit(4.))
                    .rounded(self.unit(4.))
                    .cursor_pointer()
                    .hover(move |d| d.bg(rgb(p[4])))
                    .text_size(self.unit(11.5))
                    .text_color(rgb(tint))
                    .when(available > if i18n::english() { 720. } else { 495. }, |d| {
                        d.children(glyph.map(|g| icon(g, tint, l.z * 0.93)))
                    })
                    .child(text(label))
                    .child(icon("chevron-down", tint, l.z * 0.75))
                    .on_click(cx.listener(move |v, _, w, cx| v.act(cmd, w, cx)))
                    .test_support(),
            );
        }
        top = top.child(self.sym("sort", "arrow-down-wide-narrow", tr("排序"), cx));
        if f.scope != HISTORY && !self.results.rows.is_empty() {
            top = top.child(
                div()
                    .h(self.unit(13.))
                    .w(px(1.))
                    .bg(rgb(p[4]))
                    .mx(self.unit(3.)),
            );
            if available > if i18n::english() { 870. } else { 690. } {
                top = top.child(
                    self.btn("batch-start", tr("批量删除"), false, cx)
                        .text_size(self.unit(11.5))
                        .text_color(rgb(p[3]))
                        .flex_none(),
                );
            } else {
                top = top.child(
                    div()
                        .id("batch-tip")
                        .flex_none()
                        .tooltip(|w, cx| Tooltip::new(tr("批量删除")).build(w, cx))
                        .child(self.sym("batch-start", "trash", tr("批量删除"), cx)),
                );
            }
        }
        let mut header = row()
            .h(self.unit(26.))
            .flex_none()
            .bg(rgb(p[0]))
            .border_y_1()
            .border_color(rgb(p[4]))
            .pl(self.unit(TREE_INSET))
            .overflow_hidden();
        if f.task_view() {
            header = self.task_header(cx)
        } else {
            for (j, &(i, width)) in l.columns.iter().enumerate() {
                let id = if i == 5 && cfg.created { 6 } else { i };
                let arrow = if f.active_sort(cfg) == id {
                    if cfg.desc { " ↓" } else { " ↑" }
                } else {
                    ""
                };
                let next = l.columns.get(j + 1);
                header = header.child(
                    self.btn(
                        format!("sort:{id}"),
                        format!("{}{arrow}", tr(SORTS[id])),
                        false,
                        cx,
                    )
                    .w(self.unit(width - if next.is_some() { 7. } else { 0. }))
                    .px(self.unit(3.))
                    .flex_none()
                    .text_color(rgb(p[3]))
                    .text_size(self.unit(11.5)),
                );
                if let Some(&(n, _)) = next {
                    header = header.child(self.separator(i, n, cx))
                }
            }
        }
        let mut body = col()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .child(top)
            .child(header);
        if let Some(d) = &self.drag
            && let Some(at) = l.columns.iter().position(|(i, _)| *i == d.column)
        {
            let edge = l.columns[..=at].iter().map(|(_, w)| w).sum::<f32>();
            body = body.child(
                div()
                    .absolute()
                    .top(self.unit(35.))
                    .bottom_0()
                    .left(self.unit(TREE_INSET + edge - 3.5))
                    .w(px(1.))
                    .bg(rgb(p[5])),
            );
        }
        if self.results.rows.is_empty() {
            let empty = self.prefs.roots.is_empty();
            if !empty && self.scan.is_some() && (f.changed_only || searches_changes(&f.query)) {
                return body.child(
                    col()
                        .flex_1()
                        .items_center()
                        .justify_center()
                        .gap(self.unit(6.))
                        .child(tr("正在检查工作树改动…"))
                        .child(self.muted(tr("检查完成后会自动显示匹配结果。"))),
                );
            }
            let title = if empty {
                tr("添加你的第一个工作目录")
            } else if self.scan.is_some() {
                tr("正在查找工作树…")
            } else if self.trees.is_empty() {
                tr("未找到工作树")
            } else if f.scope == FAVORITE_TASKS && f.query.is_empty() {
                tr("暂无匹配的收藏任务")
            } else if f.task_view() {
                tr("没有匹配的任务")
            } else {
                tr("没有匹配的工作树")
            };
            return body.child(
                col()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap(self.unit(12.))
                    .child(img(self.logo.clone()).size(self.unit(54.)))
                    .child(
                        text(title)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(self.unit(15.)),
                    )
                    .child(self.muted(if empty {
                        tr("选择包含 Git 仓库的目录，Grove 会自动查找子目录。")
                    } else {
                        if f.scope == FAVORITE_TASKS {
                            tr("点任务标题，在任务详情顶部选择「收藏」。")
                        } else if f.task_view() {
                            tr("切换到工作树视图，可查找未关联的项目。")
                        } else {
                            tr("可调整扫描范围或清除筛选。")
                        }
                    }))
                    .child(self.btn(
                        if empty {
                            "add-root"
                        } else if self.trees.is_empty() {
                            "roots"
                        } else if f.scope == FAVORITE_TASKS {
                            "all-tasks"
                        } else if f.task_view() {
                            "surface:empty-trees"
                        } else {
                            "clear"
                        },
                        if empty {
                            tr("＋  添加目录")
                        } else if self.trees.is_empty() {
                            tr("工作区与扫描")
                        } else if f.scope == FAVORITE_TASKS {
                            tr("查看我的任务")
                        } else if f.task_view() {
                            tr("查看工作树")
                        } else {
                            tr("清除筛选")
                        },
                        true,
                        cx,
                    )),
            );
        }
        if f.task_view() {
            return body.child(self.task_list(cx));
        }
        body = body.child(
            uniform_list(
                "worktrees",
                self.results.rows.len(),
                cx.processor(|v, range: std::ops::Range<usize>, _, cx| {
                    range.map(|n| v.table_row(n, cx)).collect::<Vec<_>>()
                }),
            )
            .track_scroll(&self.scroll)
            .flex_1()
            .min_h_0()
            .w_full(),
        );
        body
    }
    pub(super) fn table_row(&self, n: usize, cx: &Cx) -> AnyElement {
        let l = &self.layout;
        let p = self.pal;
        let cfg = self.cfg();
        let base = row()
            .h(self.unit(l.row))
            .w_full()
            .px(self.unit(5.))
            .overflow_hidden()
            .text_size(self.unit(12.3));
        let Some(item) = self.results.rows.get(n) else {
            return base.into_any_element();
        };
        let i = match item {
            Row::Task(task) => return self.task_row(n, task, false, cx),
            Row::Tree(i) => *i,
            Row::Group(key, num) => {
                let cmd = format!("fold:{key}");
                let folded = self.filter.folded.contains(key);
                return base
                    .id(SharedString::from(format!("group-{n}")))
                    .aria_label(tr_format!("分组 {key}", "Group {key}"))
                    .cursor_pointer()
                    .pl(self.unit(9.))
                    .gap(self.unit(6.))
                    .bg(rgb(p[0]))
                    .child(icon(
                        if folded {
                            "chevron-right"
                        } else {
                            "chevron-down"
                        },
                        p[3],
                        self.layout.z,
                    ))
                    .child(text(key).font_weight(FontWeight::SEMIBOLD))
                    .child(self.muted(num.to_string()))
                    .on_click(cx.listener(move |v, _, w, cx| v.act(&cmd, w, cx)))
                    .test_support()
                    .into_any_element();
            }
        };
        let t = &self.trees[i];
        let on = self.active_task.is_empty() && self.selected == Some(i);
        let mut r = base
            .pl(self.unit(TREE_INSET))
            .id(SharedString::from(format!("tree-{i}")))
            .aria_label(t.title())
            .cursor_pointer()
            .rounded(self.unit(4.))
            .when(on, |d| d.bg(rgb(p[7])).text_color(rgb(p[8])))
            .when(!on, |d| d.hover(move |d| d.bg(rgb(p[4]))))
            .on_click(cx.listener(move |v, e: &ClickEvent, w, cx| {
                v.divider = None;
                w.focus(&v.focus, cx);
                v.choose(i);
                if e.click_count() == 2 {
                    v.act("open", w, cx)
                }
                cx.notify()
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |v, e: &MouseDownEvent, w, cx| {
                    v.choose(i);
                    v.open_actions(Some(e.position), w, cx);
                    cx.notify()
                }),
            );
        if self.filter.task_view() {
            return self.task_member(r, i, on, cx);
        }
        let it = t.iteration(cfg.prefix).0;
        for &(id, width) in &l.columns {
            let val = match id {
                0 => {
                    if it.is_empty() {
                        "—".into()
                    } else {
                        it.to_owned()
                    }
                }
                1 if t.via.is_some() => tr_format!("目录外 · {}", "External · {}", t.title()),
                1 => t.title(),
                2 => t.repo_label().to_owned(),
                3 => t.revision().to_owned(),
                4 => i18n::project_type(t.language(cfg)).to_owned(),
                _ => stamp(t.stamp(cfg.created), "%m-%d %H:%M"),
            };
            let c = if on {
                p[8]
            } else {
                match id {
                    0 if !it.is_empty() => p[9 + it.bytes().map(usize::from).sum::<usize>() % 3],
                    1 => p[2],
                    3 if !t.branch.is_empty() => p[5],
                    _ => p[3],
                }
            };
            let mut cell = row()
                .w(self.unit(width))
                .flex_none()
                .pl(self.unit(3.))
                .pr(self.unit(7.))
                .overflow_hidden()
                .gap(self.unit(5.))
                .text_color(rgb(c));
            if id == 1 {
                cell = cell.font_weight(FontWeight::MEDIUM);
                if let Some(badge) = self.change_badge(t, on, format!("change:{i}")) {
                    cell = cell.child(badge);
                } else {
                    cell = cell.child(icon(
                        if t.unverified {
                            "triangle-alert"
                        } else if t.main {
                            "folder"
                        } else {
                            "folders"
                        },
                        if on { p[8] } else { p[3] },
                        l.z * 0.88,
                    ));
                }
            }
            if id == 3 {
                cell = cell.child(icon(
                    if t.branch.is_empty() {
                        "git-commit-horizontal"
                    } else {
                        "git-branch"
                    },
                    c,
                    l.z * 0.88,
                ));
            }
            if id == 4 {
                cell = cell.child(
                    div()
                        .size(self.unit(7.))
                        .rounded_full()
                        .flex_none()
                        .bg(rgb(lang_color(&val))),
                )
            }
            r = r.child(cell.child(text(val)))
        }
        r.test_support().into_any_element()
    }
}
pub(super) fn lang_color(v: &str) -> u32 {
    match v.split_whitespace().next().unwrap_or("") {
        "Java" => 0xdd8749,
        "Go" => 0x13a2ba,
        "Web" => 0x5985c8,
        "C" => 0x8880ce,
        "Rust" => 0xb45938,
        _ => 0x92959c,
    }
}
impl Render for Grove {
    fn render(&mut self, w: &mut Window, cx: &mut Cx) -> impl IntoElement {
        self.layout = Layout::make(self, w);
        self.dark = dark_window(w);
        let (_, theme, p) = theme::resolve(self.cfg(), self.dark);
        self.pal = p;
        let dark = theme.mode == "dark";
        if cx.theme().is_dark() != dark || self.refresh_theme {
            self.refresh_theme = false;
            Theme::change(
                if dark {
                    ThemeMode::Dark
                } else {
                    ThemeMode::Light
                },
                Some(w),
                cx,
            )
        }
        w.set_rem_size(self.unit(14.));
        let mut body = row().relative().min_h_0().w_full().flex_1();
        if self.layout.left > 0. && !self.layout.overlay {
            body = body.child(self.sidebar(cx)).child(self.separator(6, 6, cx))
        }
        body = body.child(self.table(cx));
        if self.layout.right > 0. && !self.layout.overlay {
            body = body
                .child(self.separator(7, 7, cx))
                .child(self.inspector(cx))
        }
        if self.layout.overlay {
            let right = self.layout.right > 0.;
            let panel = if right {
                self.inspector(cx)
            } else {
                self.sidebar(cx)
            };
            body = body.child(
                row()
                    .absolute()
                    .inset_0()
                    .id("drawer")
                    .occlude()
                    .bg(rgba(0x00000055))
                    .when(right, |row| row.justify_end())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |v, _, w, cx| {
                            v.act(if right { "info" } else { "side" }, w, cx);
                        }),
                    )
                    .child(
                        panel
                            .shadow_lg()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
                    ),
            );
        }
        let compact = self.layout.width < 465.;
        let foot = row()
            .w_full()
            .flex_none()
            .h(self.unit(26.))
            .overflow_hidden()
            .bg(rgb(p[0]))
            .border_t_1()
            .border_color(rgb(p[4]))
            .px(self.unit(7.))
            .gap(self.unit(6.))
            .text_size(self.unit(11.))
            .text_color(rgb(p[3]))
            .child(div().size(self.unit(7.)).flex_none().rounded_full().bg(rgb(
                if self.errors.is_empty() {
                    0x47b994
                } else {
                    0xe29444
                },
            )))
            .child(
                text(tr_format!(
                    "{}{} / {} 棵工作树",
                    "{}{} / {} worktrees",
                    if self.filter.task_view() {
                        tr_format!("{} 个任务 · ", "{} tasks · ", self.results.task_count)
                    } else {
                        String::new()
                    },
                    self.results.count,
                    self.trees.len()
                ))
                .flex_none()
                .id("count")
                .aria_label(format!("{}/{}", self.results.count, self.trees.len()))
                .test_support(),
            )
            .child(
                self.btn(
                    "errors",
                    if self.errors.is_empty() {
                        self.status.label()
                    } else {
                        tr_format!("{} 项提示 · 查看", "{} notices · View", self.errors.len())
                    },
                    false,
                    cx,
                )
                .min_w_0()
                .max_w(self.unit((self.layout.width - if compact { 224. } else { 310. }).max(55.))),
            )
            .child(flex())
            .child(
                self.btn(
                    "quick",
                    shortcut(if !self.prefs.shortcuts {
                        tr("快速打开")
                    } else if compact {
                        "⌘K"
                    } else {
                        tr("⌘K  快速打开")
                    }),
                    false,
                    cx,
                )
                .flex_none(),
            )
            .child(
                self.btn("help", tr("帮助"), false, cx)
                    .text_color(rgb(p[5])),
            );
        let mut root = col()
            .id("grove")
            .size_full()
            .relative()
            .track_focus(&self.focus)
            .bg(rgb(p[1]))
            .text_color(rgb(p[2]))
            .font_family(if cfg!(windows) {
                "Segoe UI"
            } else {
                ".AppleSystemUIFont"
            })
            .text_size(self.unit(12.5))
            .line_height(self.unit(18.))
            .overflow_hidden()
            .on_action(cx.listener(|v, _: &ShowAbout, w, cx| {
                if v.panel == Panel::None {
                    v.act("about", w, cx)
                }
            }))
            .on_action(cx.listener(|v, _: &ShowSettings, w, cx| {
                if v.panel == Panel::None {
                    v.act("settings", w, cx)
                }
            }))
            .on_action(cx.listener(|v, _: &ShowQuick, w, cx| {
                if v.panel == Panel::None {
                    v.act("quick", w, cx)
                }
            }))
            .on_action(cx.listener(|v, _: &ShowHelp, w, cx| {
                if v.panel == Panel::None {
                    v.act("help", w, cx)
                }
            }))
            .on_action(cx.listener(|v, _: &RefreshTrees, w, cx| {
                if v.panel == Panel::None {
                    v.act("refresh", w, cx)
                }
            }))
            .capture_key_down(cx.listener(Self::key))
            .on_mouse_move(cx.listener(Self::drag_move))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|v, _, _, cx| {
                    v.settings_drag = None;
                    if v.drag.take().is_some() {
                        v.save();
                        cx.notify()
                    }
                }),
            )
            .child(self.header(cx))
            .child(body)
            .child(foot);
        if self.draft.is_some() {
            root = root.child(self.settings_dialog(cx))
        }
        if !matches!(self.panel, Panel::None | Panel::Actions | Panel::Settings) {
            root = root.child(self.sheet(cx))
        }
        if let Some(menu) = &self.popup {
            root = root.child(self.popup_view(menu, cx))
        }
        if !self.notice.is_empty() {
            root = root.child(
                div()
                    .absolute()
                    .bottom(self.unit(36.))
                    .left(self.unit(18.))
                    .max_w(self.unit(self.layout.width - 36.))
                    .rounded(self.unit(6.))
                    .shadow_md()
                    .px(self.unit(12.))
                    .py(self.unit(7.))
                    .bg(rgb(p[7]))
                    .text_color(rgb(p[8]))
                    .child(self.notice.clone()),
            )
        }
        root
    }
}
#[cfg(test)]
mod tests {
    use super::{
        Bounds, Layout, MIN_WIDTH, SavedWindow, Settings, TREE_INSET, Tree, WindowBounds, ZOOMS,
        initial_bounds, point, px, restore_window, sidebar_items, size, window_size,
    };

    #[test]
    fn sidebar_tasks_use_latest_visible_commit_then_natural_title() {
        let tree = |name: &str, changed, main| Tree {
            task: name.into(),
            task_title: name.into(),
            project: name.into(),
            repo: name.into(),
            changed,
            main,
            created: Some(999 - changed.unwrap_or_default()),
            ..Default::default()
        };
        let trees = [
            tree("Alpha", None, false),
            tree("Task10", Some(30), false),
            tree("Z", Some(40), false),
            tree("Task2", Some(30), false),
            tree("Z", Some(10), false),
            tree("Alpha", Some(50), true),
        ];
        let items = sidebar_items(&trees[..5], true, "");
        assert_eq!(items[0].count, 2);
        assert_eq!(
            items.iter().map(|i| i.key).collect::<Vec<_>>(),
            ["Z", "Task2", "Task10", "Alpha"]
        );
        let all = sidebar_items(&trees, true, "");
        assert_eq!((all[0].key, all[0].count), ("Alpha", 2));
        assert_eq!(sidebar_items(&trees, true, "TASK")[0].key, "Task2");
        assert_eq!(sidebar_items(&trees, false, "")[0].key, "Alpha");
    }

    #[test]
    fn saved_zoom_and_panel_widths_never_push_columns_past_window() {
        for zoom in ZOOMS {
            let s = Settings {
                side: 440.,
                info: 620.,
                zoom,
                ..Default::default()
            };
            let z = zoom as f32 / 100.;
            for pixels in [
                530., 580., 735., 740., 741., 822., 935., 1029., 1030., 1204., 1440., 1470., 1512.,
                1710., 1728., 1920., 2560., 3840.,
            ] {
                let width = pixels / z;
                for side in [None, Some(false), Some(true)] {
                    for info in [None, Some(false), Some(true)] {
                        let l = Layout::fit(&s, width, 430. / z, side, info);
                        let table = if l.overlay {
                            width
                        } else {
                            width - l.left - l.right
                        };
                        assert!(table >= 349.99);
                        assert!(l.left == 0. || l.left >= 147.99);
                        assert!(l.right == 0. || l.right >= 237.99);
                        assert!(l.columns.iter().all(|(id, w)| *w >= MIN_WIDTH[*id]));
                        assert_eq!(l.columns[0].0, 0);
                        assert_eq!(l.columns[1].0, 1);
                        assert_eq!(l.columns.last().unwrap().0, 5);
                        assert!(
                            l.columns.iter().map(|(_, w)| *w).sum::<f32>() + TREE_INSET + 5.
                                <= table + 0.01
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn panels_restore_at_display_breakpoints() {
        let s = Settings::default();
        for (w, left, right) in [
            (740., false, false),
            (741., false, true),
            (1029., false, true),
            (1030., true, true),
        ] {
            let l = Layout::fit(&s, w, 800., None, None);
            assert_eq!((l.left > 0., l.right > 0.), (left, right));
            assert!(!l.overlay);
        }
    }

    #[test]
    fn startup_uses_active_monitor_visible_frame_including_offset() {
        let small = Bounds::new(point(px(-1204.), px(51.)), size(px(1204.), px(673.)));
        let b = initial_bounds(small);
        assert_eq!(
            b.origin,
            point(px(-1192.), px(if cfg!(windows) { 79. } else { 63. }))
        );
        assert_eq!(
            b.size,
            size(px(1180.), px(if cfg!(windows) { 617. } else { 649. }))
        );
        if cfg!(windows) {
            let remote = Bounds::new(point(px(0.), px(0.)), size(px(732.), px(440.)));
            assert_eq!(initial_bounds(remote).size, size(px(708.), px(384.)));
        }
        let big = Bounds::new(point(px(1920.), px(12.)), size(px(2560.), px(1360.)));
        assert_eq!(initial_bounds(big).center(), big.center());
        assert_eq!(initial_bounds(big).size, size(px(1280.), px(800.)));
    }

    #[test]
    fn restore_keeps_large_sizes_and_fits_a_smaller_display() {
        let big = Bounds::new(point(px(-2560.), px(32.)), size(px(2560.), px(1360.)));
        let small = Bounds::new(point(px(70.), px(36.)), size(px(1024.), px(642.)));
        let saved = SavedWindow {
            width: 1711.,
            height: 961.,
            maximized: false,
        };
        let b = restore_window(big, Some(saved)).get_bounds();
        assert_eq!(b.size, size(px(1711.), px(961.)));
        assert_eq!(b.origin, point(px(-2136.), px(232.)));
        let b = restore_window(small, Some(saved)).get_bounds();
        assert_eq!(b.center(), small.center());
        assert!(b.size.width <= small.size.width && b.size.height <= small.size.height);
        for invalid in [0., -1., f32::INFINITY, f32::NAN] {
            let bad = SavedWindow {
                width: invalid,
                ..saved
            };
            assert_eq!(
                restore_window(big, Some(bad)).get_bounds(),
                initial_bounds(big)
            );
        }
    }

    #[test]
    fn zoom_remembers_restore_size_and_fullscreen_does_not_overwrite_it() {
        let area = Bounds::new(point(px(0.), px(25.)), size(px(1512.), px(910.)));
        let normal = SavedWindow {
            width: 912.,
            height: 583.,
            maximized: false,
        };
        let zoomed = SavedWindow {
            maximized: true,
            ..normal
        };
        assert_eq!(
            window_size(WindowBounds::Windowed(area), true, normal),
            zoomed
        );
        assert_eq!(
            window_size(WindowBounds::Maximized(area), false, normal),
            zoomed
        );
        assert_eq!(
            window_size(WindowBounds::Fullscreen(area), false, normal),
            normal
        );
        assert_eq!(
            window_size(WindowBounds::Windowed(Bounds::default()), false, normal),
            normal
        );
        let WindowBounds::Maximized(bounds) = restore_window(area, Some(zoomed)) else {
            panic!("expected a maximized window");
        };
        assert_eq!(
            window_size(WindowBounds::Windowed(bounds), false, zoomed),
            normal
        );
    }
}
