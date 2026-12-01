//! Application state, actions, keyboard handling and the update loop.

use std::collections::HashSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use eframe::egui::{self, Context, Event, Key, Pos2, Rect, TextureHandle};

use crate::config::{Config, SortKey, ViewMode};
use crate::desktop::{self, DesktopApp};
use crate::fs::{self as fsu, Entry};
use crate::icons::IconCache;
use crate::mounts::{self, Mount};
use crate::ops::{ConflictPolicy, JobShared, Ops};
use crate::search::{self, SearchHandle, SearchMsg};
use crate::theme::Theme;
use crate::trash::{self, TrashItem};
use crate::undo::{UndoEntry, UndoStack};

// ---------------------------------------------------------------------------
// Panes and tabs
// ---------------------------------------------------------------------------

/// State of a running recursive search attached to a pane.
pub struct SearchSession {
    pub query: String,
    pub handle: SearchHandle,
    pub results: Vec<Entry>,
    pub done: bool,
    pub error: Option<String>,
}

/// One file view: its location, history, entries, selection and view state.
pub struct Pane {
    pub id: u64,
    pub path: PathBuf,
    pub history: Vec<PathBuf>,
    pub hist_pos: usize,
    pub entries: Vec<Entry>,
    pub selected: HashSet<PathBuf>,
    pub anchor_path: Option<PathBuf>,
    pub cursor_path: Option<PathBuf>,
    pub view: ViewMode,
    pub sort: SortKey,
    pub ascending: bool,
    pub filter: String,
    pub search: Option<SearchSession>,
    pub error: Option<String>,
    pub scroll_to: Option<PathBuf>,
    pub scroll_top: bool,
    pub scroll_offset: f32,
    pub free: Option<(u64, u64)>,
    pub dir_mtime: Option<SystemTime>,
    pub last_poll: Instant,
    pub icon_size: f32,
    pub folders_first: bool,
    pub columns: usize,
    pub content_rect: Rect,
    pub item_rects: Vec<(Rect, PathBuf)>,
    pub last_click: Option<(PathBuf, Instant)>,
    vis_cache: std::cell::RefCell<(VisKey, Vec<usize>)>,
}

#[derive(Clone, PartialEq)]
struct VisKey {
    filter: String,
    has_search: bool,
    search_done: bool,
    entries: usize,
    results: usize,
    hidden: bool,
}

impl Pane {
    pub fn new(
        id: u64,
        path: PathBuf,
        view: ViewMode,
        sort: SortKey,
        ascending: bool,
        icon_size: f32,
    ) -> Self {
        let mut pane = Self {
            id,
            path,
            history: Vec::new(),
            hist_pos: 0,
            entries: Vec::new(),
            selected: HashSet::new(),
            anchor_path: None,
            cursor_path: None,
            view,
            sort,
            ascending,
            filter: String::new(),
            search: None,
            error: None,
            scroll_to: None,
            scroll_top: true,
            scroll_offset: 0.0,
            free: None,
            dir_mtime: None,
            last_poll: Instant::now(),
            icon_size,
            folders_first: true,
            columns: 1,
            content_rect: Rect::NOTHING,
            item_rects: Vec::new(),
            last_click: None,
            vis_cache: std::cell::RefCell::new((
                VisKey {
                    filter: String::new(),
                    has_search: false,
                    search_done: false,
                    entries: 0,
                    results: 0,
                    hidden: false,
                },
                Vec::new(),
            )),
        };
        pane.history.push(pane.path.clone());
        pane.load();
        pane
    }

    pub fn load(&mut self) {
        self.error = None;
        match fsu::read_dir(&self.path) {
            Ok(mut entries) => {
                fsu::sort_entries(&mut entries, self.sort, self.ascending, self.folders_first);
                self.entries = entries;
                let existing: HashSet<PathBuf> =
                    self.entries.iter().map(|e| e.path.clone()).collect();
                self.selected.retain(|p| existing.contains(p));
                if let Some(cursor) = &self.cursor_path {
                    if !existing.contains(cursor) {
                        self.cursor_path = None;
                    }
                }
                if let Some(anchor) = &self.anchor_path {
                    if !existing.contains(anchor) {
                        self.anchor_path = None;
                    }
                }
            }
            Err(err) => {
                self.entries.clear();
                self.selected.clear();
                self.error = Some(format!(
                    "Could not open “{}”.\n{}",
                    self.path.display(),
                    err
                ));
            }
        }
        self.free = fsu::free_space(&self.path);
        self.dir_mtime = fs::metadata(&self.path).and_then(|m| m.modified()).ok();
        self.last_poll = Instant::now();
    }

    pub fn refresh(&mut self) {
        if self.search.is_none() {
            self.load();
        }
    }

    pub fn navigate(&mut self, path: PathBuf, push: bool) {
        if !fsu::is_trash_path(&path) && !path.is_dir() {
            return;
        }
        if path == self.path && !push {
            self.load();
            return;
        }
        if push {
            self.history.truncate(self.hist_pos + 1);
            if self.history.last() != Some(&path) {
                self.history.push(path.clone());
                self.hist_pos = self.history.len() - 1;
            }
        }
        self.path = path;
        self.selected.clear();
        self.anchor_path = None;
        self.cursor_path = None;
        self.filter.clear();
        self.search = None;
        self.scroll_top = true;
        self.load();
    }

    pub fn go_back(&mut self) {
        if self.hist_pos > 0 {
            self.hist_pos -= 1;
            self.path = self.history[self.hist_pos].clone();
            self.selected.clear();
            self.anchor_path = None;
            self.cursor_path = None;
            self.filter.clear();
            self.search = None;
            self.scroll_top = true;
            self.load();
        }
    }

    pub fn go_forward(&mut self) {
        if self.hist_pos + 1 < self.history.len() {
            self.hist_pos += 1;
            self.path = self.history[self.hist_pos].clone();
            self.selected.clear();
            self.anchor_path = None;
            self.cursor_path = None;
            self.filter.clear();
            self.search = None;
            self.scroll_top = true;
            self.load();
        }
    }

    pub fn go_up(&mut self) {
        if fsu::is_trash_path(&self.path) {
            if let Some(home) = dirs::home_dir() {
                self.navigate(home, true);
            }
            return;
        }
        if let Some(parent) = self.path.parent() {
            if parent != self.path {
                self.navigate(parent.to_path_buf(), true);
            }
        }
    }

    pub fn displayed(&self) -> &[Entry] {
        match &self.search {
            Some(search) => &search.results,
            None => &self.entries,
        }
    }

    pub fn visible_indices(&self, show_hidden: bool) -> Vec<usize> {
        let key = VisKey {
            filter: self.filter.clone(),
            has_search: self.search.is_some(),
            search_done: self.search.as_ref().map(|s| s.done).unwrap_or(false),
            entries: self.entries.len(),
            results: self.search.as_ref().map(|s| s.results.len()).unwrap_or(0),
            hidden: show_hidden,
        };
        {
            let cached = self.vis_cache.borrow();
            if cached.0 == key {
                return cached.1.clone();
            }
        }
        let displayed = self.displayed();
        let visible: Vec<usize> = displayed
            .iter()
            .enumerate()
            .filter(|(_, entry)| show_hidden || !entry.hidden)
            .filter(|(_, entry)| {
                self.search.is_some() || search::quick_filter_matches(&entry.name, &self.filter)
            })
            .map(|(index, _)| index)
            .collect();
        *self.vis_cache.borrow_mut() = (key, visible.clone());
        visible
    }

    pub fn selected_entries(&self) -> Vec<Entry> {
        self.displayed()
            .iter()
            .filter(|entry| self.selected.contains(&entry.path))
            .cloned()
            .collect()
    }

    pub fn selected_paths(&self) -> Vec<PathBuf> {
        self.displayed()
            .iter()
            .filter(|entry| self.selected.contains(&entry.path))
            .map(|entry| entry.path.clone())
            .collect()
    }

    pub fn selected_size(&self) -> u64 {
        self.displayed()
            .iter()
            .filter(|entry| self.selected.contains(&entry.path) && !entry.is_dir)
            .map(|entry| entry.size)
            .sum()
    }

    pub fn select_only(&mut self, path: PathBuf) {
        self.selected.clear();
        self.selected.insert(path.clone());
        self.anchor_path = Some(path.clone());
        self.cursor_path = Some(path);
    }

    pub fn toggle(&mut self, path: PathBuf) {
        if self.selected.contains(&path) {
            self.selected.remove(&path);
        } else {
            self.selected.insert(path.clone());
        }
        self.anchor_path = Some(path.clone());
        self.cursor_path = Some(path);
    }

    pub fn select_range_to(&mut self, path: PathBuf, visible: &[usize]) {
        let displayed = self.displayed();
        let target = visible
            .iter()
            .position(|&index| displayed[index].path == path);
        let anchor = self.anchor_path.as_ref().and_then(|anchor| {
            visible
                .iter()
                .position(|&index| &displayed[index].path == anchor)
        });
        let (Some(target), Some(anchor)) = (target, anchor) else {
            self.select_only(path);
            return;
        };
        let (start, end) = if anchor <= target {
            (anchor, target)
        } else {
            (target, anchor)
        };
        let paths: Vec<PathBuf> = visible[start..=end]
            .iter()
            .map(|index| displayed[*index].path.clone())
            .collect();
        self.selected.clear();
        self.selected.extend(paths);
        self.cursor_path = Some(path);
    }

    pub fn select_all(&mut self, show_hidden: bool) {
        let visible = self.visible_indices(show_hidden);
        let paths: Vec<PathBuf> = {
            let displayed = self.displayed();
            visible
                .iter()
                .map(|index| displayed[*index].path.clone())
                .collect()
        };
        self.selected.clear();
        self.selected.extend(paths);
        self.anchor_path = self.displayed().first().map(|entry| entry.path.clone());
        self.cursor_path = self.anchor_path.clone();
    }

    pub fn invert_selection(&mut self, show_hidden: bool) {
        let visible = self.visible_indices(show_hidden);
        let displayed = self.displayed();
        let visible_set: HashSet<PathBuf> =
            visible.iter().map(|i| displayed[*i].path.clone()).collect();
        for path in visible_set {
            if self.selected.contains(&path) {
                self.selected.remove(&path);
            } else {
                self.selected.insert(path);
            }
        }
    }

    pub fn clear_selection(&mut self) {
        self.selected.clear();
        self.anchor_path = None;
        self.cursor_path = None;
    }

    pub fn start_search(&mut self, query: String, show_hidden: bool) {
        let query = query.trim().to_string();
        if query.is_empty() {
            self.clear_search();
            return;
        }
        self.search = None;
        self.filter = query.clone();
        self.selected.clear();
        self.anchor_path = None;
        self.cursor_path = None;
        self.search = Some(SearchSession {
            handle: search::start(self.path.clone(), query.clone(), show_hidden),
            query,
            results: Vec::new(),
            done: false,
            error: None,
        });
    }

    pub fn clear_search(&mut self) {
        self.search = None;
        self.filter.clear();
        self.selected.clear();
    }

    pub fn poll_search(&mut self) {
        let sort = self.sort;
        let ascending = self.ascending;
        let mut done = false;
        if let Some(session) = &mut self.search {
            loop {
                match session.handle.rx.try_recv() {
                    Ok(SearchMsg::Results(mut batch)) => {
                        if !batch.is_empty() {
                            session.results.append(&mut batch);
                        }
                    }
                    Ok(SearchMsg::Done) => {
                        done = true;
                        break;
                    }
                    Ok(SearchMsg::Error(err)) => {
                        session.error = Some(err);
                        done = true;
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        done = true;
                        break;
                    }
                }
            }
            if done {
                session.done = true;
                if session.error.is_none() {
                    fsu::sort_entries(&mut session.results, sort, ascending, self.folders_first);
                }
            }
        }
    }

    pub fn title(&self) -> String {
        if let Some(search) = &self.search {
            return format!("Search: {}", search.query);
        }
        fsu::path_title(&self.path)
    }

    pub fn is_trash(&self) -> bool {
        fsu::is_trash_path(&self.path)
    }
}

/// A tab: one or two panes plus which one is active.
pub struct Tab {
    pub id: u64,
    pub panes: Vec<Pane>,
    pub active: usize,
}

impl Tab {
    pub fn active_pane(&self) -> &Pane {
        &self.panes[self.active.min(self.panes.len().saturating_sub(1))]
    }

    pub fn title(&self) -> String {
        self.active_pane().title()
    }
}

// ---------------------------------------------------------------------------
// UI state
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Error,
}

/// A transient notification.
pub struct Toast {
    pub text: String,
    pub kind: ToastKind,
    pub created: Instant,
}

/// In-place editing of the location bar.
pub struct PathEdit {
    pub text: String,
    pub focus: bool,
}

#[derive(Clone)]
/// An in-progress internal drag.
pub struct DragState {
    pub paths: Vec<PathBuf>,
    pub pos: Pos2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropKind {
    Pane,
    Folder,
    Sidebar,
    Tab,
    Crumb,
}

#[derive(Clone)]
/// A rectangle that accepts a drop, and where it points.
pub struct DropTarget {
    pub rect: Rect,
    pub path: PathBuf,
    #[allow(dead_code)]
    pub kind: DropKind,
    /// Set when dropping onto a tab: the tab to activate after the drop.
    pub tab: Option<u64>,
}

/// Rubber-band selection rectangle.
pub struct RubberBand {
    pub pane: u64,
    pub start: Pos2,
    pub rect: Rect,
    pub additive: bool,
    pub base: HashSet<PathBuf>,
}

/// Short-lived UI state that is not persisted.
pub struct UiState {
    pub path_edit: Option<PathEdit>,
    pub search_focus: bool,
    pub show_search: bool,
    pub drag: Option<DragState>,
    pub drop_targets: Vec<DropTarget>,
    pub rubber: Option<RubberBand>,
    pub toasts: Vec<Toast>,
    pub show_ops: bool,
    pub external_hover: bool,
    pub clipboard_text: Option<String>,
    pub typeahead: String,
    pub typeahead_at: Instant,
    pub hovered_drop: Option<Rect>,
    /// Hover-to-preview state while dragging.
    pub hover_key: Option<String>,
    pub hover_since: Instant,
    pub hover_fired: bool,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            path_edit: None,
            search_focus: false,
            show_search: false,
            drag: None,
            drop_targets: Vec::new(),
            rubber: None,
            toasts: Vec::new(),
            show_ops: false,
            external_hover: false,
            clipboard_text: None,
            typeahead: String::new(),
            typeahead_at: Instant::now(),
            hovered_drop: None,
            hover_key: None,
            hover_since: Instant::now(),
            hover_fired: false,
        }
    }
}

impl UiState {
    pub fn toast(&mut self, text: impl Into<String>, kind: ToastKind) {
        self.toasts.push(Toast {
            text: text.into(),
            kind,
            created: Instant::now(),
        });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
    }
}

#[derive(Clone)]
/// Internal clipboard for copy/cut/paste.
pub struct Clipboard {
    pub paths: Vec<PathBuf>,
    pub cut: bool,
}

// ---------------------------------------------------------------------------
// Dialogs
// ---------------------------------------------------------------------------

pub struct PropMeta {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub accessed: Option<SystemTime>,
    pub mode: u32,
    pub owner: String,
    pub group: String,
    pub target: Option<PathBuf>,
    pub item_count: Option<usize>,
}

/// State for the Properties dialog.
pub struct PropertiesDialog {
    pub paths: Vec<PathBuf>,
    pub meta: Vec<PropMeta>,
    pub mode: u32,
    pub mode_text: String,
    pub mode_changed: bool,
    pub executable: bool,
    pub dir_size_job: Option<Arc<Mutex<JobShared>>>,
    pub checksum_job: Option<Arc<Mutex<JobShared>>>,
    pub checksum_algo: &'static str,
    pub error: Option<String>,
}

/// State for the batch-rename dialog.
pub struct BatchRenameDialog {
    pub paths: Vec<PathBuf>,
    pub find: String,
    pub replace: String,
    pub prefix: String,
    pub suffix: String,
    pub number: bool,
    pub start: u32,
    pub digits: usize,
    pub include_ext: bool,
    pub error: Option<String>,
}

/// Every modal dialog the app can show.
pub enum Dialog {
    Rename {
        path: PathBuf,
        name: String,
        error: Option<String>,
        focus: bool,
    },
    NewFolder {
        parent: PathBuf,
        name: String,
        error: Option<String>,
        focus: bool,
    },
    NewFile {
        parent: PathBuf,
        name: String,
        error: Option<String>,
        focus: bool,
    },
    Delete {
        paths: Vec<PathBuf>,
        permanent: bool,
    },
    Conflict {
        sources: Vec<PathBuf>,
        dest: PathBuf,
        cut: bool,
        count: usize,
    },
    Properties(PropertiesDialog),
    BatchRename(BatchRenameDialog),
    OpenWith {
        path: PathBuf,
        apps: Vec<DesktopApp>,
        filter: String,
    },
    Compress {
        paths: Vec<PathBuf>,
        dest: PathBuf,
        name: String,
        format: crate::ops::ArchiveFormat,
        error: Option<String>,
    },
    Bookmark {
        path: PathBuf,
        name: String,
        editing: bool,
        focus: bool,
    },
    Settings,
    Shortcuts,
    About,
    Connect {
        protocol: String,
        host: String,
        user: String,
        port: String,
        path: String,
        error: Option<String>,
    },
    EmptyTrash {
        count: usize,
    },
    DeleteTrash {
        items: Vec<TrashItem>,
    },
    Error {
        title: String,
        message: String,
    },
}

impl Dialog {
    pub fn title(&self) -> String {
        match self {
            Self::Rename { .. } => "Rename".to_string(),
            Self::NewFolder { .. } => "New Folder".to_string(),
            Self::NewFile { .. } => "New File".to_string(),
            Self::Delete {
                permanent: true, ..
            } => "Delete Permanently".to_string(),
            Self::Delete { .. } => "Move to Trash".to_string(),
            Self::Conflict { .. } => "File Already Exists".to_string(),
            Self::Properties(_) => "Properties".to_string(),
            Self::BatchRename(_) => "Rename Multiple Files".to_string(),
            Self::OpenWith { .. } => "Open With".to_string(),
            Self::Compress { .. } => "Compress".to_string(),
            Self::Bookmark { editing: true, .. } => "Edit Bookmark".to_string(),
            Self::Bookmark { .. } => "Add Bookmark".to_string(),
            Self::Settings => "Settings".to_string(),
            Self::Shortcuts => "Keyboard Shortcuts".to_string(),
            Self::About => "About Manatee".to_string(),
            Self::Connect { .. } => "Connect to Server".to_string(),
            Self::EmptyTrash { .. } => "Empty Trash".to_string(),
            Self::DeleteTrash { .. } => "Delete Permanently".to_string(),
            Self::Error { title, .. } => title.clone(),
        }
    }
}

// ---------------------------------------------------------------------------
// Actions
// ---------------------------------------------------------------------------

#[allow(dead_code)]
/// A deferred command, queued by the UI and applied later in the frame.
#[allow(dead_code)]
pub enum Action {
    ActivateTab(usize),
    CloseTab(u64),
    CloseOtherTabs(u64),
    NewTab(PathBuf),
    DuplicateTab(u64),
    NewWindow(PathBuf),
    ToggleSplit,
    ToggleSidebar,
    ToggleInfo,
    ToggleHidden,
    SetView(ViewMode),
    SetSort(SortKey),
    ToggleAscending,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    Refresh,
    Navigate {
        pane: u64,
        path: PathBuf,
        push: bool,
    },
    Back(u64),
    Forward(u64),
    Up(u64),
    OpenPath(PathBuf),
    OpenInNewTab(PathBuf),
    OpenWith(PathBuf),
    OpenTerminal(PathBuf),
    NewFolder(PathBuf),
    NewFile(PathBuf),
    Rename(PathBuf),
    BatchRename(Vec<PathBuf>),
    Delete {
        paths: Vec<PathBuf>,
        permanent: bool,
    },
    Copy(Vec<PathBuf>),
    Cut(Vec<PathBuf>),
    Paste,
    CopyText(String),
    SelectAll,
    InvertSelection,
    DeselectAll,
    SelectPath(PathBuf),
    ActivatePane {
        tab: u64,
        pane: u64,
    },
    AddBookmark(PathBuf),
    RemoveBookmark(PathBuf),
    ShowProperties(Vec<PathBuf>),
    EmptyTrash,
    RestoreTrash(Vec<TrashItem>),
    DeleteTrash(Vec<TrashItem>),
    Undo,
    Compress(Vec<PathBuf>),
    Extract(PathBuf),
    ExtractHere(PathBuf),
    ExtractTo(PathBuf),
    PasteInto(PathBuf),
    OpenInNewWindow(PathBuf),
    ForgetRecent(PathBuf),
    ReopenClosedTab,
    ConnectServer,
    Eject(Mount),
    ToggleTheme,
    ShowShortcuts,
    ShowAbout,
    ShowSettings,
    Quit,
    StartSearch {
        pane: u64,
        query: String,
    },
    ClearSearch(u64),
    Toast {
        text: String,
        kind: ToastKind,
    },
    Error {
        title: String,
        message: String,
    },
    FocusSearch,
    ToggleSearch,
    EditPath,
}

// ---------------------------------------------------------------------------
// Application
// ---------------------------------------------------------------------------

/// The whole application: state, panes, jobs and pending actions.
pub struct ManateeApp {
    pub config: Config,
    pub theme: Theme,
    pub icons: IconCache,
    pub tabs: Vec<Tab>,
    pub active_tab: usize,
    pub ui: UiState,
    pub ops: Ops,
    pub pending: Vec<Action>,
    pub mounts: Vec<Mount>,
    pub last_mount_refresh: Instant,
    pub trash_count: usize,
    pub undo: UndoStack,
    pub clipboard: Option<Clipboard>,
    pub next_id: u64,
    pub session_dirty: bool,
    pub config_dirty: bool,
    pub apps_cache: Option<(Instant, Vec<DesktopApp>)>,
    pub last_save: Instant,
    pub last_window_size: [f32; 2],
    pub app_icon: Option<TextureHandle>,
    pub dialog: Option<Dialog>,
    pub initial_select: Option<PathBuf>,
    pub last_title: String,
    /// Paths of recently closed tabs, most recent last (for Ctrl+Shift+T).
    pub closed_tabs: Vec<PathBuf>,
}

#[allow(dead_code)]
impl ManateeApp {
    /// Build the app, loading config, theme, icons and the saved session.
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut config = Config::load();
        // The desktop colour scheme wins; the saved preference is only a
        // fallback. Keep the config in step so the Settings checkbox and the
        // icon theme agree with what is actually drawn.
        let theme = Theme::for_system(config.dark);
        config.dark = theme.dark;
        theme.apply(&cc.egui_ctx);
        let icons = IconCache::new(&cc.egui_ctx, theme.dark);

        let args: Vec<PathBuf> = std::env::args_os()
            .skip(1)
            .map(PathBuf::from)
            .filter(|p| !p.to_string_lossy().starts_with('-'))
            .collect();
        let mut initial_select = None;
        let initial_dir = if let Some(arg) = args.first() {
            if arg.is_dir() || fsu::is_trash_path(arg) {
                Some(arg.clone())
            } else if arg.is_file() {
                initial_select = Some(arg.clone());
                arg.parent().map(|p| p.to_path_buf())
            } else {
                None
            }
        } else {
            None
        };

        let mut tabs = Vec::new();
        let mut next_id = 1u64;
        let paths: Vec<PathBuf> = if let Some(dir) = initial_dir {
            vec![dir]
        } else if config.restore_session {
            config
                .last_tabs
                .iter()
                .filter(|p| p.is_dir() || fsu::is_trash_path(p))
                .cloned()
                .collect()
        } else {
            Vec::new()
        };
        let paths = if paths.is_empty() {
            vec![dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"))]
        } else {
            paths
        };

        for path in paths {
            let pane = Pane::new(
                next_id,
                path,
                config.view,
                config.sort,
                config.ascending,
                config.icon_size,
            );
            next_id += 1;
            tabs.push(Tab {
                id: next_id,
                panes: vec![pane],
                active: 0,
            });
            next_id += 1;
        }

        if config.split && !tabs.is_empty() {
            let second = config
                .last_split_path
                .clone()
                .filter(|p| p.is_dir() || fsu::is_trash_path(p))
                .unwrap_or_else(|| tabs[0].panes[0].path.clone());
            let pane = Pane::new(
                next_id,
                second,
                config.view,
                config.sort,
                config.ascending,
                config.icon_size,
            );
            next_id += 1;
            tabs[0].panes.push(pane);
        }

        let mut app = Self {
            config,
            theme,
            icons,
            tabs,
            active_tab: 0,
            ui: UiState::default(),
            ops: Ops::default(),
            pending: Vec::new(),
            mounts: mounts::list(),
            last_mount_refresh: Instant::now(),
            trash_count: trash::count(),
            undo: UndoStack::default(),
            clipboard: None,
            next_id,
            session_dirty: false,
            config_dirty: false,
            apps_cache: None,
            last_save: Instant::now(),
            last_window_size: [1180.0, 760.0],
            app_icon: load_app_icon(&cc.egui_ctx),
            dialog: None,
            initial_select,
            last_title: String::new(),
            closed_tabs: Vec::new(),
        };

        if let Some(select) = app.initial_select.clone() {
            if let Some(pane) = app.active_pane_mut() {
                if pane.entries.iter().any(|e| e.path == select) {
                    pane.select_only(select.clone());
                    pane.scroll_to = Some(select);
                }
            }
            app.initial_select = None;
        }

        if let Ok(kind) = std::env::var("MANATEE_DEBUG_DIALOG") {
            app.open_debug_dialog(&kind);
        }

        app
    }

    pub fn active_tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active_tab)
    }

    pub fn active_pane(&self) -> Option<&Pane> {
        self.active_tab().map(|tab| tab.active_pane())
    }

    pub fn active_pane_mut(&mut self) -> Option<&mut Pane> {
        let tab = self.tabs.get_mut(self.active_tab)?;
        let index = tab.active.min(tab.panes.len().saturating_sub(1));
        tab.panes.get_mut(index)
    }

    pub fn pane_by_id(&self, id: u64) -> Option<&Pane> {
        self.tabs
            .iter()
            .flat_map(|tab| tab.panes.iter())
            .find(|pane| pane.id == id)
    }

    pub fn pane_by_id_mut(&mut self, id: u64) -> Option<&mut Pane> {
        self.tabs
            .iter_mut()
            .flat_map(|tab| tab.panes.iter_mut())
            .find(|pane| pane.id == id)
    }

    pub fn active_dir(&self) -> Option<PathBuf> {
        self.active_pane().map(|pane| pane.path.clone())
    }

    fn sync_icon_size(&mut self) {
        let size = self.config.icon_size;
        for tab in &mut self.tabs {
            for pane in &mut tab.panes {
                pane.icon_size = size;
            }
        }
    }

    fn push(&mut self, action: Action) {
        self.pending.push(action);
    }

    // -- update loop --------------------------------------------------------

    /// One frame: render chrome, apply queued actions, render dialogs/overlays.
    pub fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.begin_frame(ctx);
        self.handle_shortcuts(ctx);

        self.render_tab_bar(ctx);
        self.apply_actions(ctx);
        self.render_toolbar(ctx);
        self.render_search_row(ctx);
        self.render_status(ctx);
        self.render_sidebar(ctx);
        self.render_info(ctx);
        self.render_central(ctx);
        self.apply_actions(ctx);
        self.render_dialogs(ctx);
        self.render_overlays(ctx);
        // Settings can change the colour preference; keep the rendered theme
        // and the icon theme in step with it.
        if self.config.dark != self.theme.dark {
            self.theme = Theme::new(self.config.dark);
            self.theme.apply(ctx);
            self.icons.set_theme(self.config.dark);
        }
        self.end_frame(ctx);
    }

    /// Per-frame setup: clear transient state, poll jobs/searches, sync panes.
    fn begin_frame(&mut self, ctx: &Context) {
        self.ui.drop_targets.clear();
        self.ui.hovered_drop = None;
        self.icons.thumbs.poll(ctx);

        // Keep the "folders first" preference in sync with every pane.
        let folders_first = self.config.folders_first;
        for tab in &mut self.tabs {
            for pane in &mut tab.panes {
                if pane.folders_first != folders_first {
                    pane.folders_first = folders_first;
                    pane.load();
                }
            }
        }

        for event in ctx.input(|i| i.raw.events.clone()) {
            if let Event::Paste(text) = event {
                self.ui.clipboard_text = Some(text);
            }
        }

        for tab in &mut self.tabs {
            for pane in &mut tab.panes {
                pane.poll_search();
            }
        }

        let finished = self.ops.poll();
        if !finished.is_empty() {
            let mut fs_changed = false;
            for job in finished {
                if job.mutates {
                    fs_changed = true;
                }
                if let Some(undo) = job.undo {
                    self.undo.push(undo);
                }
                if let Some(error) = job.error {
                    if error.len() > 100 || error.contains('\n') {
                        self.dialog = Some(Dialog::Error {
                            title: format!("{} failed", job.title),
                            message: error,
                        });
                    } else {
                        self.ui.toast(error, ToastKind::Error);
                    }
                } else if job.was_cancelled {
                    self.ui
                        .toast(format!("{} cancelled", job.title), ToastKind::Info);
                } else if let Some(text) = job.result_text {
                    if matches!(
                        job.title.as_str(),
                        "Connecting" | "Compressing" | "Extracting"
                    ) {
                        self.ui.toast(text, ToastKind::Success);
                    }
                } else {
                    self.ui
                        .toast(format!("{} complete", job.title), ToastKind::Success);
                }
                if !job.result_paths.is_empty() {
                    if let Some(pane) = self.active_pane_mut() {
                        if let Some(path) = job.result_paths.first() {
                            if path.parent() == Some(pane.path.as_path()) {
                                pane.select_only(path.clone());
                                pane.scroll_to = Some(path.clone());
                            }
                        }
                    }
                }
            }
            if fs_changed {
                self.refresh_all_panes();
                self.icons.thumbs.clear();
            }
            self.trash_count = trash::count();
            self.session_dirty = true;
        }

        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|file| file.path.clone())
                .collect()
        });
        if !dropped.is_empty() {
            if let Some(pane) = self.active_pane() {
                let dest = pane.path.clone();
                if !pane.is_trash() {
                    let conflicts = fsu::conflicts(&dropped, &dest);
                    if conflicts.is_empty() {
                        self.ops
                            .copy(dropped, dest, false, ConflictPolicy::KeepBoth);
                        self.ui.toast("Copying dropped files…", ToastKind::Info);
                    } else {
                        self.dialog = Some(Dialog::Conflict {
                            count: conflicts.len(),
                            sources: dropped,
                            dest,
                            cut: false,
                        });
                    }
                }
            }
        }
        self.ui.external_hover = ctx.input(|i| !i.raw.hovered_files.is_empty());

        if self.last_mount_refresh.elapsed() > Duration::from_secs(8) {
            self.mounts = mounts::list();
            self.last_mount_refresh = Instant::now();
        }
        if self.trash_count > 0 && self.last_mount_refresh.elapsed() > Duration::from_secs(3) {
            self.trash_count = trash::count();
        }

        // Keep views in sync with changes made outside the app.
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            for pane in &mut tab.panes {
                if pane.last_poll.elapsed() > Duration::from_millis(900) {
                    pane.last_poll = Instant::now();
                    if pane.search.is_none() {
                        let mtime = fs::metadata(&pane.path).and_then(|m| m.modified()).ok();
                        if mtime != pane.dir_mtime {
                            pane.load();
                        }
                    }
                }
            }
        }

        if self.dialog.is_none() {
            // Nothing to do here, but keeping this branch documents that dialogs
            // suppress background shortcuts.
        }
        ctx.request_repaint_after(Duration::from_millis(400));
    }

    /// Per-frame teardown: persist config/session and request repaints.
    fn end_frame(&mut self, ctx: &Context) {
        if let Some(pane) = self.active_pane() {
            let view = pane.view;
            let sort = pane.sort;
            let ascending = pane.ascending;
            self.config.view = view;
            self.config.sort = sort;
            self.config.ascending = ascending;
        }
        self.last_window_size = ctx.screen_rect().size().into();
        self.config.window = self.last_window_size;

        let title = self
            .active_pane()
            .map(|pane| {
                let name = pane.title();
                if name == "Manatee" || name.is_empty() {
                    "Manatee File Manager".to_string()
                } else {
                    format!("{name} — Manatee File Manager")
                }
            })
            .unwrap_or_else(|| "Manatee File Manager".to_string());
        if title != self.last_title {
            self.last_title = title.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
        }

        if (self.config_dirty || self.session_dirty)
            && self.last_save.elapsed() > Duration::from_millis(900)
        {
            self.save_state();
        }

        if !self.ops.jobs.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
        if self
            .tabs
            .iter()
            .flat_map(|tab| tab.panes.iter())
            .any(|pane| pane.search.as_ref().map(|s| !s.done).unwrap_or(false))
        {
            ctx.request_repaint_after(Duration::from_millis(150));
        }
    }

    /// Persist session tabs and config to disk.
    pub fn save_state(&mut self) {
        self.session_dirty = false;
        self.config_dirty = false;
        self.last_save = Instant::now();
        self.config.last_tabs = self
            .tabs
            .iter()
            .map(|tab| tab.active_pane().path.clone())
            .collect();
        if self.config.last_tabs.is_empty() {
            self.config
                .last_tabs
                .push(dirs::home_dir().unwrap_or_else(|| PathBuf::from("/")));
        }
        self.config.split = self.tabs.iter().any(|tab| tab.panes.len() > 1);
        self.config.last_split_path = self
            .tabs
            .first()
            .and_then(|tab| tab.panes.get(1))
            .map(|pane| pane.path.clone())
            .filter(|path| !fsu::is_trash_path(path));
        self.config.save();
    }

    fn refresh_all_panes(&mut self) {
        for tab in &mut self.tabs {
            for pane in &mut tab.panes {
                pane.refresh();
            }
        }
    }

    fn toast(&mut self, text: impl Into<String>, kind: ToastKind) {
        self.ui.toast(text, kind);
    }

    // -- keyboard -----------------------------------------------------------

    /// Translate keyboard events into [`Action`]s.
    fn handle_shortcuts(&mut self, ctx: &Context) {
        if self.dialog.is_some() {
            return;
        }
        if self.ui.path_edit.is_some() {
            return;
        }
        if self.ui.show_search && ctx.memory(|m| m.focused().is_some()) {
            return;
        }
        if self.ui.drag.is_some() {
            return;
        }

        let (mods, keys) = ctx.input(|i| {
            let mut pressed = Vec::new();
            for key in [
                Key::A,
                Key::C,
                Key::X,
                Key::V,
                Key::Z,
                Key::T,
                Key::W,
                Key::Y,
                Key::N,
                Key::F,
                Key::L,
                Key::H,
                Key::R,
                Key::F1,
                Key::F2,
                Key::F3,
                Key::F4,
                Key::F5,
                Key::F9,
                Key::F10,
                Key::F11,
                Key::Delete,
                Key::Backspace,
                Key::Enter,
                Key::Escape,
                Key::ArrowLeft,
                Key::ArrowRight,
                Key::ArrowUp,
                Key::ArrowDown,
                Key::Home,
                Key::End,
                Key::PageUp,
                Key::PageDown,
                Key::Space,
                Key::Plus,
                Key::Minus,
                Key::Equals,
                Key::Num0,
                Key::Num1,
                Key::Num2,
                Key::Q,
                Key::Comma,
                Key::Tab,
            ] {
                if i.key_pressed(key) {
                    pressed.push(key);
                }
            }
            (i.modifiers, pressed)
        });

        let ctrl = mods.ctrl || mods.command;
        let shift = mods.shift;
        let alt = mods.alt;

        if ctrl && keys.contains(&Key::Tab) {
            let count = self.tabs.len();
            if count > 1 {
                self.active_tab = if shift {
                    (self.active_tab + count - 1) % count
                } else {
                    (self.active_tab + 1) % count
                };
                self.session_dirty = true;
            }
            return;
        }
        if ctrl && keys.contains(&Key::L) {
            self.push(Action::EditPath);
            return;
        }
        if ctrl && keys.contains(&Key::F) {
            self.push(Action::FocusSearch);
            return;
        }
        if ctrl && keys.contains(&Key::T) {
            if let Some(pane) = self.active_pane() {
                self.push(Action::NewTab(pane.path.clone()));
            }
            return;
        }
        if ctrl && keys.contains(&Key::W) {
            if let Some(tab) = self.active_tab() {
                self.push(Action::CloseTab(tab.id));
            }
            return;
        }
        if ctrl && keys.contains(&Key::Y) {
            self.push(Action::ReopenClosedTab);
            return;
        }
        if ctrl && keys.contains(&Key::N) && shift {
            if let Some(pane) = self.active_pane() {
                self.push(Action::NewFolder(pane.path.clone()));
            }
            return;
        }
        if ctrl && keys.contains(&Key::N) {
            if let Some(pane) = self.active_pane() {
                self.push(Action::NewWindow(pane.path.clone()));
            }
            return;
        }
        if ctrl && keys.contains(&Key::A) {
            self.push(Action::SelectAll);
            return;
        }
        if ctrl && keys.contains(&Key::C) {
            if let Some(pane) = self.active_pane() {
                let paths = pane.selected_paths();
                if !paths.is_empty() {
                    self.push(Action::Copy(paths));
                }
            }
            return;
        }
        if ctrl && keys.contains(&Key::X) {
            if let Some(pane) = self.active_pane() {
                let paths = pane.selected_paths();
                if !paths.is_empty() {
                    self.push(Action::Cut(paths));
                }
            }
            return;
        }
        if ctrl && keys.contains(&Key::V) {
            self.push(Action::Paste);
            return;
        }
        if ctrl && keys.contains(&Key::Z) {
            self.push(Action::Undo);
            return;
        }
        if ctrl && keys.contains(&Key::H) {
            self.push(Action::ToggleHidden);
            return;
        }
        if ctrl && keys.contains(&Key::R) {
            self.push(Action::Refresh);
            return;
        }
        if ctrl && (keys.contains(&Key::Plus) || keys.contains(&Key::Equals)) {
            self.push(Action::ZoomIn);
            return;
        }
        if ctrl && keys.contains(&Key::Minus) {
            self.push(Action::ZoomOut);
            return;
        }
        if ctrl && keys.contains(&Key::Num0) {
            self.push(Action::ZoomReset);
            return;
        }
        if ctrl && keys.contains(&Key::Num1) {
            if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                if !tab.panes.is_empty() {
                    tab.active = 0;
                }
            }
            return;
        }
        if ctrl && keys.contains(&Key::Num2) {
            if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                if tab.panes.len() > 1 {
                    tab.active = 1;
                }
            }
            return;
        }
        if ctrl && keys.contains(&Key::Comma) {
            self.push(Action::ShowSettings);
            return;
        }
        if ctrl && keys.contains(&Key::Q) {
            self.push(Action::Quit);
            return;
        }

        if alt && keys.contains(&Key::ArrowLeft) {
            if let Some(pane) = self.active_pane() {
                self.push(Action::Back(pane.id));
            }
            return;
        }
        if alt && keys.contains(&Key::ArrowRight) {
            if let Some(pane) = self.active_pane() {
                self.push(Action::Forward(pane.id));
            }
            return;
        }
        if alt && keys.contains(&Key::ArrowUp) {
            if let Some(pane) = self.active_pane() {
                self.push(Action::Up(pane.id));
            }
            return;
        }

        if keys.contains(&Key::F1) {
            self.push(Action::ShowShortcuts);
            return;
        }
        if keys.contains(&Key::F2) {
            if let Some(pane) = self.active_pane() {
                if let Some(entry) = pane.selected_entries().into_iter().next() {
                    if pane.selected.len() == 1 {
                        self.push(Action::Rename(entry.path));
                    }
                }
            }
            return;
        }
        if keys.contains(&Key::F3) {
            self.push(Action::ToggleSplit);
            return;
        }
        if keys.contains(&Key::F4) {
            if let Some(pane) = self.active_pane() {
                self.push(Action::OpenTerminal(pane.path.clone()));
            }
            return;
        }
        if keys.contains(&Key::F5) {
            self.push(Action::Refresh);
            return;
        }
        if keys.contains(&Key::F9) {
            self.push(Action::ToggleSidebar);
            return;
        }
        if keys.contains(&Key::F10) {
            if let Some(pane) = self.active_pane() {
                self.push(Action::NewFolder(pane.path.clone()));
            }
            return;
        }
        if keys.contains(&Key::F11) {
            self.push(Action::ToggleInfo);
            return;
        }
        if keys.contains(&Key::Delete) {
            if let Some(pane) = self.active_pane() {
                if pane.is_trash() {
                    let items: Vec<crate::trash::TrashItem> = pane
                        .selected_entries()
                        .iter()
                        .filter_map(|entry| {
                            entry.trash.as_ref().map(|meta| crate::trash::TrashItem {
                                stored: meta.stored.clone(),
                                original: meta.original.clone(),
                                deleted: meta.deleted,
                                info: meta.info.clone(),
                            })
                        })
                        .collect();
                    if !items.is_empty() {
                        self.push(Action::DeleteTrash(items));
                    }
                } else {
                    let paths = pane.selected_paths();
                    if !paths.is_empty() {
                        self.push(Action::Delete {
                            paths,
                            permanent: shift,
                        });
                    }
                }
            }
            return;
        }
        if keys.contains(&Key::Backspace) && !ctrl {
            if let Some(pane) = self.active_pane() {
                self.push(Action::Up(pane.id));
            }
            return;
        }
        if keys.contains(&Key::Escape) {
            if let Some(pane) = self.active_pane() {
                if pane.search.is_some() || !pane.filter.is_empty() {
                    self.push(Action::ClearSearch(pane.id));
                } else {
                    self.push(Action::DeselectAll);
                }
            }
            return;
        }
        if keys.contains(&Key::Enter) {
            self.open_cursor();
            return;
        }
        if keys.contains(&Key::Space) {
            self.toggle_cursor_selection();
            return;
        }
        if keys.contains(&Key::Home) || keys.contains(&Key::End) {
            self.move_cursor(keys.contains(&Key::Home), shift);
            return;
        }
        if keys.contains(&Key::ArrowUp)
            || keys.contains(&Key::ArrowDown)
            || keys.contains(&Key::ArrowLeft)
            || keys.contains(&Key::ArrowRight)
            || keys.contains(&Key::PageUp)
            || keys.contains(&Key::PageDown)
        {
            self.move_cursor_key(keys, shift);
            return;
        }

        // Type-ahead selection.
        if !ctrl && !alt {
            let typed: String = ctx.input(|i| {
                i.events
                    .iter()
                    .filter_map(|event| match event {
                        Event::Text(text) => Some(text.as_str()),
                        _ => None,
                    })
                    .collect()
            });
            if !typed.is_empty() && !typed.chars().all(|c| c.is_control()) {
                self.typeahead(&typed);
            }
        }
    }

    fn open_cursor(&mut self) {
        let Some(pane) = self.active_pane() else {
            return;
        };
        let Some(cursor) = pane.cursor_path.clone() else {
            return;
        };
        let Some(entry) = pane.displayed().iter().find(|e| e.path == cursor) else {
            return;
        };
        if entry.is_dir {
            self.push(Action::Navigate {
                pane: pane.id,
                path: entry.path.clone(),
                push: true,
            });
        } else {
            self.push(Action::OpenPath(entry.path.clone()));
        }
    }

    fn toggle_cursor_selection(&mut self) {
        let Some(pane) = self.active_pane_mut() else {
            return;
        };
        let Some(cursor) = pane.cursor_path.clone() else {
            return;
        };
        pane.toggle(cursor);
    }

    /// Arrow/Home/End/Page navigation of the cursor and selection.
    fn move_cursor_key(&mut self, keys: Vec<Key>, shift: bool) {
        let Some(pane) = self.active_pane() else {
            return;
        };
        let visible = pane.visible_indices(self.config.show_hidden);
        if visible.is_empty() {
            return;
        }
        let displayed = pane.displayed();
        let current = pane
            .cursor_path
            .as_ref()
            .and_then(|path| {
                visible
                    .iter()
                    .position(|&index| &displayed[index].path == path)
            })
            .unwrap_or(0);
        let columns = if pane.view == ViewMode::Icons {
            pane.columns.max(1) as isize
        } else {
            1
        };
        let mut delta: isize = 0;
        if keys.contains(&Key::ArrowUp) {
            delta = -columns;
        } else if keys.contains(&Key::ArrowDown) {
            delta = columns;
        } else if keys.contains(&Key::ArrowLeft) {
            delta = -1;
        } else if keys.contains(&Key::ArrowRight) {
            delta = 1;
        } else if keys.contains(&Key::PageUp) {
            delta = -(columns * 8);
        } else if keys.contains(&Key::PageDown) {
            delta = columns * 8;
        }
        let next = (current as isize + delta).clamp(0, visible.len() as isize - 1) as usize;
        let path = displayed[visible[next]].path.clone();
        let Some(pane) = self.active_pane_mut() else {
            return;
        };
        if shift {
            if pane.anchor_path.is_none() {
                pane.anchor_path = pane.cursor_path.clone();
            }
            pane.select_range_to(path.clone(), &visible);
        } else {
            pane.select_only(path.clone());
        }
        pane.cursor_path = Some(path.clone());
        pane.scroll_to = Some(path);
    }

    fn move_cursor(&mut self, home: bool, shift: bool) {
        let Some(pane) = self.active_pane() else {
            return;
        };
        let visible = pane.visible_indices(self.config.show_hidden);
        if visible.is_empty() {
            return;
        }
        let displayed = pane.displayed();
        let index = if home { 0 } else { visible.len() - 1 };
        let path = displayed[visible[index]].path.clone();
        let Some(pane) = self.active_pane_mut() else {
            return;
        };
        if shift {
            if pane.anchor_path.is_none() {
                pane.anchor_path = pane.cursor_path.clone();
            }
            pane.select_range_to(path.clone(), &visible);
        } else {
            pane.select_only(path.clone());
        }
        pane.cursor_path = Some(path.clone());
        pane.scroll_to = Some(path);
    }

    fn typeahead(&mut self, typed: &str) {
        if self.ui.typeahead_at.elapsed() > Duration::from_millis(900) {
            self.ui.typeahead.clear();
        }
        self.ui.typeahead_at = Instant::now();
        self.ui.typeahead.push_str(&typed.to_lowercase());
        let needle = self.ui.typeahead.clone();
        let Some(pane) = self.active_pane() else {
            return;
        };
        let visible = pane.visible_indices(self.config.show_hidden);
        let displayed = pane.displayed();
        if let Some(index) = visible
            .iter()
            .find(|&&index| displayed[index].name.to_lowercase().starts_with(&needle))
        {
            let path = displayed[*index].path.clone();
            let Some(pane) = self.active_pane_mut() else {
                return;
            };
            pane.select_only(path.clone());
            pane.scroll_to = Some(path);
        }
    }

    // -- actions ------------------------------------------------------------

    /// Drain the pending action queue, mutating state accordingly.
    ///
    /// This is a large `match` over every [`Action`]. It runs twice per frame
    /// (before and after the central view) so actions queued by rendering are
    /// handled promptly.
    pub fn apply_actions(&mut self, ctx: &Context) {
        for _ in 0..8 {
            if self.pending.is_empty() {
                break;
            }
            let actions = std::mem::take(&mut self.pending);
            for action in actions {
                self.apply_action(action, ctx);
            }
        }
    }

    fn apply_action(&mut self, action: Action, ctx: &Context) {
        match action {
            Action::ActivateTab(index) => {
                if index < self.tabs.len() {
                    self.active_tab = index;
                }
            }
            Action::CloseTab(id) => {
                if let Some(index) = self.tabs.iter().position(|tab| tab.id == id) {
                    if let Some(tab) = self.tabs.get(index) {
                        if let Some(pane) = tab.panes.first() {
                            if !fsu::is_trash_path(&pane.path) {
                                self.closed_tabs.push(pane.path.clone());
                                if self.closed_tabs.len() > 20 {
                                    self.closed_tabs.remove(0);
                                }
                            }
                        }
                    }
                    if self.tabs.len() == 1 {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    } else {
                        self.tabs.remove(index);
                        if self.active_tab >= self.tabs.len() {
                            self.active_tab = self.tabs.len() - 1;
                        }
                    }
                    self.session_dirty = true;
                }
            }
            Action::ReopenClosedTab => {
                if let Some(path) = self.closed_tabs.pop() {
                    if path.is_dir() {
                        self.push(Action::NewTab(path));
                        self.ui.toast("Reopened tab", ToastKind::Info);
                    }
                } else {
                    self.ui.toast("No recently closed tab", ToastKind::Info);
                }
            }
            Action::CloseOtherTabs(id) => {
                self.tabs.retain(|tab| tab.id == id);
                self.active_tab = 0;
                self.session_dirty = true;
            }
            Action::NewTab(path) => {
                let pane_path = path.clone();
                let pane = Pane::new(
                    self.next_id,
                    path,
                    self.config.view,
                    self.config.sort,
                    self.config.ascending,
                    self.config.icon_size,
                );
                self.next_id += 1;
                let tab_id = self.next_id;
                self.next_id += 1;
                self.tabs.push(Tab {
                    id: tab_id,
                    panes: vec![pane],
                    active: 0,
                });
                self.active_tab = self.tabs.len() - 1;
                if let Some(select) = self.initial_select.clone() {
                    if select.parent() == Some(pane_path.as_path()) {
                        if let Some(tab) = self.tabs.last_mut() {
                            if let Some(pane) = tab.panes.first_mut() {
                                pane.select_only(select.clone());
                                pane.scroll_to = Some(select.clone());
                            }
                        }
                        self.initial_select = None;
                    }
                }
                self.session_dirty = true;
            }
            Action::DuplicateTab(id) => {
                if let Some(tab) = self.tabs.iter().find(|tab| tab.id == id) {
                    let paths: Vec<PathBuf> = tab.panes.iter().map(|p| p.path.clone()).collect();
                    let active = tab.active;
                    let mut panes = Vec::new();
                    for path in paths {
                        panes.push(Pane::new(
                            self.next_id,
                            path,
                            self.config.view,
                            self.config.sort,
                            self.config.ascending,
                            self.config.icon_size,
                        ));
                        self.next_id += 1;
                    }
                    let tab_id = self.next_id;
                    self.next_id += 1;
                    self.tabs.push(Tab {
                        id: tab_id,
                        panes,
                        active,
                    });
                    self.active_tab = self.tabs.len() - 1;
                    self.session_dirty = true;
                }
            }
            Action::NewWindow(path) => {
                if let Ok(exe) = std::env::current_exe() {
                    let _ = std::process::Command::new(exe).arg(path).spawn();
                }
            }
            Action::ToggleSplit => {
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    if tab.panes.len() > 1 {
                        tab.panes.truncate(1);
                        tab.active = 0;
                    } else {
                        let path = tab.panes[0].path.clone();
                        let pane = Pane::new(
                            self.next_id,
                            path,
                            self.config.view,
                            self.config.sort,
                            self.config.ascending,
                            self.config.icon_size,
                        );
                        self.next_id += 1;
                        tab.panes.push(pane);
                    }
                }
                self.session_dirty = true;
            }
            Action::ToggleSidebar => {
                self.config.show_sidebar = !self.config.show_sidebar;
                self.config_dirty = true;
            }
            Action::ToggleInfo => {
                self.config.show_info = !self.config.show_info;
                self.config_dirty = true;
            }
            Action::ToggleHidden => {
                self.config.show_hidden = !self.config.show_hidden;
                self.config_dirty = true;
            }
            Action::SetView(view) => {
                if let Some(pane) = self.active_pane_mut() {
                    pane.view = view;
                }
                self.config.view = view;
                self.config_dirty = true;
            }
            Action::SetSort(key) => {
                if let Some(pane) = self.active_pane_mut() {
                    if pane.sort == key {
                        pane.ascending = !pane.ascending;
                    } else {
                        pane.sort = key;
                        pane.ascending = true;
                    }
                    let sort = pane.sort;
                    let ascending = pane.ascending;
                    let folders_first = pane.folders_first;
                    fsu::sort_entries(&mut pane.entries, sort, ascending, folders_first);
                    if let Some(search) = &mut pane.search {
                        fsu::sort_entries(&mut search.results, sort, ascending, folders_first);
                    }
                    self.config.sort = sort;
                    self.config.ascending = ascending;
                }
                self.config_dirty = true;
            }
            Action::ToggleAscending => {
                if let Some(pane) = self.active_pane_mut() {
                    pane.ascending = !pane.ascending;
                    let sort = pane.sort;
                    let ascending = pane.ascending;
                    let folders_first = pane.folders_first;
                    fsu::sort_entries(&mut pane.entries, sort, ascending, folders_first);
                    if let Some(search) = &mut pane.search {
                        fsu::sort_entries(&mut search.results, sort, ascending, folders_first);
                    }
                    self.config.ascending = ascending;
                }
                self.config_dirty = true;
            }
            Action::ZoomIn => {
                self.config.icon_size = (self.config.icon_size + 8.0).min(128.0);
                self.sync_icon_size();
                self.config_dirty = true;
            }
            Action::ZoomOut => {
                self.config.icon_size = (self.config.icon_size - 8.0).max(24.0);
                self.sync_icon_size();
                self.config_dirty = true;
            }
            Action::ZoomReset => {
                self.config.icon_size = 48.0;
                self.sync_icon_size();
                self.config_dirty = true;
            }
            Action::Refresh => {
                self.refresh_all_panes();
                self.trash_count = trash::count();
                self.mounts = mounts::list();
            }
            Action::Navigate { pane, path, push } => {
                let navigated = if let Some(pane) = self.pane_by_id_mut(pane) {
                    pane.navigate(path.clone(), push);
                    true
                } else {
                    false
                };
                if navigated {
                    self.config.touch_recent(&path);
                    self.config_dirty = true;
                }
                self.session_dirty = true;
            }
            Action::Back(id) => {
                if let Some(pane) = self.pane_by_id_mut(id) {
                    pane.go_back();
                }
                self.session_dirty = true;
            }
            Action::Forward(id) => {
                if let Some(pane) = self.pane_by_id_mut(id) {
                    pane.go_forward();
                }
                self.session_dirty = true;
            }
            Action::Up(id) => {
                if let Some(pane) = self.pane_by_id_mut(id) {
                    pane.go_up();
                }
                self.session_dirty = true;
            }
            Action::OpenPath(path) => {
                if path.is_dir() || fsu::is_trash_path(&path) {
                    if let Some(pane) = self.active_pane_mut() {
                        pane.navigate(path.clone(), true);
                        self.config.touch_recent(&path);
                        self.config_dirty = true;
                        self.session_dirty = true;
                    }
                } else {
                    if let Err(err) = desktop::open_default(&path) {
                        self.ui.toast(
                            format!("Could not open {}: {err}", path.display()),
                            ToastKind::Error,
                        );
                    }
                }
            }
            Action::OpenInNewTab(path) => {
                if path.is_dir() {
                    self.push(Action::NewTab(path));
                } else {
                    let parent = path.parent().map(|p| p.to_path_buf());
                    if let Some(parent) = parent {
                        self.push(Action::NewTab(parent));
                    }
                    self.initial_select = Some(path);
                }
            }
            Action::OpenWith(path) => {
                let apps = self.apps_for(&path);
                self.dialog = Some(Dialog::OpenWith {
                    path,
                    apps,
                    filter: String::new(),
                });
            }
            Action::OpenTerminal(path) => {
                if let Err(err) = desktop::open_terminal(&path, &self.config.terminal) {
                    self.ui
                        .toast(format!("Could not open terminal: {err}"), ToastKind::Error);
                }
            }
            Action::NewFolder(parent) => {
                self.dialog = Some(Dialog::NewFolder {
                    parent,
                    name: "New Folder".to_string(),
                    error: None,
                    focus: true,
                });
            }
            Action::NewFile(parent) => {
                self.dialog = Some(Dialog::NewFile {
                    parent,
                    name: "New File".to_string(),
                    error: None,
                    focus: true,
                });
            }
            Action::Rename(path) => {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                self.dialog = Some(Dialog::Rename {
                    path,
                    name,
                    error: None,
                    focus: true,
                });
            }
            Action::BatchRename(paths) => {
                self.dialog = Some(Dialog::BatchRename(BatchRenameDialog {
                    paths,
                    find: String::new(),
                    replace: String::new(),
                    prefix: String::new(),
                    suffix: String::new(),
                    number: false,
                    start: 1,
                    digits: 2,
                    include_ext: false,
                    error: None,
                }));
            }
            Action::Delete { paths, permanent } => {
                if self.config.confirm_delete || permanent {
                    self.dialog = Some(Dialog::Delete { paths, permanent });
                } else {
                    self.ops.trash(paths);
                }
            }
            Action::Copy(paths) => {
                let text = paths
                    .iter()
                    .map(|p| p.to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("\n");
                ctx.copy_text(text);
                self.ui.clipboard_text = Some(
                    paths
                        .iter()
                        .map(|p| p.to_string_lossy().into_owned())
                        .collect::<Vec<_>>()
                        .join("\n"),
                );
                self.clipboard = Some(Clipboard { paths, cut: false });
                self.ui.toast("Copied to clipboard", ToastKind::Info);
            }
            Action::Cut(paths) => {
                let text = paths
                    .iter()
                    .map(|p| p.to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("\n");
                ctx.copy_text(text.clone());
                self.ui.clipboard_text = Some(text);
                self.clipboard = Some(Clipboard { paths, cut: true });
                self.ui.toast("Cut to clipboard", ToastKind::Info);
            }
            Action::Paste => {
                let Some(dest) = self.active_dir() else {
                    return;
                };
                if fsu::is_trash_path(&dest) {
                    self.ui.toast("Cannot paste into Trash", ToastKind::Error);
                    return;
                }
                let (mut sources, cut) = if let Some(clipboard) = &self.clipboard {
                    (clipboard.paths.clone(), clipboard.cut)
                } else if let Some(text) = &self.ui.clipboard_text {
                    let paths: Vec<PathBuf> = text
                        .lines()
                        .map(|line| PathBuf::from(line.trim()))
                        .filter(|path| path.exists())
                        .collect();
                    (paths, false)
                } else {
                    (Vec::new(), false)
                };
                sources.retain(|path| path.exists());
                if sources.is_empty() {
                    self.ui.toast("Nothing to paste", ToastKind::Info);
                    return;
                }
                sources.retain(|source| source.parent() != Some(dest.as_path()) || !cut);
                let before = sources.len();
                sources.retain(|source| !dest.starts_with(source));
                if sources.len() != before {
                    self.ui
                        .toast("Cannot paste a folder into itself", ToastKind::Error);
                }
                if sources.is_empty() {
                    return;
                }
                let conflicts = fsu::conflicts(&sources, &dest);
                if !conflicts.is_empty() {
                    self.dialog = Some(Dialog::Conflict {
                        count: conflicts.len(),
                        sources,
                        dest,
                        cut,
                    });
                } else {
                    self.ops.copy(sources, dest, cut, ConflictPolicy::KeepBoth);
                }
            }
            Action::CopyText(text) => {
                ctx.copy_text(text.clone());
                self.ui.clipboard_text = Some(text);
                self.ui.toast("Path copied", ToastKind::Info);
            }
            Action::SelectAll => {
                let show_hidden = self.config.show_hidden;
                if let Some(pane) = self.active_pane_mut() {
                    pane.select_all(show_hidden);
                }
            }
            Action::InvertSelection => {
                let show_hidden = self.config.show_hidden;
                if let Some(pane) = self.active_pane_mut() {
                    pane.invert_selection(show_hidden);
                }
            }
            Action::DeselectAll => {
                if let Some(pane) = self.active_pane_mut() {
                    pane.clear_selection();
                }
            }
            Action::SelectPath(path) => {
                if let Some(pane) = self.active_pane_mut() {
                    pane.select_only(path.clone());
                    pane.scroll_to = Some(path);
                }
            }
            Action::ActivatePane { tab, pane } => {
                if let Some(index) = self.tabs.iter().position(|t| t.id == tab) {
                    self.active_tab = index;
                    if let Some(tab) = self.tabs.get_mut(index) {
                        if let Some(pane_index) = tab.panes.iter().position(|p| p.id == pane) {
                            tab.active = pane_index;
                        }
                    }
                }
            }
            Action::AddBookmark(path) => {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.display().to_string());
                let editing = self.config.bookmarks.iter().any(|b| b.path == path);
                self.dialog = Some(Dialog::Bookmark {
                    path,
                    name,
                    editing,
                    focus: true,
                });
            }
            Action::RemoveBookmark(path) => {
                self.config.remove_bookmark(&path);
                self.config_dirty = true;
                self.ui.toast("Bookmark removed", ToastKind::Info);
            }
            Action::ShowProperties(paths) => {
                self.open_properties(paths);
            }
            Action::EmptyTrash => {
                let count = trash::count();
                if count == 0 {
                    self.ui.toast("Trash is already empty", ToastKind::Info);
                } else {
                    self.dialog = Some(Dialog::EmptyTrash { count });
                }
            }
            Action::RestoreTrash(items) => {
                self.ops.restore(items);
            }
            Action::DeleteTrash(items) => {
                self.dialog = Some(Dialog::DeleteTrash { items });
            }
            Action::Undo => {
                if let Some(entry) = self.undo.pop() {
                    self.apply_undo(entry);
                } else {
                    self.ui.toast("Nothing to undo", ToastKind::Info);
                }
            }
            Action::Compress(paths) => {
                let Some(dest) = self.active_dir() else {
                    return;
                };
                let default = paths
                    .first()
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "Archive".to_string());
                self.dialog = Some(Dialog::Compress {
                    paths,
                    dest,
                    name: default,
                    format: crate::ops::ArchiveFormat::TarGz,
                    error: None,
                });
            }
            Action::Extract(path) => {
                let Some(dest) = self.active_dir() else {
                    return;
                };
                if fsu::is_trash_path(&dest) {
                    self.ui.toast("Cannot extract into Trash", ToastKind::Error);
                    return;
                }
                self.ops.extract(path, dest);
            }
            Action::ExtractHere(path) => {
                let Some(dest) = self.active_dir() else {
                    return;
                };
                if fsu::is_trash_path(&dest) {
                    self.ui.toast("Cannot extract into Trash", ToastKind::Error);
                    return;
                }
                self.ops.extract_new_folder(path, dest);
                self.ui.toast("Extracting…", ToastKind::Info);
            }
            Action::ExtractTo(path) => {
                let Some(parent) = path.parent().map(|p| p.to_path_buf()) else {
                    return;
                };
                if fsu::is_trash_path(&parent) {
                    self.ui.toast("Cannot extract into Trash", ToastKind::Error);
                    return;
                }
                self.ops.extract_new_folder(path, parent);
                self.ui.toast("Extracting…", ToastKind::Info);
            }
            Action::PasteInto(dest) => {
                if fsu::is_trash_path(&dest) {
                    self.ui.toast("Cannot paste into Trash", ToastKind::Error);
                    return;
                }
                let (mut sources, cut) = if let Some(clipboard) = &self.clipboard {
                    (clipboard.paths.clone(), clipboard.cut)
                } else if let Some(text) = &self.ui.clipboard_text {
                    let paths: Vec<PathBuf> = text
                        .lines()
                        .map(|line| PathBuf::from(line.trim()))
                        .filter(|path| path.exists())
                        .collect();
                    (paths, false)
                } else {
                    (Vec::new(), false)
                };
                sources.retain(|path| path.exists());
                if sources.is_empty() {
                    self.ui.toast("Nothing to paste", ToastKind::Info);
                    return;
                }
                sources.retain(|source| source.parent() != Some(dest.as_path()) || !cut);
                let before = sources.len();
                sources.retain(|source| !dest.starts_with(source));
                if sources.len() != before {
                    self.ui
                        .toast("Cannot paste a folder into itself", ToastKind::Error);
                }
                if sources.is_empty() {
                    return;
                }
                let conflicts = fsu::conflicts(&sources, &dest);
                if conflicts.is_empty() {
                    self.ops.copy(sources, dest, cut, ConflictPolicy::KeepBoth);
                } else {
                    self.dialog = Some(Dialog::Conflict {
                        count: conflicts.len(),
                        sources,
                        dest,
                        cut,
                    });
                }
            }
            Action::ForgetRecent(path) => {
                self.config.recent.retain(|p| p != &path);
                self.config_dirty = true;
            }
            Action::OpenInNewWindow(path) => {
                let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("manatee"));
                let _ = std::process::Command::new(exe)
                    .arg(&path)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn();
            }
            Action::ConnectServer => {
                self.dialog = Some(Dialog::Connect {
                    protocol: "sftp".to_string(),
                    host: String::new(),
                    user: String::new(),
                    port: String::new(),
                    path: String::new(),
                    error: None,
                });
            }
            Action::Eject(mount) => match mounts::eject(&mount) {
                Ok(message) => {
                    self.ui.toast(message, ToastKind::Success);
                    self.mounts = mounts::list();
                }
                Err(err) => self
                    .ui
                    .toast(format!("Could not eject: {err}"), ToastKind::Error),
            },
            Action::ToggleTheme => {
                // An explicit toggle overrides the desktop scheme.
                self.config.dark = !self.theme.dark;
                self.theme = Theme::new(self.config.dark);
                self.theme.apply(ctx);
                self.icons.set_theme(self.config.dark);
                self.config_dirty = true;
            }
            Action::ShowShortcuts => self.dialog = Some(Dialog::Shortcuts),
            Action::ShowAbout => self.dialog = Some(Dialog::About),
            Action::ShowSettings => self.dialog = Some(Dialog::Settings),
            Action::Quit => {
                self.save_state();
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Action::StartSearch { pane, query } => {
                let show_hidden = self.config.show_hidden;
                if let Some(pane) = self.pane_by_id_mut(pane) {
                    pane.start_search(query, show_hidden);
                }
            }
            Action::ClearSearch(id) => {
                if let Some(pane) = self.pane_by_id_mut(id) {
                    pane.clear_search();
                }
            }
            Action::Toast { text, kind } => self.ui.toast(text, kind),
            Action::Error { title, message } => {
                self.dialog = Some(Dialog::Error { title, message });
            }
            Action::FocusSearch => {
                self.ui.show_search = true;
                self.ui.search_focus = true;
            }
            Action::ToggleSearch => {
                self.ui.show_search = !self.ui.show_search;
                if self.ui.show_search {
                    self.ui.search_focus = true;
                } else if let Some(pane) = self.active_pane_mut() {
                    pane.filter.clear();
                }
            }
            Action::EditPath => {
                if let Some(pane) = self.active_pane() {
                    self.ui.path_edit = Some(PathEdit {
                        text: pane.path.display().to_string(),
                        focus: true,
                    });
                }
            }
        }
    }

    fn apply_undo(&mut self, entry: UndoEntry) {
        let label = entry.label();
        match entry {
            UndoEntry::Rename { from, to } => {
                if let Err(err) = fs::rename(&to, &from) {
                    self.ui
                        .toast(format!("Could not undo rename: {err}"), ToastKind::Error);
                    return;
                }
            }
            UndoEntry::BatchRename { pairs } => {
                let mut errors = Vec::new();
                for (from, to) in pairs.iter().rev() {
                    if let Err(err) = fs::rename(to, from) {
                        errors.push(format!("{}: {err}", to.display()));
                    }
                }
                if !errors.is_empty() {
                    self.ui.toast(errors.join("\n"), ToastKind::Error);
                }
            }
            UndoEntry::Move { pairs } => {
                let mut errors = Vec::new();
                for (from, to) in pairs.iter().rev() {
                    if let Err(err) = crate::ops::undo_move(to, from) {
                        errors.push(err);
                    }
                }
                if !errors.is_empty() {
                    self.ui.toast(errors.join("\n"), ToastKind::Error);
                }
            }
            UndoEntry::Copy { created } => {
                for path in created {
                    let _ = fsu::remove_path(&path);
                }
            }
            UndoEntry::Trash { items } => {
                self.ops.restore(items);
            }
            UndoEntry::Create { paths, .. } => {
                for path in paths {
                    let _ = fsu::remove_path(&path);
                }
            }
        }
        self.refresh_all_panes();
        self.trash_count = trash::count();
        self.ui.toast(format!("Undid {label}"), ToastKind::Info);
    }

    /// Gather metadata for `paths` and open the Properties dialog.
    fn open_properties(&mut self, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        let mut meta = Vec::new();
        for path in &paths {
            if let Ok(sym) = fs::symlink_metadata(path) {
                let target_meta = if sym.file_type().is_symlink() {
                    fs::metadata(path).ok()
                } else {
                    Some(sym.clone())
                };
                let info = target_meta.as_ref().unwrap_or(&sym);
                let item_count = if info.is_dir() {
                    fs::read_dir(path).ok().map(|rd| rd.flatten().count())
                } else {
                    None
                };
                meta.push(PropMeta {
                    name: path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| path.display().to_string()),
                    is_dir: info.is_dir(),
                    size: if info.is_dir() { 0 } else { info.len() },
                    modified: info.modified().ok(),
                    accessed: info.accessed().ok(),
                    mode: info.permissions().mode(),
                    owner: fsu::owner_name(info),
                    group: fsu::group_name(info),
                    target: if sym.file_type().is_symlink() {
                        fs::read_link(path).ok()
                    } else {
                        None
                    },
                    item_count,
                });
            }
        }
        if meta.is_empty() {
            self.ui.toast("Could not read properties", ToastKind::Error);
            return;
        }
        let mode = meta[0].mode;
        self.dialog = Some(Dialog::Properties(PropertiesDialog {
            paths,
            meta,
            mode,
            mode_text: format!("{:04o}", mode & 0o7777),
            mode_changed: false,
            executable: mode & 0o111 != 0,
            dir_size_job: None,
            checksum_job: None,
            checksum_algo: "SHA-256",
            error: None,
        }));
    }

    /// Debug helper used by the screenshot harness (`MANATEE_DEBUG_DIALOG`).
    pub fn open_debug_dialog(&mut self, kind: &str) {
        let dir = self
            .active_pane()
            .map(|pane| pane.path.clone())
            .unwrap_or_else(|| dirs::home_dir().unwrap_or_else(|| PathBuf::from("/")));
        let sample = self
            .active_pane()
            .and_then(|pane| pane.displayed().first().map(|e| e.path.clone()))
            .unwrap_or_else(|| dir.join("example.txt"));
        match kind {
            "settings" => self.dialog = Some(Dialog::Settings),
            "shortcuts" => self.dialog = Some(Dialog::Shortcuts),
            "about" => self.dialog = Some(Dialog::About),
            "newfolder" => {
                self.dialog = Some(Dialog::NewFolder {
                    parent: dir,
                    name: "New Folder".to_string(),
                    error: None,
                    focus: false,
                })
            }
            "rename" => {
                self.dialog = Some(Dialog::Rename {
                    name: sample
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    path: sample,
                    error: None,
                    focus: false,
                })
            }
            "connect" => {
                self.dialog = Some(Dialog::Connect {
                    protocol: "sftp".to_string(),
                    host: String::new(),
                    user: String::new(),
                    port: "22".to_string(),
                    path: String::new(),
                    error: None,
                })
            }
            "compress" => {
                self.dialog = Some(Dialog::Compress {
                    paths: vec![sample],
                    dest: dir,
                    name: "Archive".to_string(),
                    format: crate::ops::ArchiveFormat::TarGz,
                    error: None,
                })
            }
            "properties" => self.open_properties(vec![sample]),
            "batch" => {
                self.dialog = Some(Dialog::BatchRename(BatchRenameDialog {
                    paths: vec![sample],
                    find: String::new(),
                    replace: String::new(),
                    prefix: String::new(),
                    suffix: String::new(),
                    number: false,
                    start: 1,
                    digits: 2,
                    include_ext: false,
                    error: None,
                }))
            }
            "delete" => {
                self.dialog = Some(Dialog::Delete {
                    paths: vec![sample],
                    permanent: false,
                })
            }
            "error" => {
                self.dialog = Some(Dialog::Error {
                    title: "Operation Failed".to_string(),
                    message: "Sample error message used for layout testing.".to_string(),
                })
            }
            _ => {}
        }
    }

    pub fn apps_for(&mut self, path: &Path) -> Vec<DesktopApp> {
        let stale = self
            .apps_cache
            .as_ref()
            .map(|(time, _)| time.elapsed() > Duration::from_secs(120))
            .unwrap_or(true);
        if stale {
            self.apps_cache = Some((Instant::now(), desktop::load_apps()));
        }
        let mime = mime_guess::from_path(path)
            .first()
            .map(|m| m.essence_str().to_string())
            .unwrap_or_else(|| "application/octet-stream".to_string());
        let apps = &self.apps_cache.as_ref().unwrap().1;
        let mut matching: Vec<DesktopApp> = apps
            .iter()
            .filter(|app| app.supports(&mime))
            .cloned()
            .collect();
        if matching.is_empty() {
            matching = apps.clone();
        }
        matching
    }

    pub fn is_trash_active(&self) -> bool {
        self.active_pane()
            .map(|pane| pane.is_trash())
            .unwrap_or(false)
    }

    pub fn batch_preview(&self, dialog: &BatchRenameDialog) -> Vec<(PathBuf, PathBuf, String)> {
        let mut out = Vec::new();
        for (index, path) in dialog.paths.iter().enumerate() {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let (stem, ext) = if dialog.include_ext {
                (name.as_str(), "")
            } else {
                match name.rfind('.') {
                    Some(pos) if pos > 0 => (&name[..pos], &name[pos..]),
                    _ => (name.as_str(), ""),
                }
            };
            let replaced = stem.replace(&dialog.find, &dialog.replace);
            let mut new_name = format!("{}{}{}", dialog.prefix, replaced, dialog.suffix);
            if dialog.number {
                let digits = dialog.digits.max(1);
                new_name.push_str(&format!(
                    " {:0width$}",
                    dialog.start.saturating_add(index as u32),
                    width = digits
                ));
            }
            new_name.push_str(ext);
            let new_path = path
                .parent()
                .map(|parent| parent.join(&new_name))
                .unwrap_or_else(|| PathBuf::from(&new_name));
            out.push((path.clone(), new_path, new_name));
        }
        out
    }
}

fn load_app_icon(ctx: &Context) -> Option<TextureHandle> {
    let bytes = include_bytes!("../assets/icons/manatee-128.png");
    let image = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (width, height) = image.dimensions();
    let color =
        egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], image.as_raw());
    Some(ctx.load_texture("manatee-app-icon", color, egui::TextureOptions::LINEAR))
}

impl eframe::App for ManateeApp {
    fn update(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        ManateeApp::update(self, ctx, frame);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_state();
    }
}
