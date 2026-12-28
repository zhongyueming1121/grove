use super::view::*;
use super::*;

const TAB_ICONS: [&str; 8] = [
    "sliders-horizontal",
    "palette",
    "folder",
    "box",
    "layers",
    "tag",
    "key-round",
    "terminal",
];

pub(super) struct Resize {
    start: Point<Pixels>,
    original: Size<f32>,
    horizontal: bool,
}
fn dialog_bounds(l: &Layout, requested: Option<Size<f32>>) -> Bounds<f32> {
    let base = size((l.width * 0.92).min(824.), (l.height * 0.89).min(650.));
    let pos = point((l.width - base.width) / 2., (l.height - base.height) / 2.);
    let wanted = requested.unwrap_or(base);
    let width = wanted
        .width
        .clamp(base.width.min(475.), (l.width - pos.x - 6.).max(base.width));
    let height = wanted.height.clamp(
        base.height.min(320.),
        (l.height - pos.y - 6.).max(base.height),
    );
    Bounds::new(pos, size(width, height))
}

impl Grove {
    fn theme_tile(&self, id: &'static str, active: bool, cx: &Cx) -> impl IntoElement + use<> {
        let p = self.pal;
        let (_, _, c) = theme::resolve_id(self.cfg(), self.dark, id);
        let bar = |width, color| {
            div()
                .h(self.unit(3.))
                .w(self.unit(width))
                .rounded_full()
                .bg(rgb(color))
        };
        let nav = col()
            .w_1_4()
            .h_full()
            .bg(rgb(c[0]))
            .gap(self.unit(5.))
            .p(self.unit(6.))
            .overflow_hidden()
            .child(bar(21., c[5]))
            .child(bar(13., c[3]))
            .child(bar(17., c[3]));
        let lines = col()
            .flex_1()
            .gap(self.unit(4.))
            .py(self.unit(5.))
            .px(self.unit(4.))
            .overflow_hidden()
            .children([0, 1, 2].map(|i| {
                row()
                    .h(self.unit(9.))
                    .px(self.unit(4.))
                    .gap(self.unit(5.))
                    .rounded(self.unit(2.))
                    .when(i == 1, |d| d.bg(rgb(c[7])))
                    .child(bar(13., if i == 1 { c[8] } else { c[9 + i] }))
                    .child(bar(
                        if i == 0 { 39. } else { 25. },
                        if i == 1 { c[8] } else { c[3] },
                    ))
            }));
        col()
            .flex_1()
            .min_w_0()
            .gap(self.unit(3.))
            .id(SharedString::from(format!("theme:{id}")))
            .aria_label(tr(id))
            .cursor_pointer()
            .child(
                row()
                    .w_full()
                    .h(self.unit(48.))
                    .bg(rgb(c[1]))
                    .border_1()
                    .border_color(rgb(p[4]))
                    .when(active, |d| d.border_2().border_color(rgb(p[5])))
                    .rounded(self.unit(5.))
                    .overflow_hidden()
                    .child(nav)
                    .child(lines),
            )
            .child(
                row()
                    .child(text(tr(id)))
                    .child(flex())
                    .when(active, |d| d.child(icon("check", p[5], self.layout.z))),
            )
            .on_click(cx.listener(move |v, _, w, cx| v.act(&format!("theme:{id}"), w, cx)))
            .test_support()
    }
    pub(super) fn theme_page(&self, mut page: Div, cx: &Cx) -> Div {
        let s = self.cfg();
        let (active, theme, colors) = theme::resolve(s, self.dark);
        let small = dialog_bounds(&self.layout, self.settings_size).size.width < 470.;
        let follow = s.theme == "跟随系统";
        page = page.child(
            row()
                .child(text(tr("内置主题")).font_weight(FontWeight::SEMIBOLD))
                .child(flex())
                .child(self.checkbox("follow", tr("跟随系统"), follow, cx)),
        );
        for chunk in theme::PRESETS.chunks(if small { 2 } else { 3 }) {
            page = page.child(
                row().mt(self.unit(8.)).gap(self.unit(13.)).children(
                    chunk
                        .iter()
                        .map(|&(id, _)| self.theme_tile(id, id == active, cx)),
                ),
            );
        }
        page = page.child(
            row()
                .flex_wrap()
                .gap(self.unit(7.))
                .mt(self.unit(12.))
                .child(text(tr("自定义颜色")).font_weight(FontWeight::SEMIBOLD))
                .child(
                    self.muted(if theme::PRESETS.iter().any(|(id, _)| *id == theme.name) {
                        tr(&theme.name).to_owned()
                    } else {
                        theme.name
                    }),
                )
                .child(flex())
                .child(self.outline("reset-palette", tr("还原配色"), cx))
                .child(self.outline("export", tr("导出主题"), cx)),
        );
        let n = if small { 2 } else { 4 };
        for (k, chunk) in colors.chunks(n).enumerate() {
            page = page.child(
                row()
                    .mt(self.unit(8.))
                    .children(chunk.iter().enumerate().map(|(j, &color)| {
                        let i = k * n + j;
                        row()
                            .flex_1()
                            .min_w_0()
                            .gap(self.unit(7.))
                            .id(SharedString::from(format!("form:color:{i}")))
                            .aria_label(tr(theme::NAMES[i]))
                            .cursor_pointer()
                            .child(
                                div()
                                    .w(self.unit(24.))
                                    .h(self.unit(22.))
                                    .rounded(self.unit(5.))
                                    .border_1()
                                    .border_color(rgb(self.pal[4]))
                                    .bg(rgb(color)),
                            )
                            .child(text(tr(theme::NAMES[i])))
                            .on_click(cx.listener(move |v, _, w, cx| {
                                v.act(&format!("form:color:{i}"), w, cx)
                            }))
                            .test_support()
                    })),
            );
        }
        page = page
            .child(
                row()
                    .mt(self.unit(16.))
                    .flex_wrap()
                    .gap(self.unit(7.))
                    .child(text(tr("主题目录")).font_weight(FontWeight::SEMIBOLD))
                    .child(flex())
                    .child(self.outline("browse-theme", tr("导入文件…"), cx))
                    .child(self.outline("browse-themes", tr("选择目录…"), cx))
                    .child(self.outline("reload", tr("重新加载"), cx)),
            )
            .child(
                self.btn("theme-dir", display(&data_dir().join("themes")), false, cx)
                    .text_color(rgb(self.pal[6]))
                    .px_0()
                    .mt(self.unit(6.)),
            )
            .child(self.hint(tr(
                "点击路径打开目录。将 *.theme.json 放入该目录，重新加载后即可选用。",
            )));
        for (id, custom) in &s.themes {
            page = page.child(self.btn(
                format!("theme:{id}"),
                custom.name.clone(),
                s.theme == *id,
                cx,
            ))
        }
        page
    }
    pub(super) fn resize_settings(&mut self, e: &MouseMoveEvent) {
        if e.pressed_button != Some(MouseButton::Left) {
            self.settings_drag = None;
            return;
        }
        if let Some(d) = &self.settings_drag {
            let mut next = d.original;
            if d.horizontal {
                next.width += f32::from(e.position.x - d.start.x) / self.layout.z
            } else {
                next.height += f32::from(e.position.y - d.start.y) / self.layout.z
            }
            self.settings_size = Some(dialog_bounds(&self.layout, Some(next)).size);
        }
    }
    fn settings_edge(&self, horizontal: bool, cx: &Cx) -> impl IntoElement + use<> {
        div()
            .absolute()
            .id(if horizontal {
                "settings-right"
            } else {
                "settings-bottom"
            })
            .when(horizontal, |d| {
                d.right_0()
                    .top_0()
                    .h_full()
                    .w(self.unit(6.))
                    .cursor_col_resize()
            })
            .when(!horizontal, |d| {
                d.bottom_0()
                    .left_0()
                    .w_full()
                    .h(self.unit(6.))
                    .cursor_row_resize()
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    v.settings_drag = Some(Resize {
                        start: e.position,
                        original: dialog_bounds(&v.layout, v.settings_size).size,
                        horizontal,
                    });
                    cx.notify();
                }),
            )
            .test_support()
    }
    pub(super) fn outline(
        &self,
        id: &str,
        label: &str,
        cx: &Cx,
    ) -> impl IntoElement + Styled + use<> {
        self.btn(id.to_string(), label.to_string(), false, cx)
            .border_1()
            .border_color(rgb(self.pal[4]))
            .h(self.unit(27.))
            .px(self.unit(10.))
            .justify_center()
            .flex_none()
    }
    pub(super) fn setting_line(&self) -> Div {
        row()
            .min_h(self.unit(42.))
            .flex_none()
            .py(self.unit(6.))
            .gap(self.unit(8.))
            .border_b_1()
            .border_color(rgb(self.pal[4]).opacity(0.56))
    }
    pub(super) fn hint(&self, value: impl Into<String>) -> Div {
        div()
            .flex_none()
            .text_size(self.unit(12.))
            .line_height(self.unit(19.))
            .mt(self.unit(4.))
            .mb(self.unit(10.))
            .text_color(rgb(self.pal[3]))
            .child(value.into())
    }
    pub(super) fn checkbox<I: Into<String>>(
        &self,
        id: I,
        label: &str,
        checked: bool,
        cx: &Cx,
    ) -> impl IntoElement + use<I> {
        let p = self.pal;
        let id = id.into();
        row()
            .id(SharedString::from(id.clone()))
            .aria_label(label.to_owned())
            .cursor_pointer()
            .gap(self.unit(7.))
            .h(self.unit(24.))
            .child(
                row()
                    .size(self.unit(14.))
                    .flex_none()
                    .rounded(self.unit(3.))
                    .justify_center()
                    .border_1()
                    .border_color(rgb(if checked { p[5] } else { p[3] }))
                    .when(checked, |d| {
                        d.bg(rgb(p[5]))
                            .child(icon("check", p[0], self.layout.z * 0.85))
                    }),
            )
            .child(text(label))
            .on_click(cx.listener(move |v, _, w, cx| v.act(&id, w, cx)))
            .test_support()
    }
    pub(super) fn settings_dialog(&self, cx: &Cx) -> impl IntoElement + use<> {
        let p = self.pal;
        let l = &self.layout;
        let bounds = dialog_bounds(l, self.settings_size);
        let Size { width, height } = bounds.size;
        let small = width < 610.;
        let nav = div()
            .flex()
            .flex_none()
            .bg(rgb(p[0]))
            .border_color(rgb(p[4]))
            .px(self.unit(8.))
            .gap(self.unit(2.))
            .id("settings-nav")
            .when(small, |d| {
                d.flex_row()
                    .w_full()
                    .py(self.unit(5.))
                    .border_b_1()
                    .overflow_x_scroll()
            })
            .when(!small, |d| {
                d.flex_col()
                    .w(self.unit(168.))
                    .py(self.unit(12.))
                    .border_r_1()
                    .overflow_y_scroll()
            })
            .children(TABS.map(tr).iter().enumerate().map(|(i, label)| {
                let active = self.tab == i;
                row()
                    .id(SharedString::from(format!("tab:{i}")))
                    .aria_label(*label)
                    .h(self.unit(if small { 26. } else { 29. }))
                    .flex_none()
                    .px(self.unit(if small { 6. } else { 9. }))
                    .gap(self.unit(8.))
                    .rounded(self.unit(5.))
                    .cursor_pointer()
                    .when(active, |d| {
                        d.bg(rgb(p[7]))
                            .text_color(rgb(p[8]))
                            .font_weight(FontWeight::MEDIUM)
                    })
                    .when(!active, |d| d.hover(move |d| d.bg(rgb(p[4]))))
                    .when(!small, |d| {
                        d.child(icon(TAB_ICONS[i], if active { p[8] } else { p[3] }, l.z))
                    })
                    .child(text(*label))
                    .on_click(cx.listener(move |v, _, w, cx| v.act(&format!("tab:{i}"), w, cx)))
                    .test_support()
            }));
        let content = col()
            .w_full()
            .flex_none()
            .px(self.unit(if small { 15. } else { 24. }))
            .py(self.unit(if small { 12. } else { 19. }))
            .child(
                text(if self.tab == 2 && self.workspace_ui.detail.is_some() {
                    tr("扫描详情")
                } else {
                    tr(TABS[self.tab])
                })
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(self.unit(15.))
                .line_height(self.unit(22.))
                .mb(self.unit(9.)),
            );
        let pane = col()
            .min_h_0()
            .min_w_0()
            .flex_1()
            .id("settings-content")
            .track_scroll(&self.settings_scroll)
            .overflow_y_scroll()
            .child(self.settings_page(content, cx));
        let body = div()
            .flex()
            .flex_1()
            .min_h_0()
            .when(small, |d| d.flex_col())
            .child(nav)
            .child(pane);
        let head = row()
            .flex_none()
            .h(self.unit(40.))
            .pl(self.unit(16.))
            .pr(self.unit(11.))
            .gap(self.unit(8.))
            .bg(rgb(p[0]))
            .border_b_1()
            .border_color(rgb(p[4]))
            .child(icon("settings", p[2], l.z * 1.13))
            .child(
                text(tr("设置"))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(self.unit(13.)),
            )
            .child(flex())
            .child(self.sym("cancel", "window-close", tr("关闭"), cx));
        let foot = row()
            .h(self.unit(48.))
            .flex_none()
            .px(self.unit(if small { 9. } else { 16. }))
            .gap(self.unit(8.))
            .bg(rgb(p[0]))
            .border_t_1()
            .border_color(rgb(p[4]))
            .when(self.tab != 5, |d| {
                d.child(self.outline("pref:reset", tr("恢复本页默认值"), cx))
            })
            .child(flex())
            .child(self.outline("escape", tr("取消"), cx).w(self.unit(68.)))
            .child(
                self.btn("save", tr("保存"), true, cx)
                    .w(self.unit(68.))
                    .h(self.unit(27.))
                    .justify_center()
                    .flex_none(),
            );
        // Content never sizes the dialog. Keep its upper left stationary during a drag.
        let card = col()
            .absolute()
            .left(self.unit(bounds.origin.x))
            .top(self.unit(bounds.origin.y))
            .w(self.unit(width))
            .h(self.unit(height))
            .flex_none()
            .bg(rgb(p[1]))
            .border_1()
            .border_color(rgb(p[4]))
            .rounded(self.unit(12.))
            .shadow_lg()
            .overflow_hidden()
            .text_size(self.unit(12.))
            .id("settings-dialog")
            .aria_label(tr("设置"))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(head)
            .child(body)
            .child(foot)
            .child(self.settings_edge(true, cx))
            .child(self.settings_edge(false, cx))
            .test_support();
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x11131a38))
            .id("settings-overlay")
            .occlude()
            .on_mouse_move(cx.listener(Self::drag_move))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|v, _, _, _| v.settings_drag = None),
            )
            .child(card)
    }
}
