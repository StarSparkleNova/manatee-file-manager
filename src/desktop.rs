//! Desktop-entry discovery and launching external applications.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

// ---------------------------------------------------------------------------
// Discovery
// ---------------------------------------------------------------------------

/// An installed application, parsed from a `.desktop` entry.
#[derive(Clone, Debug)]
pub struct DesktopApp {
    pub id: String,
    pub name: String,
    pub desktop_path: PathBuf,
    #[allow(dead_code)]
    pub icon: String,
    pub mime_types: Vec<String>,
    #[allow(dead_code)]
    pub comment: String,
}

impl DesktopApp {
    /// Whether this app declares support for `mime` (handles `*/*` and `type/*`).
    pub fn supports(&self, mime: &str) -> bool {
        if self.mime_types.is_empty() {
            return false;
        }
        self.mime_types.iter().any(|candidate| {
            candidate == mime
                || candidate == "*/*"
                || (candidate.ends_with("/*") && mime.starts_with(candidate.trim_end_matches('*')))
        })
    }
}

/// Directories to scan for `.desktop` files, in priority order.
pub fn application_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![
        PathBuf::from("/usr/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
        PathBuf::from("/var/lib/flatpak/exports/share/applications"),
    ];
    if let Some(data) = dirs::data_dir() {
        dirs.push(data.join("applications"));
        dirs.push(data.join("flatpak/exports/share/applications"));
    }
    if let Some(data_dirs) = std::env::var_os("XDG_DATA_DIRS") {
        for dir in std::env::split_paths(&data_dirs) {
            dirs.push(dir.join("applications"));
        }
    }
    dirs
}

/// Load every visible application, de-duplicated by desktop-file id.
pub fn load_apps() -> Vec<DesktopApp> {
    let mut by_id: HashMap<String, DesktopApp> = HashMap::new();
    for dir in application_dirs() {
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        for item in rd.flatten() {
            let path = item.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            if let Some(app) = parse_desktop_file(&path) {
                let id = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| app.id.clone());
                by_id.insert(id, app);
            }
        }
    }
    let mut apps: Vec<_> = by_id.into_values().collect();
    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    apps
}

/// Parse a single `.desktop` file, returning `None` for hidden/terminal entries.
fn parse_desktop_file(path: &Path) -> Option<DesktopApp> {
    let text = fs::read_to_string(path).ok()?;
    let mut in_entry = false;
    let mut name = None;
    let mut icon = None;
    let mut comment = None;
    let mut mime_types = Vec::new();
    let mut no_display = false;
    let mut hidden = false;
    let mut kind = None;
    let mut terminal = false;

    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "Name" => name = Some(value.to_string()),
            "Icon" => icon = Some(value.to_string()),
            "Comment" => comment = Some(value.to_string()),
            "MimeType" => {
                mime_types = value
                    .split(';')
                    .filter(|s| !s.trim().is_empty())
                    .map(|s| s.trim().to_string())
                    .collect();
            }
            "NoDisplay" => no_display = value.eq_ignore_ascii_case("true"),
            "Hidden" => hidden = value.eq_ignore_ascii_case("true"),
            "Type" => kind = Some(value.to_string()),
            "Terminal" => terminal = value.eq_ignore_ascii_case("true"),
            _ => {}
        }
    }

    if no_display || hidden || terminal || kind.as_deref() != Some("Application") {
        return None;
    }
    let name = name?;
    let id = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| name.clone());

    Some(DesktopApp {
        id,
        name,
        desktop_path: path.to_path_buf(),
        icon: icon.unwrap_or_else(|| "application-x-executable".to_string()),
        mime_types,
        comment: comment.unwrap_or_default(),
    })
}

/// Apps that can open `path`, falling back to all apps when nothing matches.
#[allow(dead_code)]
pub fn apps_for(path: &Path) -> Vec<DesktopApp> {
    let mime = mime_guess::from_path(path)
        .first()
        .map(|m| m.essence_str().to_string())
        .unwrap_or_else(|| "application/octet-stream".to_string());
    let apps = load_apps();
    let mut matching: Vec<_> = apps.iter().filter(|a| a.supports(&mime)).cloned().collect();
    if matching.is_empty() {
        matching = apps;
    }
    matching
}

// ---------------------------------------------------------------------------
// Launching
// ---------------------------------------------------------------------------

/// Open `path` with the desktop's default handler (`gio open`, then `xdg-open`).
pub fn open_default(path: &Path) -> io::Result<()> {
    let args = [
        std::ffi::OsString::from("open"),
        path.as_os_str().to_os_string(),
    ];
    if spawn_detached_os("gio", &args).is_ok() {
        return Ok(());
    }
    spawn_detached("xdg-open", &[path.as_os_str()])
}

/// Open `path` with a specific application.
pub fn open_with(app: &DesktopApp, path: &Path) -> io::Result<()> {
    spawn_detached_os(
        "gio",
        &[
            std::ffi::OsString::from("launch"),
            app.desktop_path.clone().into_os_string(),
            path.as_os_str().to_os_string(),
        ],
    )
}

/// Open a terminal in `path`, trying the configured command then common fallbacks.
pub fn open_terminal(path: &Path, configured: &str) -> io::Result<()> {
    let program = configured.trim();
    let base = Path::new(program)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| program.to_string());
    let args: Vec<std::ffi::OsString> = match base.as_str() {
        "konsole" => vec!["--workdir".into(), path.into()],
        "gnome-terminal" => vec!["--working-directory".into(), path.into()],
        "alacritty" | "kitty" | "foot" | "wezterm" => {
            vec!["--working-directory".into(), path.into()]
        }
        "xterm" => vec!["-cd".into(), path.into()],
        _ => vec![path.into()],
    };
    if spawn_detached_os(program, &args).is_ok() {
        return Ok(());
    }
    for fallback in ["konsole", "x-terminal-emulator", "gnome-terminal", "xterm"] {
        if fallback == program {
            continue;
        }
        let args: Vec<std::ffi::OsString> = match fallback {
            "konsole" => vec!["--workdir".into(), path.into()],
            "gnome-terminal" => vec!["--working-directory".into(), path.into()],
            _ => vec!["-cd".into(), path.into()],
        };
        if spawn_detached_os(fallback, &args).is_ok() {
            return Ok(());
        }
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        "no terminal emulator found",
    ))
}

/// Convenience wrapper around [`spawn_detached_os`].
fn spawn_detached(program: &str, args: &[&std::ffi::OsStr]) -> io::Result<()> {
    let owned: Vec<std::ffi::OsString> = args.iter().map(|a| a.to_os_string()).collect();
    spawn_detached_os(program, &owned)
}

/// Spawn a program fully detached from this process (no window, no wait).
fn spawn_detached_os(program: &str, args: &[std::ffi::OsString]) -> io::Result<()> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // Start the child in its own session so it survives the app and is reaped
    // by init rather than needing a waiter thread per launch.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        unsafe {
            cmd.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
    }
    cmd.spawn()?;
    Ok(())
}
