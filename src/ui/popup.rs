use super::view::*;
use super::*;
use std::{cell::Cell, rc::Rc};

struct Entry {
    id: String,
    title: String,
    icon: &'static str,
    disabled: bool,
}
pub(super) struct Popup {
    anchor: Bounds<Pixels>,
    entries: Vec<Entry>,
    active: Option<usize>,
}
impl Grove {
    pub(super) fn open_actions(&mut self, at: Option<Point<Pixels>>, w: &mut Window, cx: &mut Cx) {
        if self.selected.is_some() {
            self.show(Panel::Actions, w, cx);
            self.action_popup(at)
        }
    }
    pub(super) fn action_popup(&mut self, at: Option<Point<Pixels>>) {
        let Some(i) = self.selected else { return };
        let t = &self.trees[i];
        let entries = [
            ("open", tr("打开工作树"), "external-link"),
            ("once", tr("仅本次使用…"), "box"),
            ("reveal", tr(launcher::REVEAL), "folder"),
            ("copy", tr("复制路径"), "copy"),
            ("copy-branch", tr("复制分支或提交"), "git-branch"),
            (
                "same-task",
                if self.task_origin.is_some() {
                    tr("返回原列表")
                } else {
                    tr("只看此任务")
                },
                "list",
            ),
            ("label", tr("查看标签文件"), "tag"),
        ]
        .into_iter()
        .map(|(id, title, icon)| Entry {
            disabled: (id == "same-task" && t.task_key().is_empty())
                || (id == "copy-branch" && t.branch.is_empty() && t.sha.is_empty()),
            id: id.into(),
            title: title.into(),
            icon,
        })
        .collect();
        let origin = at.unwrap_or_else(|| {
            point(
                self.unit(self.layout.width - 8.),
                self.unit(41.).max(px(39.)) + self.unit(31.),
            )
        });
        self.popup_scroll.set_offset(Point::default());
        self.popup = Some(Popup {
            anchor: Bounds::new(origin, Size::default()),
            entries,
            active: None,
        });
    }
    pub(super) fn select_option(
        &self,
        cmd: &'static str,
        values: &[&str],
        selected: usize,
        cx: &Cx,
    ) -> Div {
        let choices = values
            .iter()
            .enumerate()
            .map(|(i, label)| (format!("pref:{cmd}:{i}"), tr(label).to_string()))
            .collect();
        self.dropdown(
            cmd,
            choices,
            selected,
            if self.layout.width < 520. { 131. } else { 158. },
            cx,
        )
    }
    pub(super) fn dropdown(
        &self,
        cmd: &str,
        values: Vec<(String, String)>,
        selected: usize,
        width: f32,
        cx: &Cx,
    ) -> Div {
        let label = values[selected].1.clone();
        self.menu_button(cmd, values, Some(selected), label, width, cx)
    }
    pub(super) fn menu_button(
        &self,
        cmd: &str,
        values: Vec<(String, String)>,
        selected: Option<usize>,
        caption: String,
        width: f32,
        cx: &Cx,
    ) -> Div {
        let p = self.pal;
        let bounds = Rc::new(Cell::new(Bounds::default()));
        let pos = bounds.clone();
        div()
            .flex_none()
            .on_children_prepainted(move |b, _, _| {
                if let Some(a) = b.first() {
                    pos.set(*a)
                }
            })
            .child(
                row()
                    .id(SharedString::from(format!("option:{cmd}")))
                    .aria_label(caption.clone())
                    .w(self.unit(width))
                    .h(self.unit(27.))
                    .px(self.unit(8.))
                    .border_1()
                    .border_color(rgb(p[4]))
                    .rounded(self.unit(5.))
                    .bg(rgb(p[0]).opacity(0.5))
                    .cursor_pointer()
                    .hover(move |d| d.border_color(rgb(p[3])))
                    .child(text(caption).flex_1())
                    .child(icon("chevron-down", p[3], self.layout.z * 0.9))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        let entries = values
                            .iter()
                            .enumerate()
                            .map(|(i, (id, label))| Entry {
                                id: id.clone(),
                                title: label.to_string(),
                                disabled: false,
                                icon: if Some(i) == selected { "check" } else { "" },
                            })
                            .collect();
                        v.popup_scroll.set_offset(Point::default());
                        v.popup = Some(Popup {
                            anchor: bounds.get(),
                            entries,
                            active: selected,
                        });
                        cx.notify()
                    }))
                    .test_support(),
            )
    }
    pub(super) fn popup_key(&mut self, key: &str, w: &mut Window, cx: &mut Cx) -> bool {
        let Some(p) = &mut self.popup else {
            return false;
        };
        match key {
            "escape" => self.dismiss_popup(w, cx),
            "enter" => {
                let command = p.entries[p.active.unwrap_or(0)].id.clone();
                self.popup = None;
                self.act(&command, w, cx)
            }
            "up" | "down" => {
                let n = p.entries.len();
                let step = if key == "down" { 1 } else { n - 1 };
                let mut i = p.active.unwrap_or(if key == "down" { n - 1 } else { 0 });
                loop {
                    i = (i + step) % n;
                    if !p.entries[i].disabled {
                        break;
                    }
                }
                p.active = Some(i);
                self.popup_scroll
                    .scroll_to_item(i + usize::from(self.panel == Panel::Actions && i >= 3));
            }
            _ => return false,
        }
        cx.notify();
        true
    }
    fn dismiss_popup(&mut self, w: &mut Window, cx: &mut Cx) {
        self.popup = None;
        if self.panel == Panel::Actions {
            self.close(w, cx)
        }
        cx.notify()
    }
    pub(super) fn popup_view(&self, menu: &Popup, cx: &Cx) -> impl IntoElement + use<> {
        let p = self.pal;
        let actions = self.panel == Panel::Actions;
        let a = menu.anchor;
        let width = if actions {
            self.unit(320.)
        } else {
            a.size.width.max(self.unit(
                if menu.entries.iter().any(|e| e.id.starts_with("session-")) {
                    245.
                } else {
                    158.
                },
            ))
        };
        let h = self.unit(
            (26. * menu.entries.len() as f32 + if actions { 19. } else { 10. })
                .min(self.layout.height * 0.65),
        );
        let x = a
            .origin
            .x
            .min(self.unit(self.layout.width - 8.) - width)
            .max(self.unit(5.));
        let below = a.bottom() + self.unit(4.);
        let above = a.origin.y - h - self.unit(4.);
        let limit = self.unit(self.layout.height - 5.) - h;
        let y = if below > limit && above > self.unit(5.) {
            above
        } else {
            below.min(limit)
        };
        let mut list = col()
            .absolute()
            .top(y)
            .left(x)
            .w(width)
            .max_h(h)
            .p(self.unit(4.))
            .border_1()
            .border_color(rgb(p[4]))
            .rounded(self.unit(8.))
            .bg(rgb(p[1]))
            .shadow_lg()
            .text_size(self.unit(12.))
            .id("popup")
            .occlude()
            .overflow_y_scroll()
            .track_scroll(&self.popup_scroll)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        for (i, entry) in menu.entries.iter().enumerate() {
            if actions && i == 3 {
                list = list.child(self.line().my(self.unit(4.)).opacity(0.6))
            }
            let id = entry.id.clone();
            let active = menu.active == Some(i);
            list = list.child(
                row()
                    .group("menu-entry")
                    .id(SharedString::from(format!("popup:{id}")))
                    .aria_label(entry.title.clone())
                    .h(self.unit(26.))
                    .flex_none()
                    .px(self.unit(7.))
                    .gap(self.unit(8.))
                    .rounded(self.unit(5.))
                    .when(active, |d| d.bg(rgb(p[7])).text_color(rgb(p[8])))
                    .when(entry.disabled, |d| d.opacity(0.45))
                    .when(!entry.disabled, |d| {
                        d.cursor_pointer()
                            .hover(move |d| d.bg(rgb(p[7])).text_color(rgb(p[8])))
                            .on_click(cx.listener(move |v, _, w, cx| {
                                v.popup = None;
                                v.act(&id, w, cx);
                                cx.stop_propagation()
                            }))
                    })
                    .child(div().size(self.unit(14.)).flex_none().when(
                        !entry.icon.is_empty(),
                        |d| {
                            d.child(
                                icon(entry.icon, if active { p[8] } else { p[2] }, self.layout.z)
                                    .when(!entry.disabled, |s| {
                                        s.group_hover("menu-entry", move |d| {
                                            d.text_color(rgb(p[8]))
                                        })
                                    }),
                            )
                        },
                    ))
                    .child(text(&entry.title).flex_1())
                    .when(actions && i == 0, |d| d.child(text("↵").opacity(0.7)))
                    .test_support(),
            )
        }
        div()
            .absolute()
            .inset_0()
            .id("popup-layer")
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, _, w, cx| {
                    cx.stop_propagation();
                    v.dismiss_popup(w, cx)
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|v, _, w, cx| {
                    cx.stop_propagation();
                    v.dismiss_popup(w, cx)
                }),
            )
            .child(list)
    }
}
