use super::*;

fn command_action(key: &str, modifiers: Modifiers, enabled: bool) -> &'static str {
    let (primary, shifted) = if cfg!(windows) {
        (Modifiers::control(), Modifiers::control_shift())
    } else {
        (Modifiers::command(), Modifiers::command_shift())
    };
    if enabled && modifiers == shifted && key == "c" {
        return "copy";
    }
    if modifiers != primary {
        return "";
    }
    match key {
        "q" if cfg!(target_os = "macos") => "quit",
        "w" if cfg!(target_os = "macos") || enabled => "close-window",
        _ if !enabled => "",
        "f" => "focus",
        "b" => "side",
        "i" => "info",
        "k" => "quick",
        "," => "settings",
        "r" => "refresh",
        "[" => "back",
        "]" => "forward",
        _ => "",
    }
}

impl Grove {
    pub(super) fn begin_drag(&mut self, i: usize, j: usize, x: Pixels) {
        let width = |id: usize| match id {
            6 => self.layout.left,
            7 => self.layout.right,
            _ => self.layout.columns.iter().find(|c| c.0 == id).unwrap().1,
        };
        self.drag = Some(Drag {
            column: i,
            next: j,
            x: f32::from(x),
            left: width(i),
            right: width(j),
        });
    }
    pub(super) fn reset_width(&mut self, i: usize, j: usize) {
        match i {
            6 => self.prefs.side = 205.,
            7 => self.prefs.info = 304.,
            _ => {
                self.prefs.widths[i] = LANES[i];
                self.prefs.widths[j] = LANES[j]
            }
        }
    }
    pub(super) fn drag_move(&mut self, e: &MouseMoveEvent, _: &mut Window, cx: &mut Cx) {
        if self.settings_drag.is_some() {
            self.resize_settings(e);
            cx.notify();
            return;
        }
        if e.pressed_button == Some(MouseButton::Left)
            && let Some(d) = &self.drag
        {
            self.resize((f32::from(e.position.x) - d.x) / self.layout.z);
            cx.notify()
        }
    }
    fn resize(&mut self, dx: f32) {
        let Some(d) = &self.drag else { return };
        let i = d.column;
        let j = d.next;
        match i {
            6 => self.prefs.side = (d.left + dx).clamp(148., 440.),
            7 => self.prefs.info = (d.left - dx).clamp(238., 620.),
            _ => {
                let dx = dx.clamp(
                    MIN_WIDTH[i] - d.left,
                    (d.right - MIN_WIDTH[j]).max(MIN_WIDTH[i] - d.left),
                );
                for &(key, width) in &self.layout.columns {
                    self.prefs.widths[key] = width
                }
                self.prefs.widths[i] = d.left + dx;
                self.prefs.widths[j] = d.right - dx;
            }
        }
    }
    fn location(&self) -> Location {
        Location {
            filter: self.filter.clone(),
            task_offset: self.task_scroll.logical_scroll_top(),
            offset: self.scroll.0.borrow().base_handle.offset(),
            side_q: self.side_q.clone(),
            side_offset: self.side_scroll.offset(),
            tab: self.temporary_tab,
            origin: self.task_origin.clone(),
        }
    }
    fn navigate(&mut self, new: Filter, w: &mut Window, cx: &mut Cx) {
        self.batch = None;
        self.active_task.clear();
        if new != self.filter {
            let old = self.location();
            if new.task.is_empty() {
                self.task_origin = None;
            } else if self.filter.task != new.task && self.task_origin.is_none() {
                self.task_origin = Some(Arc::new(old.clone()));
            }
            self.prev.push(old);
            self.next.clear();
        }
        if new.task != self.filter.task || new.repo != self.filter.repo {
            self.side_q.clear();
            set_input(&self.side_search, "", w, cx);
            self.side_scroll.set_offset(Point::default());
        }
        self.temporary_tab = if !new.task.is_empty() {
            Some(true)
        } else if !new.repo.is_empty() {
            Some(false)
        } else {
            None
        };
        self.filter = new;
        set_input(&self.search, &self.filter.query, w, cx);
        self.rebuild(false);
        self.reveal_selection();
    }
    fn restore(&mut self, loc: Location, w: &mut Window, cx: &mut Cx) {
        self.batch = None;
        self.task_origin = loc.origin;
        self.temporary_tab = loc.tab;
        self.filter = loc.filter;
        self.side_q = loc.side_q;
        self.side_scroll.set_offset(loc.side_offset);
        set_input(&self.search, &self.filter.query, w, cx);
        set_input(&self.side_search, &self.side_q, w, cx);
        self.rebuild(false);
        if self.filter.task_view() {
            self.task_scroll.scroll_to(loc.task_offset)
        } else {
            self.scroll.0.borrow().base_handle.set_offset(loc.offset)
        }
    }
    pub(super) fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Cx) {
        let k = &e.keystroke;
        let key = k.key.as_str();
        let shortcuts = self.prefs.shortcuts;
        let modified =
            k.modifiers.platform || k.modifiers.control || k.modifiers.alt || k.modifiers.shift;
        let mut action = "";
        if self
            .fields
            .iter()
            .chain(&self.task_inputs)
            .chain([&self.search, &self.side_search, &self.repo_search])
            .any(|f| f.read(cx).is_composing())
        {
            return;
        }
        if !modified && self.popup_key(key, w, cx) {
            cx.stop_propagation();
            return;
        }
        if !modified
            && self.panel == Panel::None
            && self
                .task_inputs
                .iter()
                .any(|i| i.read(cx).focus_handle(cx).is_focused(w))
        {
            if matches!(key, "escape" | "enter") {
                self.focus.focus(w, cx);
            }
            return;
        }
        if modified {
            action = command_action(key, k.modifiers, shortcuts);
            if self.panel != Panel::None && !matches!(action, "quit" | "close-window") {
                return;
            }
        } else if key == "escape" {
            action = "escape"
        } else if self.panel == Panel::Quick {
            let len = self.quick.len();
            if key == "enter" {
                action = "confirm"
            } else if matches!(key, "up" | "down") {
                self.menu_index = if key == "up" {
                    self.menu_index.saturating_sub(1)
                } else {
                    (self.menu_index + 1).min(len.saturating_sub(1))
                };
                self.quick_scroll
                    .scroll_to_item(self.menu_index, ScrollStrategy::Nearest);
                cx.stop_propagation();
                cx.notify();
                return;
            }
        } else if self.panel == Panel::Iteration && key == "enter" {
            action = "iteration-save"
        } else if matches!(self.panel, Panel::Form(_)) && key == "enter" {
            action = "apply"
        } else if self.panel == Panel::None {
            action = match key {
                "f1" if shortcuts => "help",
                "/" if shortcuts && self.focus.is_focused(w) => "focus",
                "enter" => "open",
                "up" => "up",
                "down" => "down",
                "space"
                    if shortcuts && self.focus.is_focused(w) && !self.active_task.is_empty() =>
                {
                    "detail-favorite"
                }
                _ => "",
            };
            if shortcuts
                && matches!(key, "left" | "right")
                && self.focus.is_focused(w)
                && let Some(i) = self.divider
                && let Some(j) = self
                    .layout
                    .columns
                    .windows(2)
                    .find(|a| a[0].0 == i)
                    .map(|a| a[1].0)
            {
                self.begin_drag(i, j, px(0.));
                self.resize(if key == "left" { -4. } else { 4. });
                self.drag = None;
                self.save();
                cx.notify();
                cx.stop_propagation();
                return;
            }
        }
        if !action.is_empty() {
            cx.stop_propagation();
            w.prevent_default();
            self.act(action, w, cx)
        }
    }
    pub(super) fn show(&mut self, p: Panel, w: &mut Window, cx: &mut Cx) {
        self.popup = None;
        self.settings_drag = None;
        if self.draft.is_none() {
            self.settings_size = None;
        }
        self.menu_index = 0;
        self.sheet_scroll.set_offset(Point::default());
        self.panel = p;
        w.focus(&self.focus, cx);
        if matches!(self.panel, Panel::Quick | Panel::Apps(_)) {
            set_input(&self.fields[0], "", w, cx);
            self.field_values[0].clear();
            focus_input(&self.fields[0], w, cx);
            if self.panel == Panel::Quick {
                self.find_quick()
            } else {
                let work = cx
                    .background_executor()
                    .spawn(async { launcher::installed() });
                cx.spawn(async move |this, cx| {
                    let apps = work.await;
                    let _ = this.update(cx, |v, cx| {
                        v.app_list = apps;
                        cx.notify()
                    });
                })
                .detach()
            }
        }
    }
    pub(super) fn close(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.panel == Panel::Settings {
            self.stop_preview();
            self.draft = None;
            self.refresh_language(w, cx);
            self.rebuild(false)
        }
        self.show(Panel::None, w, cx)
    }
    pub(super) fn launch(&mut self, once: Option<String>, w: &mut Window, cx: &mut Cx) {
        let Some(i) = self.selected else { return };
        if self.queue_open {
            return;
        }
        let t = self.trees[i].clone();
        let app = once.unwrap_or_else(|| self.prefs.app(&t).to_owned());
        let s = self.prefs.clone();
        self.close(w, cx);
        self.queue_open = true;
        let what = format!("{} · {}", name(Path::new(&app)), name(&t.path));
        let work = cx.background_executor().spawn(async move {
            let result = launcher::launch(&t, &s, &app);
            (t, result)
        });
        cx.spawn(async move |this, cx| {
            let (t, out) = work.await;
            let _ = this.update(cx, |v, cx| {
                v.queue_open = false;
                match out {
                    Ok(_) => {
                        v.prefs.opened(&t, Local::now().timestamp());
                        v.save();
                        v.rebuild(false);
                        v.toast(tr_format!("已打开 {what}", "Opened {what}"), cx)
                    }
                    Err(e) => {
                        v.toast(tr_format!("打开失败 · {e}", "Cannot open · {e}"), cx);
                        if v.filter.selection == t.path && v.panel == Panel::None {
                            v.panel = Panel::Actions;
                            v.action_popup(None)
                        }
                    }
                }
                cx.notify()
            });
        })
        .detach();
    }
    pub(super) fn act(&mut self, cmd: &str, w: &mut Window, cx: &mut Cx) {
        self.pending_detail = None;
        let (op, arg) = cmd.split_once(':').unwrap_or((cmd, ""));
        let n = arg.parse::<usize>().unwrap_or(0);
        if op != "related" {
            self.last_member = None
        }
        let mut f = self.filter.clone();
        let mut save = false;
        if self.panel == Panel::Iteration && self.iteration_editor.saving {
            return;
        }
        if self.panel == Panel::Cleanup {
            self.cleanup_action(op, n, w, cx);
            cx.notify();
            return;
        }
        if self.panel == Panel::None
            && (op.starts_with("batch-")
                || self.batch.is_some()
                    && matches!(
                        op,
                        "escape" | "open" | "up" | "down" | "detail-favorite" | "info"
                    ))
        {
            self.batch_action(op, n, w, cx);
            cx.notify();
            return;
        }
        match op {
            k if k.starts_with("session-") => self.session_action(k, arg, w, cx),
            "edit-task-iteration" | "edit-tree-iteration" => {
                self.open_iteration(op == "edit-task-iteration", w, cx)
            }
            k if k.starts_with("iteration-") && self.panel == Panel::Iteration => {
                self.edit_iteration(k, n, w, cx)
            }
            "quit" => cx.quit(),
            "close-window" => w.remove_window(),
            "focus" => focus_input(&self.search, w, cx),
            "side" => {
                let show = self.layout.left == 0.;
                self.show_side = Some(show);
                if show && self.layout.width < 900. {
                    self.show_info = Some(false)
                }
            }
            "info" => {
                let show = self.layout.right == 0.;
                self.show_info = Some(show);
                if show && self.layout.width < 900. {
                    self.show_side = Some(false)
                }
            }
            "refresh" => {
                if let Some(flag) = &self.scan {
                    flag.store(true, Ordering::Relaxed)
                } else {
                    self.start_scan(cx)
                }
            }
            "retry" => {
                self.close(w, cx);
                self.start_scan(cx)
            }
            "errors" => self.show(Panel::Errors, w, cx),
            "help" => self.show(Panel::Help, w, cx),
            "about" => self.show(Panel::About, w, cx),
            "actions" => self.open_actions(None, w, cx),
            "copy-branch" => {
                if let Some(i) = self.selected {
                    let t = &self.trees[i];
                    copy(
                        if t.branch.is_empty() {
                            t.sha.clone()
                        } else {
                            t.branch.clone()
                        },
                        cx,
                    );
                    self.close(w, cx);
                    self.toast(tr("已复制分支或提交"), cx)
                }
            }
            "label" => {
                if let Some(i) = self.selected {
                    let dir = self.trees[i].git.clone();
                    self.label_text = tr("读取中…").into();
                    self.show(Panel::Label, w, cx);
                    let work = cx.background_executor().spawn(async move {
                        match Tag::read_file(&dir) {
                            Ok(bytes) => {
                                let mut value = serde_json::from_slice::<serde_json::Value>(&bytes)
                                    .ok()
                                    .and_then(|v| serde_json::to_string_pretty(&v).ok())
                                    .unwrap_or_else(|| {
                                        String::from_utf8_lossy(&bytes).into_owned()
                                    });
                                if let Some((end, _)) = value.char_indices().nth(16384) {
                                    value.truncate(end);
                                    value.push_str(tr("\n… 文件过长，仅显示前 16,384 个字符"));
                                }
                                value
                            }
                            Err(std::io::ErrorKind::NotFound) => {
                                tr("当前工作树没有标签。").to_owned()
                            }
                            Err(_) => tr("无法读取标签，请检查权限、文件类型与大小。").to_owned(),
                        }
                    });
                    cx.spawn(async move |this, cx| {
                        let value = work.await;
                        let _ = this.update(cx, |v, cx| {
                            if v.panel == Panel::Label && v.selected == Some(i) {
                                v.label_text = value;
                                cx.notify()
                            }
                        });
                    })
                    .detach()
                }
            }
            "stale" => self.show(Panel::Stale, w, cx),
            "quick" => self.show(Panel::Quick, w, cx),
            "path" => self.show(Panel::Path, w, cx),

            "groups" => self.show(Panel::Menu("groups"), w, cx),
            "period" => self.show(Panel::Menu("period"), w, cx),
            "iterations" => self.show(Panel::Menu("iterations"), w, cx),
            "languages" => self.show(Panel::Menu("languages"), w, cx),
            "crumbs" => self.show(Panel::Menu("crumbs"), w, cx),
            "sort" if arg.is_empty() => self.show(Panel::Menu("sort"), w, cx),
            "cancel" | "escape" => {
                if self.panel == Panel::Iteration {
                    self.cancel_iteration(w, cx)
                } else if self.panel == Panel::None {
                    if self.layout.overlay {
                        if self.layout.right > 0. {
                            self.show_info = Some(false)
                        } else {
                            self.show_side = Some(false)
                        }
                    } else if !f.query.is_empty() {
                        f.query.clear();
                        self.navigate(f, w, cx)
                    } else if !self.prev.is_empty() {
                        self.act("back", w, cx)
                    }
                    w.focus(&self.focus, cx)
                } else if matches!(self.panel, Panel::Form(_)) {
                    self.cancel_form(w, cx)
                } else if self.draft.is_some() && self.panel != Panel::Settings {
                    self.show(Panel::Settings, w, cx)
                } else {
                    self.close(w, cx)
                }
            }
            "up" | "down" => {
                let list = &self.results.visible;
                if !list.is_empty() {
                    let k = list
                        .iter()
                        .position(|&i| Some(i) == self.selected)
                        .unwrap_or_default();
                    self.choose(
                        list[if op == "up" {
                            k.saturating_sub(1)
                        } else {
                            (k + 1).min(list.len() - 1)
                        }],
                    );
                    self.reveal_selection()
                }
            }
            "surface" => {
                if self.layout.overlay {
                    self.show_side = Some(false);
                }
                self.prefs.task_view = arg == "tasks";
                self.save();
                f.scope = if self.prefs.task_view { TASKS } else { 0 };
                f.folded.clear();
                f.expanded = None;
                if f.scope == TASKS
                    && f.query.is_empty()
                    && f.lang.is_empty()
                    && f.repo.is_empty()
                    && f.task.is_empty()
                    && f.iteration.is_empty()
                    && f.period == Period::All
                    && let Some(i) = self.selected
                    && !self.trees[i].task_key().is_empty()
                {
                    f.expanded = Some(BTreeSet::from([self.trees[i].task_key().to_owned()]));
                }
                self.navigate(f, w, cx);
            }
            "task-detail" => {
                if let Some(Row::Task(task)) = self.results.rows.get(n) {
                    self.select_task(task.identity.clone(), w, cx);
                }
            }
            "phase" | "task-doc" | "pending-acceptance" => self.task_action(op, n, w, cx),
            "phase-filter" => {
                f.phase = n.checked_sub(1);
                self.close(w, cx);
                self.navigate(f, w, cx);
            }
            "iteration-groups" => {
                self.prefs.by_iteration = arg == "1";
                self.filter.folded.clear();
                self.close(w, cx);
                save = true;
            }
            "task-fold" | "expand-all" | "collapse-all" => {
                self.active_task.clear();
                if op == "expand-all" {
                    f.folded.clear();
                }
                let mut open = BTreeSet::new();
                for item in &self.results.rows {
                    if let Row::Task(task) = item
                        && (op == "expand-all" || op == "task-fold" && task.open)
                    {
                        open.insert(task.key.clone());
                    }
                }
                if op == "task-fold"
                    && let Some(Row::Task(task)) = self.results.rows.get(n)
                    && !open.remove(&task.key)
                {
                    open.insert(task.key.clone());
                    f.selection = self
                        .trees
                        .iter()
                        .filter(|t| {
                            t.task_key() == task.key && f.matches(t, &self.prefs, Local::now())
                        })
                        .min_by(|a, b| member_order(a, b))
                        .map(|t| t.path.clone())
                        .unwrap_or_default();
                }
                f.expanded = Some(open);
                self.filter = f;
                self.close(w, cx);
                self.rebuild(false);
            }
            "fold" => {
                if !f.folded.remove(arg) {
                    f.folded.insert(arg.into());
                }
                self.filter = f;
                self.rebuild(false)
            }

            "detail-favorite" if !self.active_task.is_empty() => {
                if !self.prefs.task_stars.remove(&self.active_task) {
                    self.prefs.task_stars.insert(self.active_task.clone());
                }
                self.save();
                if f.scope == FAVORITE_TASKS {
                    self.rebuild(false);
                }
            }
            "repos" | "tasks" | "iteration-tab" => {
                if !f.task.is_empty() || !f.repo.is_empty() {
                    f.task.clear();
                    f.repo.clear();
                    f.folded.clear();
                    self.navigate(f, w, cx);
                }
                self.temporary_tab = None;
                self.prefs.task_tab = op == "tasks";
                self.prefs.iteration_tab = op == "iteration-tab";
                set_input(&self.side_search, "", w, cx);
                save = true
            }
            "same-task" if self.task_origin.is_some() => {
                let origin = self.task_origin.clone().unwrap();
                self.prev.push(self.location());
                self.next.clear();
                self.close(w, cx);
                self.restore((*origin).clone(), w, cx);
            }
            "related" if self.results.visible.contains(&n) => {
                if self.selected != Some(n) {
                    self.choose(n);
                    self.reveal_selection();
                }
            }
            "locate" => {
                self.close(w, cx);
                self.reveal_selection();
            }
            "back" => {
                if let Some(old) = self.prev.pop() {
                    self.next.push(self.location());
                    self.restore(old, w, cx)
                }
            }
            "forward" => {
                if let Some(next) = self.next.pop() {
                    self.prev.push(self.location());
                    self.restore(next, w, cx)
                }
            }
            "scope" | "all-tasks" | "clear" | "home" | "facet" | "crumbrepo" | "crumbtask"
            | "by-version" | "task-id" | "same-task" | "related" => {
                if self.layout.overlay && self.layout.left > 0. {
                    self.show_side = Some(false);
                }
                let mut new = Filter::default();
                if f.task_view() && !matches!(op, "scope" | "crumbrepo" | "clear") {
                    new.scope = TASKS;
                }
                if op == "home" {
                    new.scope = f.scope
                }
                if matches!(op, "scope" | "all-tasks") {
                    new.scope = if op == "all-tasks" { TASKS } else { n };
                    if new.scope == TASKS || new.scope == 0 {
                        self.prefs.task_view = new.scope == TASKS;
                        self.save();
                    }
                }
                if op == "by-version" {
                    new.scope = TASKS;
                    new.iteration = arg.into();
                }
                if op == "facet" {
                    if self.temporary_tab.unwrap_or(self.prefs.task_tab) {
                        new.task = arg.into()
                    } else {
                        new.repo = arg.into()
                    }
                }
                if op == "related" {
                    new.task = self.trees[n].task_key().to_owned();
                    new.selection = self.trees[n].path.clone()
                }
                if matches!(op, "crumbrepo" | "crumbtask" | "task-id" | "same-task")
                    && let Some(i) = self.selected
                {
                    new.selection = self.trees[i].path.clone();

                    if op == "crumbrepo" {
                        new.repo = self.trees[i].repository().to_owned()
                    } else {
                        new.task = self.trees[i].task_key().to_owned()
                    }
                }
                if op == "clear" {
                    set_input(&self.side_search, "", w, cx)
                }
                self.close(w, cx);
                self.navigate(new, w, cx)
            }
            "sort" | "group" | "basis" => {
                match op {
                    "sort" => {
                        self.prefs.desc = if n == f.active_sort(&self.prefs) {
                            !self.prefs.desc
                        } else {
                            (5..=7).contains(&n)
                        };
                        self.prefs.sort = n;
                        if n == 5 || n == 6 {
                            self.prefs.created = n == 6
                        }
                    }
                    "group" => {
                        self.prefs.group = n;
                        self.filter.folded.clear()
                    }
                    _ => self.prefs.change_basis(n == 1),
                }
                self.close(w, cx);
                save = true
            }
            "lang" | "iteration" | "range" => {
                match op {
                    "lang" => f.lang = arg.into(),
                    "iteration" => f.iteration = arg.into(),
                    _ => {
                        f.period = match n {
                            1 => Period::Week,
                            2 => Period::Month,
                            3 => Period::Unknown,
                            _ => Period::All,
                        }
                    }
                }
                f.folded.clear();
                f.expanded = None;
                self.close(w, cx);
                self.navigate(f, w, cx);
            }
            "confirm" | "choose" if self.panel == Panel::Quick => {
                let k = if op == "confirm" { self.menu_index } else { n };
                if let Some(&i) = self.quick.get(k) {
                    let new = Filter {
                        scope: if f.task_view() && !self.trees[i].task_key().is_empty() {
                            TASKS
                        } else {
                            0
                        },
                        expanded: Some(BTreeSet::from([self.trees[i].task_key().to_owned()])),
                        selection: self.trees[i].path.clone(),
                        ..self.filter.quick_scope()
                    };
                    self.close(w, cx);
                    self.navigate(new, w, cx);
                    if self.selected == Some(i) {
                        self.launch(None, w, cx)
                    } else {
                        self.toast(tr("目标已不在筛选范围内，请重新选择"), cx)
                    }
                }
            }
            "open" if !self.active_task.is_empty() => self.resume_task(false, cx),
            "resume-task" | "open-changed" => self.resume_task(op == "open-changed", cx),
            "maintenance" | "disk" => self.maintain(false, w, cx),
            "task-cleanup" | "audit-clean" => self.maintain(true, w, cx),
            "task-overview" | "task-delivery" | "check-local" | "check-origin" | "copy-check" => {
                self.delivery_action(op, cx)
            }
            "copy-context" => {
                let content = grove::resume::context(&self.members(), &self.prefs, &self.task_docs);
                if !content.is_empty() {
                    copy(content, cx);
                    self.toast(tr("已复制任务上下文"), cx);
                }
            }
            "task-link" => {
                if let Some(url) = self.task_web.get(n)
                    && let Err(e) = grove::resume::open_web(url)
                {
                    self.toast(e.to_string(), cx);
                }
            }
            "only-changed" => {
                f.changed_only = !f.changed_only;
                f.expanded = None;
                f.folded.clear();
                self.filter = f;
                self.close(w, cx);
                self.rebuild(true);
            }
            "open" => self.launch(None, w, cx),
            "once" => self.show(Panel::Apps("once".into()), w, cx),
            "copy" | "reveal" | "repair" => {
                if let Some(i) = self.selected {
                    let t = &self.trees[i];

                    let msg = if op == "reveal" {
                        match launcher::validate(t, &self.prefs).and_then(|v| launcher::reveal(&v))
                        {
                            Ok(_) => tr_format!("已{}", "{}", tr(launcher::REVEAL)),
                            Err(e) => e.to_string(),
                        }
                    } else if op == "repair" {
                        copy(t.patch_prompt(), cx);
                        tr("已复制补标指令").into()
                    } else {
                        copy(display(&t.path), cx);
                        tr("已复制路径").into()
                    };
                    self.close(w, cx);
                    self.toast(msg, cx)
                }
            }
            "copy-version" => {
                copy(env!("CARGO_PKG_VERSION").into(), cx);
                self.toast(tr("已复制版本号"), cx)
            }
            "copy-ai" => {
                copy(tr(AI_RULE).into(), cx);
                self.toast(tr("已复制 AI 提示词"), cx)
            }
            _ => self.preference(cmd, w, cx),
        }
        if save {
            self.save();
            self.rebuild(false);
            self.reveal_selection()
        }
        cx.notify()
    }
}

#[cfg(test)]
mod tests {
    use super::{Modifiers, command_action};

    #[test]
    fn app_commands_need_the_exact_modifiers_and_the_opt_in() {
        let (plain, shifted) = if cfg!(windows) {
            (Modifiers::control(), Modifiers::control_shift())
        } else {
            (Modifiers::command(), Modifiers::command_shift())
        };
        for key in ["f", "k", "r", "b", "i", ",", "[", "]"] {
            assert_ne!(command_action(key, plain, true), "");
            assert_eq!(command_action(key, plain, false), "");
            assert_eq!(command_action(key, shifted, true), "");
            assert_eq!(
                command_action(key, Modifiers { alt: true, ..plain }, true),
                ""
            );
        }
        assert_eq!(command_action("c", plain, true), "");
        assert_eq!(command_action("c", shifted, true), "copy");
        assert_eq!(command_action("c", shifted, false), "");
        assert_eq!(command_action("q", shifted, true), "");
        assert_eq!(command_action("w", shifted, true), "");
        if cfg!(target_os = "macos") {
            assert_eq!(command_action("q", plain, false), "quit");
            assert_eq!(command_action("w", plain, false), "close-window");
        }
    }
}
