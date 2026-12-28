use super::*;
impl Grove {
    pub(super) fn verified_members(&self) -> Vec<&Tree> {
        self.members()
            .into_iter()
            .filter(|t| !t.unverified)
            .collect()
    }
    pub(in crate::ui) fn ai_page(&self, mut page: Div, cx: &Cx) -> Div {
        let s = self.cfg();
        let ai = &s.ai;
        let wide = self.layout.width >= 700.;
        page = page.child(
            self.setting_line()
                .child(self.checkbox(
                    "pref:discover-sessions",
                    tr("自动发现 AI 会话"),
                    s.discover_sessions,
                    cx,
                ))
                .child(flex())
                .when(wide, |d| {
                    d.child(self.muted(tr("按工作树根目录匹配，保留手动选择")))
                }),
        );
        for (i, tool) in Tool::ALL.into_iter().enumerate() {
            let control = if i == 3 {
                text("Antigravity CLI")
                    .pl(self.unit(21.))
                    .into_any_element()
            } else {
                self.checkbox(format!("pref:source:{i}"), tool.label(), ai.enabled[i], cx)
                    .into_any_element()
            };
            let mut r = self.setting_line().child(control).child(flex());
            if wide {
                r = r.child(
                    self.muted(if self.sessions.installed[i] {
                        tr("已检测到命令行")
                    } else {
                        tr("未检测到命令行")
                    })
                    .mr(self.unit(8.)),
                );
            }
            let target = match tool {
                Tool::Codex => self.select_option(
                    "codex-client",
                    &[tr("Codex 桌面端"), "Codex CLI"],
                    ai.codex_cli as usize,
                    cx,
                ),
                Tool::Claude => self.select_option(
                    "claude-client",
                    &[tr("终端"), "Claude Desktop"],
                    ai.claude_desktop as usize,
                    cx,
                ),
                _ => row()
                    .w(self.unit(if self.layout.width < 520. { 131. } else { 158. }))
                    .pl(self.unit(9.))
                    .child(self.muted(if i == 3 {
                        tr("终端 · 手动关联")
                    } else {
                        tr("终端")
                    })),
            };
            page = page.child(r.child(target));
        }
        page = page.child(self.sub(tr("终端")));
        if cfg!(windows) {
            page = page.child(self.hint(tr(
                "在工作树根目录打开 PowerShell。恢复命令行会话时，使用独立的终端窗口。",
            )));
        } else {
            page = page.child(self.options(
                tr("默认终端"),
                "terminal-app",
                &["Ghostty", tr("系统终端")],
                ai.system_terminal as usize,
                cx,
            ));
            if !ai.system_terminal {
                page = page
                    .child(self.options(
                        tr("打开方式"),
                        "terminal-mode",
                        &[tr("新标签页"), tr("新窗口")],
                        ai.new_window as usize,
                        cx,
                    ))
                    .child(
                        self.setting_line()
                            .flex_wrap()
                            .gap(self.unit(20.))
                            .child(self.checkbox(
                                "pref:reuse",
                                tr("优先复用关联终端"),
                                ai.reuse,
                                cx,
                            ))
                            .child(self.checkbox(
                                "pref:task-title",
                                tr("用任务名作为终端标题"),
                                ai.title,
                                cx,
                            )),
                    );
            } else {
                page = page.child(self.hint(tr(
                    "系统终端使用新窗口。如需标签页复用和自动命名，请选择 Ghostty。",
                )));
            }
        }
        page.child(self.sub(tr("会话自动登记 · SessionStart Hook")))
            .child(self.setting_line().gap(self.unit(20.))
                .child(self.checkbox("pref:hook:0","Claude Code",ai.hooks[0],cx))
                .child(self.checkbox("pref:hook:1","Gemini CLI",ai.hooks[1],cx)))
            .child(self.hint(tr("保存时在对应工具的用户 settings.json 中安装或移除 Grove 的 Hook。仅为已扫描的工作树登记会话 ID、目录和时间，需启用自动发现和对应来源。")))
    }
    pub(in crate::ui) fn install_hooks(&self, s: &Settings) -> anyhow::Result<()> {
        let db = self.db.as_ref().context(tr("本地设置不可写"))?;
        let paths = Locations::local();
        let exe = std::env::current_exe()?;
        let old = self.prefs.ai.hooks;
        grove::hooks::configure(&paths, old, s.ai.hooks, &exe)?;
        if let Err(e) = db.save(s) {
            grove::hooks::configure(&paths, s.ai.hooks, old, &exe)?;
            return Err(e);
        }
        Ok(())
    }
    pub(in crate::ui) fn session_form(&self, mut page: Div, cx: &Cx) -> Div {
        let tool = self.sessions.client;
        let values = Tool::ALL
            .iter()
            .enumerate()
            .map(|(i, t)| (format!("session-client:{i}"), t.label().to_owned()))
            .collect();
        page = page.child(
            self.setting_line()
                .child(text(tr("AI 工具")))
                .child(flex())
                .child(self.dropdown("ai-client", values, tool as usize, 176., cx)),
        );
        let roots = self.verified_members();
        if !roots.is_empty() {
            let mut entries = vec![(
                "session-root:none".to_owned(),
                tr("自动匹配工作树").to_owned(),
            )];
            for (i, t) in roots.iter().enumerate() {
                entries.push((
                    format!("session-root:{i}"),
                    format!("{} · {}", name(&t.path), t.branch),
                ));
            }
            let active = roots
                .iter()
                .position(|t| Some(&t.path) == self.sessions.root.as_ref())
                .map_or(0, |i| i + 1);
            page = page.child(
                self.setting_line()
                    .child(text(tr("工作目录")))
                    .child(flex())
                    .child(self.dropdown("ai-root", entries, active, 235., cx)),
            );
        }
        page.child(self.hint(if tool == Tool::Codex {
            if cfg!(windows) {
                tr("请粘贴 Codex 会话链接，或填写完整会话 ID。")
            } else {
                tr("在 Codex 中按 ⌘⌥L 复制链接，或填写完整会话 ID。")
            }
        } else {
            tr("请输入完整会话 UUID。多项目任务请确认恢复会话的工作目录。")
        }))
    }
    pub(in crate::ui) fn add_manual_session(
        &mut self,
        raw: &str,
        name: &str,
    ) -> anyhow::Result<()> {
        let key = self.sessions.client.key(raw)?;
        let roots = self.verified_members();
        let mut links = self.session_links();
        let target = self
            .sessions
            .root
            .clone()
            .or_else(|| {
                links
                    .saved
                    .iter()
                    .find(|l| l.id == key)
                    .and_then(|l| l.cwd.clone())
            })
            .or_else(|| {
                self.sessions
                    .found
                    .iter()
                    .find(|m| m.link.id == key)
                    .map(|m| m.cwd.clone())
            })
            .or_else(|| {
                if roots.len() == 1 {
                    Some(roots[0].path.clone())
                } else {
                    None
                }
            });
        if let Some(path) = &target {
            ensure!(
                roots.iter().any(|t| t.path == *path),
                tr("工作树已变化，请重新选择")
            );
        }
        ensure!(
            self.prefs.ai.desktop(self.sessions.client) || target.is_some(),
            tr("请选择工作目录")
        );
        links.add_at(&key, name, &self.sessions.found, target)?;
        self.persist_sessions(links)
    }
    pub(super) fn open_ai(
        &mut self,
        link: Option<Link>,
        root: Option<PathBuf>,
        focus: Option<String>,
        cx: &mut Cx,
    ) {
        if self.queue_open {
            return;
        }
        let s = self.prefs.clone();
        let rows = self.verified_members();
        let tree = if let Some(ref path) = root {
            rows.iter().find(|t| t.path == *path).copied().cloned()
        } else if rows.len() == 1 {
            Some(rows[0].clone())
        } else {
            None
        };
        let task = self.active_task.clone();
        self.queue_open = true;
        let job = cx.background_executor().spawn(async move {
            if let Some(link) = &link
                && s.ai.desktop(link.tool())
            {
                let cwd = tree
                    .as_ref()
                    .map(|t| launcher::validate(t, &s))
                    .transpose()?;
                return terminal::open(link, cwd.as_deref(), "", &s.ai);
            }
            let tree = tree.context(tr("请重新关联会话，指定当前任务的工作树"))?;
            let path = launcher::validate(&tree, &s)?;
            if let Some(tid) = focus {
                terminal::focus(&path, &tid)
            } else if let Some(link) = link {
                terminal::open(&link, Some(&path), &tree.task_title, &s.ai)
            } else {
                terminal::open_terminal(&path, &tree.task_title, &s.ai)
            }
        });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |v, cx| {
                v.queue_open = false;
                if let Err(e) = result {
                    v.toast(e.to_string(), cx)
                } else if task == v.active_task {
                    v.discover_sessions(cx)
                }
                cx.notify();
            });
        })
        .detach();
    }
    pub(super) fn locate_terminals(&mut self, cx: &mut Cx) {
        let roots = self
            .verified_members()
            .iter()
            .map(|t| t.path.clone())
            .collect::<Vec<_>>();
        let generation = self.sessions.generation;
        let job = cx
            .background_executor()
            .spawn(async move { terminal::existing(&roots) });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |v, cx| {
                if v.sessions.generation != generation || v.panel != Panel::Terminals {
                    return;
                }
                match result {
                    Ok(ids) => {
                        if ids.is_empty() {
                            v.toast(tr("未找到当前工作树的 Ghostty 终端"), cx)
                        }
                        v.sessions.live = ids;
                    }
                    Err(e) => v.toast(e.to_string(), cx),
                }
                cx.notify()
            });
        })
        .detach();
    }
    pub(in crate::ui) fn terminal_page(&self, mut page: Div, cx: &Cx) -> Div {
        let system = cfg!(windows) || self.prefs.ai.system_terminal;
        page = page.child(
            row()
                .child(self.sub(if system {
                    tr("系统终端")
                } else {
                    "Ghostty"
                }))
                .child(flex())
                .when(!system, |r| {
                    r.child(self.outline("session-locate", tr("查找现有终端"), cx))
                }),
        );
        for (i, (path, tid)) in self.sessions.live.iter().enumerate() {
            page = page.child(
                self.setting_line()
                    .child(text(format!(
                        "{} · {}",
                        name(path),
                        tid.chars().take(8).collect::<String>()
                    )))
                    .child(flex())
                    .child(self.btn(format!("session-focus:{i}"), tr("定位 ↗"), false, cx)),
            );
        }
        page = page.child(self.sub(tr("工作树")));
        for (i, t) in self.verified_members().iter().enumerate() {
            page = page.child(
                self.setting_line()
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .child(text(t.repo_label()))
                            .child(self.muted(display(&t.path))),
                    )
                    .child(
                        self.btn(format!("session-terminal:{i}"), tr("打开终端"), false, cx)
                            .flex_none(),
                    ),
            );
        }
        if !system {
            page=page.child(self.hint(tr("查找仅匹配当前任务的工作目录。选择「定位」只切换焦点，已关闭的关联终端可重新打开。")))
        }
        page
    }
}
