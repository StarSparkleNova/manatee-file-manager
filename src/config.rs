use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ViewMode {
    Icons,
    Details,
}

impl Default for ViewMode {
    fn default() -> Self {
        Self::Icons
    }
}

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

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Bookmark {
    pub name: String,
    pub path: PathBuf,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub dark: bool,
    pub show_hidden: bool,
    pub view: ViewMode,
    pub sort: SortKey,
    pub ascending: bool,
    pub split: bool,
    pub show_sidebar: bool,
    pub show_info: bool,
    pub sidebar_width: f32,
    pub info_width: f32,
    pub icon_size: f32,
    pub split_ratio: f32,
    pub window: [f32; 2],
    pub bookmarks: Vec<Bookmark>,
    pub last_tabs: Vec<PathBuf>,
    pub last_split_path: Option<PathBuf>,
    pub confirm_delete: bool,
    pub restore_session: bool,
    pub show_thumbnails: bool,
    pub folders_first: bool,
    pub terminal: String,
    pub show_recent: bool,
    pub recent_max: usize,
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
    pub fn dir() -> PathBuf {
        if let Some(dir) = std::env::var_os("MANATEE_CONFIG_DIR") {
            return PathBuf::from(dir);
        }
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("manatee")
    }

    pub fn path() -> PathBuf {
        Self::dir().join("config.json")
    }

    pub fn load() -> Self {
        let mut cfg = fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str::<Self>(&s).ok())
            .unwrap_or_default();
        cfg.sanitize();
        cfg
    }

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

    pub fn add_bookmark(&mut self, name: String, path: PathBuf) {
        if let Some(existing) = self.bookmarks.iter_mut().find(|b| b.path == path) {
            existing.name = name;
        } else {
            self.bookmarks.push(Bookmark { name, path });
            self.bookmarks
                .sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        }
    }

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
