use chrono::Local;
use futures::StreamExt;
use gpui_kit::{
    base::TestSupportExt,
    component::{
        Sizable,
        input::{Input, InputEvent, InputState},
    },
    prelude::*,
    *,
};
use grove::{
    config::*,
    i18n::{self, Language, tr},
    launcher,
    model::{AI_RULE, Tag, Tree, display, name},
    query::*,
    scan, theme, tr_format,
};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
mod action;
mod batch;
mod delivery;
mod hub;
mod inspector;
mod iteration;
mod maintain;
mod popup;
mod preferences;
mod sessions;
mod settings;
mod sheets;
mod tasks;
mod view;
mod watch;
mod workspace;
gpui_kit::actions!(
    grove,
    [
        QuitGrove,
        ShowAbout,
        ShowSettings,
        ShowQuick,
        ShowHelp,
        RefreshTrees
    ]
);
fn shortcut(s: &str) -> String {
    if cfg!(windows) {
        s.replace('⌘', "Ctrl+")
    } else {
        s.to_owned()
    }
}
fn search_hint(enabled: bool) -> &'static str {
    match (cfg!(windows), enabled) {
        (true, true) => tr("搜索工作树  Ctrl+F"),
        (true, false) => tr("搜索工作树"),
        (false, true) => tr("搜索任务名、迭代、分支或模块   ⌘F"),
        (false, false) => tr("搜索任务名、迭代、分支或模块"),
    }
}
fn menu(cx: &mut App, enabled: bool) {
    let [settings, quick, refresh] = if cfg!(windows) {
        ["ctrl-,", "ctrl-k", "ctrl-r"]
    } else {
        ["cmd-,", "cmd-k", "cmd-r"]
    };
    let shortcuts = [
        KeyBinding::new(settings, ShowSettings, None),
        KeyBinding::new(quick, ShowQuick, None),
        KeyBinding::new(refresh, RefreshTrees, None),
        KeyBinding::new("f1", ShowHelp, None),
    ];
    if enabled {
        cx.bind_keys(shortcuts);
    } else {
        // AppKit derives menu accelerators from GPUI's keymap. Remove only Grove's
        // actions, keeping native window commands and input bindings in their order.
        let bindings = cx.key_bindings();
        let mut map = bindings.borrow_mut();
        let others: Vec<_> = map
            .bindings()
            .filter(|b| !shortcuts.iter().any(|s| s.action().partial_eq(b.action())))
            .cloned()
            .collect();
        if others.len() != map.bindings().len() {
            map.clear();
            map.add_bindings(others);
        }
    }
    update_menu_titles(cx);
}
fn update_menu_titles(cx: &mut App) {
    cx.set_menus([
        Menu::new("Grove").items([
            MenuItem::action(tr("关于 Grove"), ShowAbout),
            MenuItem::separator(),
            MenuItem::action(tr("设置…"), ShowSettings),
            MenuItem::separator(),
            MenuItem::action(tr("退出 Grove"), QuitGrove),
        ]),
        Menu::new(tr("工作树")).items([
            MenuItem::action(tr("快速打开…"), ShowQuick),
            MenuItem::action(tr("刷新"), RefreshTrees),
        ]),
        Menu::new(tr("帮助")).items([MenuItem::action(tr("Grove 帮助"), ShowHelp)]),
    ]);
}
type Cx<'a> = Context<'a, Grove>;
type Field = Entity<InputState>;
const TABS: [&str; 8] = [
    "通用",
    "外观",
    "工作区与扫描",
    "打开方式",
    "任务",
    "AI 标签",
    "键盘快捷键",
    "AI 与终端",
];
#[derive(Debug, Clone, PartialEq, Default)]
enum Panel {
    #[default]
    None,
    Settings,
    About,
    Help,
    Quick,
    Actions,
    Label,
    Iteration,
    Cleanup,
    Sessions,
    Terminals,
    Apps(String),
    Menu(&'static str),
    Errors,
    Form(String),
    Stale,
    Path,
}
#[derive(Default)]
struct Layout {
    z: f32,
    width: f32,
    height: f32,
    left: f32,
    right: f32,
    overlay: bool,
    columns: Vec<(usize, f32)>,
    row: f32,
}
struct Drag {
    column: usize,
    next: usize,
    x: f32,
    left: f32,
    right: f32,
}
#[derive(Clone)]
struct Location {
    filter: Filter,
    task_offset: ListOffset,
    offset: Point<Pixels>,
    side_q: String,
    side_offset: Point<Pixels>,
    tab: Option<bool>,
    origin: Option<Arc<Location>>,
}

// Progress is language-independent, including while a settings preview is open.
#[derive(Copy, Clone)]
enum ScanStatus {
    Ready,
    Empty,
    Scanning,
    Checking,
    Changes(usize, usize),
    Incomplete,
    Updated,
    Complete(usize),
}

impl ScanStatus {
    fn label(self) -> String {
        match self {
            Self::Ready => tr("就绪").into(),
            Self::Empty => tr("尚未添加目录").into(),
            Self::Scanning => tr("正在扫描…").into(),
            Self::Checking => tr("正在核对其余目录…").into(),
            Self::Changes(done, total) => tr_format!(
                "正在检查改动 · {done}/{total}",
                "Checking changes · {done}/{total}"
            ),
            Self::Incomplete => tr("结果不完整 · 重试").into(),
            Self::Updated => tr("增量更新完成").into(),
            Self::Complete(count) => {
                tr_format!("扫描完成 · {} 个目录", "Scanned {} folders", count)
            }
        }
    }
}
fn scan_error(e: &str) -> bool {
    e.starts_with("扫描 · ") || e.starts_with("Scan · ")
}
fn watch_error(e: &str) -> bool {
    e.starts_with("监听 · ") || e.starts_with("Watch · ")
}
struct Grove {
    sessions: sessions::SessionUi,
    delivery: delivery::Delivery,
    maintenance: maintain::Maintenance,
    batch: Option<grove::cleanup::Batch>,
    active_task: String,
    pending_detail: Option<Task<()>>,
    task_inputs: Vec<Field>,
    task_docs: Vec<PathBuf>,
    documents_job: Option<Task<()>>,
    document_stamp: Option<(PathBuf, std::time::SystemTime, u64)>,
    task_web: Vec<String>,
    db: Option<Store>,
    main_window: SavedWindow,
    save_resize: Option<(SavedWindow, Task<()>)>,
    prefs: Settings,
    draft: Option<Settings>,
    preview_scan: Option<Arc<AtomicBool>>,
    preview_report: Option<scan::Report>,
    expanded_project: String,
    last_member: Option<PathBuf>,
    trees: Vec<Tree>,
    facets: std::cell::OnceCell<view::Facets>,
    search_index: std::cell::OnceCell<SearchIndex>,
    filter: Filter,
    results: Results,
    prev: Vec<Location>,
    task_origin: Option<Arc<Location>>,
    next: Vec<Location>,
    panel: Panel,
    tab: usize,
    fields: Vec<Field>,
    search: Field,
    side_search: Field,
    repo_search: Field,
    focus: FocusHandle,
    task_scroll: ListState,
    scroll: UniformListScrollHandle,
    batch_scroll: UniformListScrollHandle,
    quick_scroll: UniformListScrollHandle,
    sheet_scroll: ScrollHandle,
    settings_scroll: ScrollHandle,
    info_scroll: ScrollHandle,
    side_scroll: ScrollHandle,
    show_side: Option<bool>,
    show_info: Option<bool>,
    temporary_tab: Option<bool>,
    selected: Option<usize>,
    selection_version: u64,
    menu_index: usize,
    popup: Option<popup::Popup>,
    popup_scroll: ScrollHandle,
    label_text: String,
    settings_size: Option<Size<f32>>,
    settings_drag: Option<settings::Resize>,
    app_list: Map<PathBuf>,
    layout: Layout,
    pal: [u32; 12],
    dark: bool,
    logo: Arc<Image>,
    errors: Vec<String>,
    status: ScanStatus,
    notice: String,
    serial: u64,
    scan: Option<Arc<AtomicBool>>,
    priority: scan::Priority,
    monitor: watch::Monitor,
    workspace_ui: workspace::WorkspaceUi,
    iteration_editor: iteration::Editor,
    project_tab: bool,
    drag: Option<Drag>,
    divider: Option<usize>,
    editing: String,
    form_parent: Panel,
    side_q: String,
    field_values: Vec<String>,
    queue_open: bool,
    quick: Vec<usize>,
    refresh_theme: bool,
}
// Windows draws a native caption and frame outside GPUI's client area.
const MIN_HEIGHT: f32 = if cfg!(windows) { 380. } else { 430. };
const MIN_WINDOW_WIDTH: f32 = 530.;
fn centered_window(area: Bounds<Pixels>, size: Size<Pixels>) -> Bounds<Pixels> {
    // AppKit rounds both edges outwards if the centered origin is fractional.
    let origin = area.center() - (size / 2.).into();
    Bounds::new(point(origin.x.round(), origin.y.round()), size)
}
fn initial_bounds(area: Bounds<Pixels>) -> Bounds<Pixels> {
    let vertical_margin = if cfg!(windows) { 56. } else { 24. };
    let size = size(
        (area.size.width - px(24.)).clamp(px(MIN_WINDOW_WIDTH), px(1280.)),
        (area.size.height - px(vertical_margin)).clamp(px(MIN_HEIGHT), px(800.)),
    );
    centered_window(area, size)
}
fn valid_window(s: &SavedWindow) -> bool {
    s.width.is_finite()
        && s.height.is_finite()
        && s.width >= MIN_WINDOW_WIDTH
        && s.height >= MIN_HEIGHT
}
fn restore_window(area: Bounds<Pixels>, saved: Option<SavedWindow>) -> WindowBounds {
    let Some(saved) = saved.filter(valid_window) else {
        return WindowBounds::Windowed(initial_bounds(area));
    };
    // Window sizes are in logical pixels. Only the first launch uses the 1280 × 800 cap.
    let available = if cfg!(windows) {
        area.size - size(px(24.), px(56.))
    } else {
        area.size
    };
    let size = size(
        px(saved.width).min(available.width.max(px(MIN_WINDOW_WIDTH))),
        px(saved.height).min(available.height.max(px(MIN_HEIGHT))),
    );
    let bounds = centered_window(area, size);
    if saved.maximized {
        WindowBounds::Maximized(bounds)
    } else {
        WindowBounds::Windowed(bounds)
    }
}

fn window_size(bounds: WindowBounds, maximized: bool, last: SavedWindow) -> SavedWindow {
    match bounds {
        WindowBounds::Fullscreen(_) => last,
        WindowBounds::Windowed(b) if !maximized => Some(SavedWindow {
            width: b.size.width.into(),
            height: b.size.height.into(),
            maximized: false,
        })
        .filter(valid_window)
        .unwrap_or(last),
        _ => SavedWindow {
            maximized: true,
            ..last
        },
    }
}
pub fn run() {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(|cx| {
            gpui_kit::init(cx);
            cx.on_action(|_: &QuitGrove, cx| cx.quit());
            #[cfg(target_os = "macos")]
            cx.bind_keys([KeyBinding::new("cmd-q", QuitGrove, None)]);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit()
                }
            })
            .detach();
            let db = Store::open(&data_dir());
            let saved = db
                .as_ref()
                .ok()
                .and_then(|db| db.main_window().ok().flatten());
            let display = cx.active_display().or_else(|| cx.primary_display());
            let bounds = display
                .as_ref()
                .map(|d| restore_window(d.visible_bounds(), saved));
            let options = WindowOptions {
                display_id: display.map(|d| d.id()),
                window_bounds: bounds,
                window_min_size: Some(size(px(MIN_WINDOW_WIDTH), px(MIN_HEIGHT))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Grove".into()),
                    appears_transparent: !cfg!(windows),
                    traffic_light_position: cfg!(target_os = "macos")
                        .then(|| point(px(13.), px(14.))),
                }),
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, move |w, cx| {
                cx.new(|cx| Grove::new(w, cx, db, bounds))
            })
            .detach_and_log_err(cx);
            cx.activate(true);
        })
}
fn set_input(input: &Field, value: &str, w: &mut Window, cx: &mut Cx) {
    if input.read(cx).value().as_ref() != value {
        input.update(cx, |i, cx| i.set_value(value.to_string(), w, cx))
    }
}
fn focus_input(input: &Field, w: &mut Window, cx: &mut Cx) {
    input.update(cx, |i, cx| i.focus(w, cx))
}
fn copy(text: String, cx: &mut Cx) {
    cx.write_to_clipboard(ClipboardItem::new_string(text))
}
fn dark_window(w: &Window) -> bool {
    matches!(
        w.appearance(),
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
}
impl Grove {
    fn new(
        w: &mut Window,
        cx: &mut Cx,
        db: anyhow::Result<Store>,
        bounds: Option<WindowBounds>,
    ) -> Self {
        let dir = data_dir();
        let mut errors = vec![];
        let mut db = match db {
            Ok(s) => Some(s),
            Err(e) => {
                errors.push(e.to_string());
                None
            }
        };
        let mut prefs = match db.as_ref().map(Store::read) {
            Some(Ok(s)) => s,
            Some(Err(e)) => {
                errors.push(e.to_string());
                db = None;
                Settings::default()
            }
            None => Settings::default(),
        };
        let mut changed = false;
        for p in std::env::args_os()
            .skip(1)
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
        {
            if prefs.add_root(&p).is_ok() {
                changed = true
            }
        }
        errors.extend(theme::load(&dir.join("themes"), &mut prefs));
        let trees = match db.as_ref().map(|db| db.cached(&prefs)) {
            Some(Ok(t)) => t,
            Some(Err(e)) => {
                errors.push(e.to_string());
                vec![]
            }
            None => vec![],
        };
        let focus = cx.focus_handle();
        focus.focus(w, cx);
        prefs.language.activate();
        gpui_kit::component::set_locale(prefs.language.locale());
        menu(cx, prefs.shortcuts);
        let search = cx.new(|cx| InputState::new(w, cx).placeholder(search_hint(prefs.shortcuts)));
        let side_search = cx.new(|cx| InputState::new(w, cx).placeholder(tr("筛选侧栏")));
        let repo_search = cx.new(|cx| InputState::new(w, cx).placeholder(tr("搜索项目")));
        cx.subscribe(&repo_search, |v, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                v.settings_scroll.set_offset(Point::default());
                cx.notify()
            }
        })
        .detach();
        cx.subscribe(&search, |v, field, event, cx| {
            if matches!(event, InputEvent::Change) {
                let q = field.read(cx).value().to_string();
                if v.filter.query != q {
                    v.filter.query = q;
                    v.filter.expanded = None;
                    v.filter.folded.clear();
                    v.rebuild(true);
                    cx.notify()
                }
            }
        })
        .detach();
        cx.subscribe(&side_search, |v, field, event, cx| {
            if matches!(event, InputEvent::Change) {
                v.side_q = field.read(cx).value().to_string();
                cx.notify()
            }
        })
        .detach();
        let mut fields = vec![];
        for n in 0..4 {
            let input = cx.new(|cx| InputState::new(w, cx));
            cx.subscribe(&input, move |v, field, event, cx| {
                if matches!(event, InputEvent::Change) {
                    v.field_values[n] = field.read(cx).value().to_string();
                    if n == 0 {
                        v.menu_index = 0;
                        v.sheet_scroll.set_offset(Point::default());
                        if v.panel == Panel::Quick {
                            v.find_quick()
                        }
                        if let Panel::Form(ref a) = v.panel
                            && a.starts_with("color:")
                        {
                            v.preview_color()
                        }
                    }
                    cx.notify();
                }
            })
            .detach();
            fields.push(input);
        }
        cx.observe_window_activation(w, |v, w, cx| {
            if w.is_window_active() {
                if v.prefs.discover_sessions
                    && !v.active_task.is_empty()
                    && matches!(v.panel, Panel::None | Panel::Sessions)
                {
                    v.discover_sessions(cx);
                }
                v.flush_updates(cx)
            }
        })
        .detach();
        cx.observe_window_appearance(w, |v, _, cx| {
            v.refresh_theme = true;
            cx.notify()
        })
        .detach();
        let opening = bounds.unwrap_or_else(|| w.window_bounds());
        let normal = opening.get_bounds().size;
        let main_window = SavedWindow {
            width: normal.width.into(),
            height: normal.height.into(),
            maximized: matches!(opening, WindowBounds::Maximized(_)),
        };
        cx.observe_window_bounds(w, |v, w, cx| {
            let next = window_size(w.window_bounds(), w.is_maximized(), v.main_window);
            // AppKit reports intermediate sizes during zoom. Always use the last
            // settled frame as the restore size, never a frame from the animation.
            if next == v.main_window {
                v.save_resize = None;
            } else if v.save_resize.as_ref().is_none_or(|(size, _)| *size != next) {
                let timer = cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(250))
                        .await;
                    let _ = this.update(cx, |v, _| v.flush_window());
                });
                v.save_resize = Some((next, timer));
            }
            v.show_side = None;
            v.show_info = None;
            cx.notify()
        })
        .detach();
        cx.on_release(|v, _| v.flush_window()).detach();
        cx.on_app_quit(|v, _| {
            v.flush_window();
            async {}
        })
        .detach();
        let mut filter = Filter::default();
        if prefs.task_view {
            filter.scope = TASKS;
        }
        let task_inputs = Self::task_fields(w, cx);
        let mut this = Self {
            sessions: Default::default(),
            main_window,
            save_resize: None,
            delivery: Default::default(),
            maintenance: Default::default(),
            batch: None,
            active_task: String::new(),
            pending_detail: None,
            task_inputs,
            task_docs: vec![],
            documents_job: None,
            document_stamp: None,
            task_web: vec![],
            db,
            prefs,
            draft: None,
            preview_scan: None,
            preview_report: None,
            expanded_project: String::new(),
            last_member: None,
            trees,
            filter,
            results: Results::default(),
            prev: vec![],
            task_origin: None,
            next: vec![],
            panel: Panel::None,
            tab: 0,
            fields,
            search,
            side_search,
            repo_search,
            focus,
            task_scroll: ListState::new(0, ListAlignment::Top, px(100.)),
            facets: Default::default(),
            search_index: Default::default(),
            scroll: UniformListScrollHandle::new(),
            batch_scroll: UniformListScrollHandle::new(),
            quick_scroll: UniformListScrollHandle::new(),
            sheet_scroll: ScrollHandle::new(),
            settings_scroll: ScrollHandle::new(),
            info_scroll: ScrollHandle::new(),
            side_scroll: ScrollHandle::new(),
            show_side: None,
            show_info: None,
            temporary_tab: None,
            selected: None,
            selection_version: 0,
            menu_index: 0,
            popup: None,
            popup_scroll: ScrollHandle::new(),
            label_text: String::new(),
            settings_size: None,
            settings_drag: None,
            app_list: Map::new(),
            layout: Layout::default(),
            pal: [0; 12],
            dark: dark_window(w),
            logo: Arc::new(Image::from_bytes(
                ImageFormat::Png,
                include_bytes!("../../assets/grove.png").to_vec(),
            )),
            errors,
            status: ScanStatus::Ready,
            notice: String::new(),
            serial: 0,
            scan: None,
            priority: Default::default(),
            monitor: watch::Monitor::new(),
            workspace_ui: Default::default(),
            iteration_editor: Default::default(),
            project_tab: false,
            drag: None,
            divider: None,
            editing: String::new(),
            form_parent: Panel::None,
            side_q: String::new(),
            field_values: vec![String::new(); 4],
            queue_open: false,
            quick: vec![],
            refresh_theme: true,
        };
        if changed {
            this.save()
        }
        this.task_scroll
            .set_scroll_handler(cx.listener(|v, e: &ListScrollEvent, _, cx| {
                v.prioritize_range(e.visible_range.start);
                cx.notify();
            }));
        this.start_scan(cx);
        Self::subscribe_updates(cx);
        this
    }
    fn refresh_language(&mut self, w: &mut Window, cx: &mut Cx) {
        let language = self.cfg().language;
        if i18n::english() == (language == Language::English) {
            return;
        }
        language.activate();
        gpui_kit::component::set_locale(language.locale());
        update_menu_titles(cx);
        let shortcuts = self.prefs.shortcuts;
        for (field, hint) in [
            (&self.search, search_hint(shortcuts)),
            (&self.side_search, tr("筛选侧栏")),
            (&self.repo_search, tr("搜索项目")),
        ]
        .into_iter()
        .chain(self.task_inputs.iter().zip(Self::task_hints()))
        {
            field.update(cx, |input, cx| input.set_placeholder(hint, w, cx));
        }
        self.invalidate_index();
        self.rebuild(false);
        cx.notify();
    }
    fn cfg(&self) -> &Settings {
        self.draft.as_ref().unwrap_or(&self.prefs)
    }
    fn flush_window(&mut self) {
        let Some((size, _timer)) = self.save_resize.take() else {
            return;
        };
        self.main_window = size;
        if let Some(db) = &self.db
            && let Err(e) = db.save_main_window(self.main_window)
        {
            self.errors.push(tr_format!(
                "保存主窗口大小失败 · {e}",
                "Cannot save window size · {e}"
            ));
        }
    }
    fn invalidate_index(&mut self) {
        self.facets.take();
        self.search_index.take();
    }
    fn index(&self) -> &SearchIndex {
        self.search_index
            .get_or_init(|| SearchIndex::build(&self.trees, self.cfg()))
    }
    fn save(&mut self) {
        self.invalidate_index();
        if let Some(db) = &self.db {
            if let Err(e) = db.save(&self.prefs) {
                self.errors.push(e.to_string());
                self.notice = tr("保存失败，仅在当前窗口生效").into()
            }
        } else {
            self.notice = tr("设置不可写，仅在当前窗口生效").into()
        }
    }
    fn promote_visible(&self) {
        let start = if self.filter.task_view() {
            self.task_scroll.logical_scroll_top().item_ix
        } else {
            0
        };
        self.prioritize_range(start);
    }
    fn prioritize_range(&self, start: usize) {
        if self.scan.is_none() {
            return;
        }
        let mut paths = Vec::new();
        let mut push = |i: usize| paths.push(self.trees[i].path.clone());
        let mut tasks = BTreeSet::new();
        if !self.active_task.is_empty() {
            tasks.insert(self.active_task.as_str());
        }
        if let Some(i) = self.selected {
            push(i);
            if tasks.is_empty() && !self.trees[i].task_identity.is_empty() {
                tasks.insert(&self.trees[i].task_identity);
            }
        }
        for (i, t) in self.trees.iter().enumerate() {
            if tasks.contains(t.task_identity.as_str()) {
                push(i)
            }
        }
        for row in self.results.rows.iter().skip(start).take(25) {
            match row {
                Row::Tree(i) => push(*i),
                Row::Task(task) => {
                    tasks.insert(&task.identity);
                }
                _ => (),
            }
        }
        for (i, t) in self.trees.iter().enumerate() {
            if tasks.contains(t.task_identity.as_str()) {
                push(i)
            }
        }
        let mut seen = std::collections::HashSet::new();
        paths.retain(|p| seen.insert(p.clone()));
        self.priority.promote(paths);
    }
    fn publish_progress(&mut self, steps: Vec<scan::Progress>, cx: &mut Cx) {
        let mut indices: std::collections::HashMap<_, _> = self
            .trees
            .iter()
            .enumerate()
            .map(|(i, t)| (t.path.clone(), i))
            .collect();
        let mut inventory = false;
        for step in steps {
            match step {
                scan::Progress::Inventory(batch) => {
                    inventory = true;
                    for t in batch {
                        if let Some(&i) = indices.get(&t.path) {
                            self.trees[i] = t;
                        } else {
                            indices.insert(t.path.clone(), self.trees.len());
                            self.trees.push(t);
                        }
                    }
                }
                scan::Progress::Status(path, c) => {
                    if let Some(&i) = indices.get(&path)
                        && !self.trees[i].unverified
                    {
                        self.trees[i].changes = c;
                        self.trees[i].checking = false;
                    }
                }
            }
        }
        let total = self.trees.iter().filter(|t| !t.unverified).count();
        let done = self
            .trees
            .iter()
            .filter(|t| !t.unverified && !t.checking)
            .count();
        self.status = if done < total {
            ScanStatus::Changes(done, total)
        } else {
            ScanStatus::Checking
        };
        if inventory {
            self.invalidate_index();
        }
        if inventory || searches_changes(&self.filter.query) || self.filter.changed_only {
            self.rebuild(false);
        } else if self.filter.task_view() {
            let mut counts = std::collections::HashMap::new();
            let now = Local::now();
            for t in self
                .trees
                .iter()
                .filter(|t| t.changes.has_changes() && self.filter.matches(t, self.cfg(), now))
            {
                *counts.entry(t.task_key()).or_insert(0usize) += 1;
            }
            for row in &mut self.results.rows {
                if let Row::Task(task) = row {
                    task.modified = counts.get(task.key.as_str()).copied().unwrap_or_default();
                }
            }
        }
        if inventory {
            self.monitor.configure(&self.prefs, &self.trees);
            if !self.active_task.is_empty() {
                self.discover_sessions(cx)
            }
        }
        if self.panel == Panel::Quick {
            self.find_quick();
        }
        cx.notify();
    }
    fn start_scan(&mut self, cx: &mut Cx) {
        self.run_scan(None, cx);
    }
    fn run_scan(&mut self, updates: Option<BTreeSet<PathBuf>>, cx: &mut Cx) {
        self.batch = None;
        self.maintenance.reset();
        self.delivery.reset();
        if let Some(flag) = self.scan.take() {
            flag.store(true, Ordering::Relaxed)
        }
        let s = self.prefs.clone();
        self.trees.retain(|t| t.in_scope(&s));
        self.invalidate_index();
        self.monitor.configure(&s, &self.trees);
        self.rebuild(false);
        if s.roots.is_empty() {
            self.status = ScanStatus::Empty;
            if let Some(db) = &mut self.db {
                let _ = db.replace(&[]);
            }
            return;
        }
        let flag = Arc::new(AtomicBool::new(false));
        self.scan = Some(flag.clone());
        self.status = ScanStatus::Scanning;
        let incremental = updates.is_some();
        if !incremental {
            self.monitor.full_scan();
        }
        self.priority = scan::Priority::default();
        self.promote_visible();
        let priority = self.priority.clone();
        let previous = self.trees.clone();
        let cancel = flag.clone();
        let selection_version = self.selection_version;
        let (tx, mut rx) = futures::channel::mpsc::unbounded();
        let task = cx.background_executor().spawn(async move {
            if let Some(paths) = updates {
                return scan::refresh(&s, &cancel, previous, paths);
            }
            scan::progressive(&s, &cancel, &previous, &priority, |step| {
                if tx.unbounded_send(step).is_err() {
                    cancel.store(true, Ordering::Relaxed);
                }
            })
        });
        cx.spawn(async move |view, cx| {
            while let Some(step) = rx.next().await {
                if matches!(step, scan::Progress::Status(..)) {
                    cx.background_executor()
                        .timer(Duration::from_millis(65))
                        .await;
                }
                let mut steps = vec![step];
                while let Ok(step) = rx.try_recv() {
                    steps.push(step);
                }
                let ok = view.update(cx, |v, cx| {
                    if !v.scan.as_ref().is_some_and(|f| Arc::ptr_eq(&flag, f)) {
                        return false;
                    }
                    if !flag.load(Ordering::Relaxed) {
                        v.publish_progress(steps, cx);
                    }
                    true
                });
                if !matches!(ok, Ok(true)) {
                    return;
                }
            }
            let mut report = task.await;
            let _ = view.update(cx, |v, cx| {
                if !v.scan.as_ref().is_some_and(|f| Arc::ptr_eq(&flag, f)) {
                    return;
                }
                v.scan = None;
                report.reconcile(&v.trees, &v.prefs);
                let prev_selection = v.filter.selection.clone();
                let previous = v.selected.map(|i| v.trees[i].common.clone());
                let prior = std::mem::replace(&mut v.trees, report.trees);
                v.invalidate_index();
                v.monitor.configure(&v.prefs, &v.trees);
                if !report.stopped && grove::maintenance::remember(&mut v.prefs, &v.trees) {
                    if let Some(d) = &mut v.draft {
                        d.history.clone_from(&v.prefs.history);
                    }
                    v.save();
                }
                if !report.stopped
                    && report.errors.is_empty()
                    && grove::discovery::migrate(&mut v.prefs, &v.trees)
                {
                    if let Some(d) = &mut v.draft {
                        grove::discovery::migrate(d, &v.trees);
                    }
                    v.save();
                }
                if !report.stopped
                    && report.errors.is_empty()
                    && (!v.filter.task.is_empty()
                        && !v.trees.iter().any(|t| t.task_key() == v.filter.task)
                        || !v.filter.repo.is_empty()
                            && !v.trees.iter().any(|t| t.repository() == v.filter.repo))
                {
                    v.filter.task.clear();
                    v.filter.repo.clear();
                    v.task_origin = None;
                }
                v.errors.retain(|e| !scan_error(e));
                v.errors.extend(
                    report
                        .errors
                        .into_iter()
                        .map(|e| tr_format!("扫描 · {e}", "Scan · {e}")),
                );
                v.status = if report.stopped || v.errors.iter().any(|e| scan_error(e)) {
                    ScanStatus::Incomplete
                } else if incremental {
                    ScanStatus::Updated
                } else {
                    ScanStatus::Complete(report.visited)
                };
                v.rebuild(false);
                if !v.active_task.is_empty() {
                    v.discover_sessions(cx);
                }
                if !incremental
                    && v.selection_version == selection_version
                    && v.active_task.is_empty()
                    && !v.filter.task_view()
                    && v.filter.query.is_empty()
                    && v.prev.is_empty()
                {
                    v.reveal_selection();
                }
                if v.panel == Panel::Quick {
                    v.find_quick();
                    v.menu_index = 0;
                } else if (prev_selection != v.filter.selection
                    || v.selected.map(|i| &v.trees[i].common) != previous.as_ref())
                    && matches!(
                        &v.panel,
                        Panel::Actions
                            | Panel::Apps(_)
                            | Panel::Form(_)
                            | Panel::Stale
                            | Panel::Label
                    )
                    && !matches!(&v.panel,Panel::Form(k) if !k.starts_with("test:"))
                    && !matches!(&v.panel,Panel::Apps(k) if k!="once")
                {
                    v.popup = None;
                    v.panel = if v.draft.is_some() {
                        Panel::Settings
                    } else {
                        Panel::None
                    };
                    v.toast(tr("工作树已刷新，请重新选择目标"), cx);
                }
                if let Some(db) = &mut v.db
                    && !report.stopped
                    && let Err(e) = db.replace_delta(
                        &v.trees,
                        if incremental && v.errors.is_empty() {
                            &prior
                        } else {
                            &[]
                        },
                    )
                {
                    v.errors.push(e.to_string())
                }
                cx.notify()
            });
        })
        .detach();
    }
    fn rebuild(&mut self, top: bool) {
        let offset = self.task_scroll.logical_scroll_top();
        self.results = if self.filter.query.is_empty() {
            self.filter.run(&self.trees, self.cfg(), Local::now())
        } else {
            self.filter
                .run_indexed(&self.trees, self.cfg(), Local::now(), self.index())
        };
        if self.filter.task_view() {
            self.task_scroll.reset(self.results.rows.len());
            if !top {
                self.task_scroll.scroll_to(ListOffset {
                    item_ix: offset
                        .item_ix
                        .min(self.results.rows.len().saturating_sub(1)),
                    ..offset
                });
            }
        }
        if let Some(previous) = self.batch.take()
            && previous.tasks == self.filter.task_view()
            && self.filter.scope != HISTORY
        {
            let mut updated =
                grove::cleanup::Batch::new(&self.trees, self.cfg(), &self.filter, Local::now());
            let prior_recommendations: BTreeSet<_> = previous
                .items
                .iter()
                .filter(|c| c.recommended)
                .map(|c| &c.key)
                .collect();
            updated.picked = updated
                .items
                .iter()
                .filter(|c| {
                    c.selectable
                        && previous.picked.contains(&c.key)
                        && (c.recommended || !prior_recommendations.contains(&c.key))
                })
                .map(|c| c.key.clone())
                .collect();
            self.batch = Some(updated);
        }
        if !self.active_task.is_empty()
            && !self
                .results
                .rows
                .iter()
                .any(|r| matches!(r,Row::Task(t) if t.identity==self.active_task))
        {
            self.active_task.clear();
        }
        let prior = self
            .results
            .visible
            .iter()
            .copied()
            .find(|&i| self.trees[i].path == self.filter.selection);
        self.selected = if top {
            self.results.first
        } else {
            prior.or(self.results.first)
        };
        if let Some(i) = self.selected {
            if self.trees[i].path != self.filter.selection {
                self.info_scroll.set_offset(Point::default());
            }
            self.filter.selection = self.trees[i].path.clone();
        } else {
            self.filter.selection.clear();
        }
        self.promote_visible();
        if top {
            if self.filter.task_view() {
                self.task_scroll.scroll_to(ListOffset::default());
            } else {
                self.scroll.scroll_to_item(0, ScrollStrategy::Top)
            }
        }
    }
    fn reveal_selection(&mut self) {
        if let Some(i) = self.selected
            && let Some(n) = self.results.rows.iter().position(|r| *r == Row::Tree(i))
        {
            if self.filter.task_view() {
                self.task_scroll.scroll_to_reveal_item(n)
            } else {
                self.scroll.scroll_to_item(n, ScrollStrategy::Nearest)
            }
        }
    }
    fn choose(&mut self, i: usize) {
        if !self.active_task.is_empty() {
            self.active_task.clear();
            self.info_scroll.set_offset(Point::default());
        }
        self.selection_version = self.selection_version.wrapping_add(1);
        if !self.selected.is_some_and(|old| {
            old == i
                || (!self.trees[i].task_key().is_empty()
                    && self.trees[old].task_key() == self.trees[i].task_key())
        }) {
            self.info_scroll.set_offset(Point::default())
        }
        self.selected = Some(i);
        self.filter.selection = self.trees[i].path.clone();
        self.promote_visible();
    }
    fn find_quick(&mut self) {
        self.quick_scroll.scroll_to_item(0, ScrollStrategy::Top);
        self.quick = self.filter.quick_indexed(
            &self.field_values[0],
            &self.trees,
            &self.prefs,
            Local::now(),
            self.index(),
        );
    }
    fn toast(&mut self, text: impl Into<String>, cx: &mut Cx) {
        self.notice = text.into();
        self.serial += 1;
        let serial = self.serial;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(4)).await;
            let _ = this.update(cx, |v, cx| {
                if v.serial == serial {
                    v.notice.clear();
                    cx.notify()
                }
            });
        })
        .detach()
    }
}
