//! Persisted user configuration.
//!
//! The whole configuration is a single JSON document stored under
//! `$XDG_CONFIG_HOME/manatee/config.json` (or `$MANATEE_CONFIG_DIR` when set,
//! which is how the test harness isolates runs). Loading is forgiving: a
//! missing or malformed file falls back to [`Config::default`], and every
//! value is clamped by [`Config::sanitize`] so a hand-edited file cannot push
//! the UI into an unusable state.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

/// Application version, taken from `Cargo.toml` at compile time.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// How a pane lays out its entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ViewMode {
    /// Zoomable grid of large icons.
    Icons,
    /// Tabular list with columns.
    Details,
}

impl Default for ViewMode {
    fn default() -> Self {
        Self::Icons
    }
}

/// The column a details view is sorted by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SortKey {
    Name,
    Size,
    Type,
    Modified,
}

impl Default for SortKey {
    fn default() -> Self {
        Self::Name
    }
}

impl SortKey {
    /// Human-readable column title.
    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Size => "Size",
            Self::Type => "Type",
            Self::Modified => "Modified",
        }
    }
}

/// A user-defined shortcut in the sidebar.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Bookmark {
    pub name: String,
    pub path: PathBuf,
}

/// The complete persisted state.
///
/// `#[serde(default)]` means older config files (missing newer fields) still
/// load, filling gaps from [`Config::default`].
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Dark colour scheme.
    pub dark: bool,
    /// Show dot-files.
    pub show_hidden: bool,
    /// Default view mode for new panes.
    pub view: ViewMode,
    /// Default sort column.
    pub sort: SortKey,
    /// Sort ascending.
    pub ascending: bool,
    /// Two panes side by side.
    pub split: bool,
    /// Show the places sidebar.
    pub show_sidebar: bool,
    /// Show the information panel.
    pub show_info: bool,
    /// Sidebar width in points.
    pub sidebar_width: f32,
    /// Information panel width in points.
    pub info_width: f32,
    /// Icon size in the icon view.
    pub icon_size: f32,
    /// Split view divider position (0.0–1.0).
    pub split_ratio: f32,
    /// Last window size `[width, height]`.
    pub window: [f32; 2],
    /// Sidebar bookmarks.
    pub bookmarks: Vec<Bookmark>,
    /// Tabs to restore on startup.
    pub last_tabs: Vec<PathBuf>,
    /// Second pane path for split view.
    pub last_split_path: Option<PathBuf>,
    /// Ask before moving items to the Trash.
    pub confirm_delete: bool,
    /// Restore the previous session on startup.
    pub restore_session: bool,
    /// Generate image/PDF thumbnails.
    pub show_thumbnails: bool,
    /// Sort folders before files.
    pub folders_first: bool,
    /// Terminal emulator command.
    pub terminal: String,
    /// Show the "Recent" sidebar section.
    pub show_recent: bool,
    /// Maximum number of recent entries to keep.
    pub recent_max: usize,
    /// Recently visited directories, most recent first.
    pub recent: Vec<PathBuf>,
}

impl Default for Config {
    fn default() -> Self {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));
        Self {
            dark: true,
            show_hidden: false,
            view: ViewMode::Icons,
            sort: SortKey::Name,
            ascending: true,
            split: false,
            show_sidebar: true,
            show_info: false,
            sidebar_width: 208.0,
            info_width: 286.0,
            icon_size: 48.0,
            split_ratio: 0.5,
            window: [1180.0, 760.0],
            bookmarks: Vec::new(),
            last_tabs: vec![home],
            last_split_path: None,
            confirm_delete: true,
            restore_session: true,
            show_thumbnails: true,
            folders_first: true,
            terminal: "konsole".to_string(),
            show_recent: true,
            recent_max: 20,
            recent: Vec::new(),
        }
    }
}

impl Config {
    /// Directory holding `config.json`.
    ///
    /// `MANATEE_CONFIG_DIR` overrides the XDG location (used by tests).
    pub fn dir() -> PathBuf {
        if let Some(dir) = std::env::var_os("MANATEE_CONFIG_DIR") {
            return PathBuf::from(dir);
        }
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("manatee")
    }

    /// Full path of the JSON config file.
    pub fn path() -> PathBuf {
        Self::dir().join("config.json")
    }

    /// Load the config, falling back to defaults on any error.
    pub fn load() -> Self {
        let mut cfg = fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str::<Self>(&s).ok())
            .unwrap_or_default();
        cfg.sanitize();
        cfg
    }

    /// Persist atomically: write a temp file, then rename over the target.
    pub fn save(&self) {
        let dir = Self::dir();
        if fs::create_dir_all(&dir).is_err() {
            return;
        }
        let Ok(text) = serde_json::to_string_pretty(self) else {
            return;
        };
        let tmp = dir.join("config.json.tmp");
        if fs::write(&tmp, text).is_ok() {
            let _ = fs::rename(tmp, Self::path());
        }
    }

    /// Clamp every numeric value into a safe range and drop stale paths.
    ///
    /// This runs on load, so a corrupted or hand-edited file cannot make the
    /// window unreadably small or the panels collapse.
    pub fn sanitize(&mut self) {
        self.sidebar_width = self.sidebar_width.clamp(150.0, 420.0);
        self.info_width = self.info_width.clamp(220.0, 520.0);
        self.icon_size = self.icon_size.clamp(24.0, 128.0);
        self.split_ratio = self.split_ratio.clamp(0.18, 0.82);
        self.window[0] = self.window[0].clamp(720.0, 10000.0);
        self.window[1] = self.window[1].clamp(460.0, 10000.0);
        self.last_tabs.retain(|p| p.is_dir());
        if self.last_tabs.is_empty() {
            self.last_tabs
                .push(dirs::home_dir().unwrap_or_else(|| PathBuf::from("/")));
        }
        if self.terminal.trim().is_empty() {
            self.terminal = "konsole".to_string();
        }
    }

    /// Add a bookmark, or rename the existing one for the same path.
    pub fn add_bookmark(&mut self, name: String, path: PathBuf) {
        if let Some(existing) = self.bookmarks.iter_mut().find(|b| b.path == path) {
            existing.name = name;
        } else {
            self.bookmarks.push(Bookmark { name, path });
            // Keep the sidebar list alphabetical, ignoring case.
            self.bookmarks
                .sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        }
    }

    /// Remove the bookmark pointing at `path`.
    pub fn remove_bookmark(&mut self, path: &std::path::Path) {
        self.bookmarks.retain(|b| b.path != path);
    }

    /// Record a directory as recently visited (most recent first, no duplicates).
    pub fn touch_recent(&mut self, path: &std::path::Path) {
        if !self.show_recent || crate::fs::is_trash_path(path) {
            return;
        }
        self.recent.retain(|p| p != path);
        self.recent.insert(0, path.to_path_buf());
        self.recent.truncate(self.recent_max.max(1));
    }
}
