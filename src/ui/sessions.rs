use super::view::*;
use super::*;
use anyhow::{Context as _, ensure};
use gpui_kit::component::tooltip::Tooltip;
use grove::sessions::{self, Link, Links, Locations, Match, Tool};
use grove::terminal;
mod controls;

#[derive(PartialEq)]
struct SessionKey {
    task: String,
    roots: Vec<(PathBuf, u64)>,
    discover: bool,
    config: sessions::Preferences,
}
struct Recent {
    key: SessionKey,
    at: Instant,
    matches: Vec<Match>,
    terminals: Vec<(PathBuf, String)>,
}

#[derive(Default)]
pub(super) struct SessionUi {
    recent: std::collections::VecDeque<Recent>,
    pending: Option<Task<()>>,
    generation: u64,
    pub found: Vec<Match>,
    loading: bool,
    unavailable: Vec<&'static str>,
    terminal_ids: Vec<(PathBuf, String)>,
    client: Tool,
    root: Option<PathBuf>,
    installed: [bool; 4],
    live: Vec<(PathBuf, String)>,
}

impl SessionUi {
    pub(super) fn reset_form(&mut self) {
        self.client = Tool::Codex;
        self.root = None;
    }
    pub(super) fn detect_tools(&mut self) {
        self.installed = Tool::ALL.map(|t| terminal::executable(t).is_some());
    }
}

impl Grove {
    pub(super) fn discover_sessions(&mut self, cx: &mut Cx) {
        self.load_documents(cx);
        self.sessions.pending.take();
        let generation = self.sessions.generation.wrapping_add(1);
        self.sessions.generation = generation;
        self.sessions.found.clear();
        self.sessions.live.clear();
        self.sessions.terminal_ids.clear();
        self.sessions.unavailable.clear();
        self.sessions.loading = false;
        if self.active_task.is_empty() {
            return;
        }
        let mut roots: Vec<_> = self
            .members()
            .into_iter()
            .filter(|t| !t.unverified)
            .map(|t| (t.path.clone(), t.identity))
            .collect();
        if roots.is_empty() {
            return;
        }
        roots.sort();
        let task = self.active_task.clone();
        let (discover, prefs) = (self.prefs.discover_sessions, self.prefs.ai.clone());
        let key = SessionKey {
            task: task.clone(),
            roots,
            discover,
            config: prefs.clone(),
        };
        self.sessions.recent.retain(|r| {
            r.at.elapsed() < Duration::from_secs(8)
                && r.key.config == prefs
                && r.key.discover == discover
        });
        if let Some(item) = self.sessions.recent.iter().find(|r| r.key == key) {
            self.sessions.found.clone_from(&item.matches);
            self.sessions.terminal_ids.clone_from(&item.terminals);
            return;
        }
        self.sessions.loading = true;
        self.sessions.pending = Some(cx.spawn(async move |this, cx| {
            // Dropping the previous task cancels its timer before expensive I/O.
            cx.background_executor()
                .timer(Duration::from_millis(70))
                .await;
            let roots: Vec<_> = key.roots.iter().map(|(p, _)| p.clone()).collect();
            let job = cx.background_executor().spawn(async move {
                let found = if discover {
                    sessions::discover_all(&Locations::local(), &prefs, &roots)
                } else {
                    Default::default()
                };
                let ids = if prefs.system_terminal {
                    vec![]
                } else {
                    terminal::remembered(&roots).unwrap_or_default()
                };
                (found, ids)
            });
            let result = job.await;
            let _ = this.update(cx, |v, cx| {
                if v.active_task != task || v.sessions.generation != generation {
                    return;
                }
                v.sessions.loading = false;
                (
                    (v.sessions.found, v.sessions.unavailable),
                    v.sessions.terminal_ids,
                ) = result;
                if v.sessions.unavailable.is_empty() {
                    v.sessions.recent.push_front(Recent {
                        key,
                        at: Instant::now(),
                        matches: v.sessions.found.clone(),
                        terminals: v.sessions.terminal_ids.clone(),
                    });
                    v.sessions.recent.truncate(8);
                }
                cx.notify();
            });
        }));
    }

    pub(super) fn session_links(&self) -> Links {
        self.prefs
            .sessions
            .get(&self.active_task)
            .cloned()
            .unwrap_or_default()
    }

    fn persist_sessions(&mut self, links: Links) -> anyhow::Result<()> {
        anyhow::ensure!(!self.active_task.is_empty(), tr("请重新选择任务"));
        let db = self
            .db
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!(tr("本地配置不可写")))?;
        let mut prefs = self.prefs.clone();
        prefs.sessions.insert(self.active_task.clone(), links);
        db.save(&prefs)
            .map_err(|_| anyhow::anyhow!(tr("保存会话关联失败，请重试")))?;
        self.prefs = prefs;
        Ok(())
    }

    pub(super) fn save_session(&mut self, raw: &str, name: &str) -> anyhow::Result<()> {
        let mut links = self.session_links();
        links.add(raw, name, &self.sessions.found)?;
        self.persist_sessions(links)
    }

    pub(super) fn session_action(&mut self, op: &str, id: &str, w: &mut Window, cx: &mut Cx) {
        if self.active_task.is_empty() {
            self.close(w, cx);
            return;
        }
        let mut links = self.session_links();
        let related = links.active(&self.sessions.found);
        let index = id.parse::<usize>().unwrap_or(usize::MAX);
        let result = match op {
            "session-client" => {
                if let Some(t) = Tool::ALL.get(index) {
                    self.sessions.client = *t;
                }
                return;
            }
            "session-root" => {
                self.sessions.root = self.verified_members().get(index).map(|t| t.path.clone());
                return;
            }
            "session-terminals" => {
                self.show(Panel::Terminals, w, cx);
                return;
            }
            "session-locate" => {
                self.locate_terminals(cx);
                return;
            }
            "session-focus" => {
                if let Some((root, tid)) = self.sessions.live.get(index).cloned() {
                    self.open_ai(None, Some(root), Some(tid), cx);
                }
                return;
            }
            "session-terminal" => {
                if let Some(t) = self.verified_members().get(index) {
                    self.open_ai(None, Some(t.path.clone()), None, cx);
                }
                return;
            }
            "session-manage" => {
                self.show(Panel::Sessions, w, cx);
                return;
            }
            "session-refresh" => {
                self.sessions.recent.clear();
                self.discover_sessions(cx);
                return;
            }
            "session-open" | "session-return" => {
                let link = if op == "session-return" {
                    related.first()
                } else {
                    related.iter().find(|link| link.id == id)
                };
                if let Some(link) = link {
                    self.open_ai(Some(link.clone()), link.cwd.clone(), None, cx);
                } else {
                    self.toast(tr("会话链接已失效，请重新关联"), cx);
                }
                return;
            }
            "session-accept" if self.sessions.found.iter().any(|m| m.link.id == id) => {
                self.save_session(id, "")
            }
            "session-primary" if related.iter().any(|l| l.id == id) => {
                links.primary(id);
                self.persist_sessions(links)
            }
            "session-unlink" if related.iter().any(|l| l.id == id) => {
                links.unlink(id);
                self.persist_sessions(links)
            }
            _ => return,
        };
        if let Err(error) = result {
            self.toast(error.to_string(), cx);
        }
    }

    fn session_button(&self, link: &Link, cx: &Cx) -> impl IntoElement + Styled + use<> {
        let label = link.caption();
        let detail = format!(
            "{}\n{}\n{}",
            label,
            link.uuid(),
            link.cwd.as_deref().map(display).unwrap_or_default()
        );
        let id = format!("session-open:{}", link.id);
        let key = id.clone();
        row()
            .id(SharedString::from(id))
            .aria_label(label.clone())
            .h(self.unit(23.))
            .min_w_0()
            .cursor_pointer()
            .text_color(rgb(self.pal[6]))
            .hover(|d| d.underline())
            .child(text(label))
            .child(text(" ↗").flex_none())
            .tooltip(move |w, cx| Tooltip::new(detail.clone()).build(w, cx))
            .on_click(cx.listener(move |v, _, w, cx| v.act(&key, w, cx)))
            .test_support()
    }

    pub(super) fn resume_buttons(&self, cx: &Cx) -> Div {
        let active = self.session_links().active(&self.sessions.found);
        row()
            .gap(self.unit(4.))
            .child(
                self.btn("resume-task", tr("继续开发   ↵"), true, cx)
                    .flex_1()
                    .justify_center(),
            )
            .when(!active.is_empty(), |r| {
                r.child(
                    self.btn("session-return", tr("返回会话"), false, cx)
                        .flex_none(),
                )
            })
            .when(active.len() > 1, |r| {
                let values = active
                    .iter()
                    .map(|l| (format!("session-open:{}", l.id), l.caption()))
                    .collect();
                r.child(self.menu_button("ai-target", values, Some(0), String::new(), 29., cx))
            })
    }

    pub(super) fn session_summary(&self, body: Stateful<Div>, cx: &Cx) -> Stateful<Div> {
        let links = self.session_links();
        let active = links.active(&self.sessions.found);
        let candidates = self
            .sessions
            .found
            .iter()
            .filter(|m| {
                !links.ignored.contains(&m.link.id) && !active.iter().any(|l| l.id == m.link.id)
            })
            .count();
        let title = if active.is_empty() {
            tr("AI 会话").into()
        } else {
            tr_format!("AI 会话  {}", "AI sessions  {}", active.len())
        };
        let action = if candidates > 0 {
            tr_format!("选择关联 · {candidates}", "Choose link · {candidates}")
        } else if active.is_empty() {
            tr("＋ 关联").into()
        } else {
            tr("管理").into()
        };
        let mut body = body.child(self.line()).child(
            row()
                .flex_none()
                .child(self.muted(title))
                .child(flex())
                .child(
                    self.btn("session-manage", action, false, cx)
                        .text_color(rgb(self.pal[6])),
                ),
        );
        for link in active.iter().take(3) {
            body = body.child(self.session_button(link, cx).flex_none());
        }
        let members = self.verified_members();
        if !members.is_empty() {
            let ids = self
                .sessions
                .terminal_ids
                .iter()
                .filter(|(path, key)| {
                    key.is_empty()
                        || active.iter().any(|l| {
                            l.id == *key
                                && l.cwd.as_ref() == Some(path)
                                && !self.prefs.ai.desktop(l.tool())
                        })
                })
                .collect::<Vec<_>>();
            let title = if ids.is_empty() {
                tr("终端").into()
            } else {
                tr_format!("关联终端  {}", "Linked terminals  {}", ids.len())
            };
            body = body.child(self.line()).child(
                row()
                    .flex_none()
                    .child(self.muted(title))
                    .child(flex())
                    .child(
                        self.btn("session-terminals", tr("＋ 打开"), false, cx)
                            .text_color(rgb(self.pal[6])),
                    ),
            );
            for (path, key) in ids.into_iter().take(3) {
                let Some(i) = members.iter().position(|t| t.path == *path) else {
                    continue;
                };
                let (cmd, kind) = if key.is_empty() {
                    (format!("session-terminal:{i}"), "Ghostty")
                } else {
                    (format!("session-open:{key}"), Tool::split(key).0.label())
                };
                body = body.child(
                    self.btn(cmd, format!("{kind} · {} ↗", name(path)), false, cx)
                        .flex_none()
                        .text_color(rgb(self.pal[6])),
                );
            }
        }
        body
    }

    pub(super) fn session_page(&self, page: Div, cx: &Cx) -> Div {
        let links = self.session_links();
        let active = links.active(&self.sessions.found);
        let task = self
            .members()
            .first()
            .map(|t| t.task_title.clone())
            .or_else(|| {
                self.prefs
                    .history
                    .get(&self.active_task)
                    .map(|h| h.title.clone())
            })
            .unwrap_or_default();
        let mut page = page.child(
            row()
                .flex_none()
                .gap(self.unit(5.))
                .child(text(task).flex_1().font_weight(FontWeight::SEMIBOLD))
                .when(self.prefs.discover_sessions, |r| {
                    r.child(
                        self.btn("session-refresh", tr("刷新"), false, cx)
                            .flex_none(),
                    )
                })
                .child(
                    self.btn("form:session-link", tr("＋ 手动关联…"), true, cx)
                        .flex_none(),
                ),
        );
        if !active.is_empty() {
            page = page.child(self.sub(tr("已关联 · 点击名称返回会话")));
            for (i, link) in active.iter().enumerate() {
                let id = &link.id;
                let mut r = row()
                    .flex_none()
                    .gap(self.unit(4.))
                    .child(self.session_button(link, cx).flex_1());
                r = if links.saved.is_empty() {
                    r.child(self.muted(tr("自动")).flex_none()).child(
                        self.btn(format!("session-accept:{id}"), tr("固定"), false, cx)
                            .flex_none(),
                    )
                } else if i == 0 {
                    r.child(self.muted(tr("主要")).flex_none())
                } else {
                    r.child(
                        self.btn(format!("session-primary:{id}"), tr("设为主要"), false, cx)
                            .flex_none(),
                    )
                };
                page = page
                    .child(
                        r.child(
                            self.btn(format!("form:session-name:{id}"), tr("改名"), false, cx)
                                .flex_none(),
                        )
                        .child(
                            self.btn(format!("session-unlink:{id}"), tr("解除"), false, cx)
                                .flex_none(),
                        ),
                    )
                    .child(self.line());
            }
        }
        let mut candidates = 0;
        for m in &self.sessions.found {
            let id = &m.link.id;
            if active.iter().any(|l| l.id == *id) {
                continue;
            }
            if candidates == 0 {
                page = page.child(self.sub(tr("匹配当前工作树的会话")));
            }
            candidates += 1;
            let detail = format!(
                "{}  ·  {}  ·  {}",
                name(&m.cwd),
                stamp(Some(m.updated), "%m-%d %H:%M"),
                &m.link.uuid()[..8]
            );
            let full = format!(
                "{}\n{}\n{}",
                m.link.caption(),
                m.cwd.display(),
                m.link.uuid()
            );
            let label = if links.ignored.contains(id) {
                tr("重新关联")
            } else {
                tr("关联")
            };
            page = page
                .child(
                    row()
                        .flex_none()
                        .gap(self.unit(6.))
                        .py(self.unit(3.))
                        .child(
                            col()
                                .id(SharedString::from(format!("session-candidate:{id}")))
                                .flex_1()
                                .min_w_0()
                                .child(text(format!(
                                    "{}{}",
                                    m.link.caption(),
                                    if m.hook { " · Hook" } else { "" }
                                )))
                                .child(self.muted(detail))
                                .tooltip(move |w, cx| Tooltip::new(full.clone()).build(w, cx)),
                        )
                        .child(
                            self.btn(format!("session-accept:{id}"), label, false, cx)
                                .flex_none(),
                        ),
                )
                .child(self.line());
        }
        let status = if self.sessions.loading {
            tr("正在查找本地会话…")
        } else if !self.sessions.unavailable.is_empty() {
            return page.child(self.hint(tr_format!(
                "{} 索引不可用，仍可手动关联。",
                "{} index unavailable. You can still link manually.",
                self.sessions.unavailable.join("、")
            )));
        } else if !self.prefs.discover_sessions {
            tr("自动发现已关闭，仍可手动关联。")
        } else if self.sessions.found.is_empty() {
            tr("未匹配到本地会话，可手动关联会话 ID。")
        } else {
            tr("按工作树根目录匹配。解除只影响 Grove，保留原始会话。")
        };
        page.child(self.hint(status))
    }
}
