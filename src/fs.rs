//! File-system model and helpers.
//!
//! Manatee deliberately keeps its model close to POSIX: a directory listing is
//! a snapshot of `Entry` values, and every operation is expressed with ordinary
//! `std::fs` calls so behaviour is predictable and easy to audit.

use std::ffi::CString;
use std::fs::{self, Metadata};
use std::io::{self, Read};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use chrono::{DateTime, Datelike, Local};

pub const TRASH_URI: &str = "trash://";

#[derive(Clone, Debug)]
pub struct TrashMeta {
    pub original: PathBuf,
    pub deleted: Option<DateTime<Local>>,
    pub info: PathBuf,
    pub stored: PathBuf,
}

#[derive(Clone, Debug)]
// ---------------------------------------------------------------------------
// Model
// ---------------------------------------------------------------------------

pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub is_symlink: bool,
    #[allow(dead_code)]
    pub is_exec: bool,
    pub hidden: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub icon: String,
    pub type_name: String,
    pub trash: Option<TrashMeta>,
}

impl Entry {
    pub fn from_path(path: &Path) -> Option<Self> {
        let name = path.file_name()?.to_string_lossy().into_owned();
        Self::from_path_named(path, name, None)
    }

    pub fn from_path_named(path: &Path, name: String, trash: Option<TrashMeta>) -> Option<Self> {
        let sym_meta = fs::symlink_metadata(path).ok();
        let is_symlink = sym_meta
            .as_ref()
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false);
        let target_meta = if is_symlink {
            fs::metadata(path).ok()
        } else {
            sym_meta.clone()
        };
        let meta = target_meta.or(sym_meta)?;

        let is_dir = meta.is_dir();
        let is_exec = !is_dir && meta.permissions().mode() & 0o111 != 0;
        let hidden = name.starts_with('.');
        let size = if is_dir { 0 } else { meta.len() };
        let modified = meta.modified().ok();
        let icon = icon_for(path, &name, is_dir, is_symlink, is_exec);
        let type_name = type_name_for(path, &name, is_dir, is_symlink, is_exec);

        Some(Self {
            path: path.to_path_buf(),
            name,
            is_dir,
            is_symlink,
            is_exec,
            hidden,
            size,
            modified,
            icon,
            type_name,
            trash,
        })
    }

    pub fn is_trash(&self) -> bool {
        self.trash.is_some()
    }

    /// Display name for search results: the parent folder, shortened with `~`.
    pub fn parent_display(&self) -> String {
        let Some(parent) = self.path.parent() else {
            return String::new();
        };
        display_path(parent)
    }
}

/// Whether `path` is the virtual Trash location (`trash://`).
pub fn is_trash_path(path: &Path) -> bool {
    path.as_os_str() == TRASH_URI
}

/// Read a directory (or the virtual Trash) into a list of [`Entry`] values.
// ---------------------------------------------------------------------------
// Directory reading
// ---------------------------------------------------------------------------

pub fn read_dir(path: &Path) -> io::Result<Vec<Entry>> {
    if is_trash_path(path) {
        return Ok(crate::trash::list_entries());
    }

    let mut entries = Vec::new();
    for item in fs::read_dir(path)? {
        let Ok(item) = item else { continue };
        let file_name = item.file_name();
        let Some(name) = file_name.to_str() else {
            // Non-UTF-8 names are shown lossily rather than hidden.
            let name = file_name.to_string_lossy().into_owned();
            if let Some(entry) = Entry::from_path_named(&item.path(), name, None) {
                entries.push(entry);
            }
            continue;
        };
        if let Some(entry) = Entry::from_path_named(&item.path(), name.to_string(), None) {
            entries.push(entry);
        }
    }
    Ok(entries)
}

#[allow(dead_code)]
pub fn entry_count(path: &Path) -> usize {
    fs::read_dir(path)
        .map(|rd| rd.flatten().count())
        .unwrap_or(0)
}

/// Whether `path` exists (following symlinks).
// ---------------------------------------------------------------------------
// Path helpers
// ---------------------------------------------------------------------------

pub fn path_exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// Whether `child` is inside `parent`.
pub fn is_within(parent: &Path, child: &Path) -> bool {
    child.starts_with(parent)
}

/// Return `dir/name`, or `dir/name (n)` if that already exists.
pub fn unique_path(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !path_exists(&first) {
        return first;
    }
    let (stem, ext) = split_name(name);
    for i in 1..10_000u32 {
        let candidate = dir.join(format!("{stem} ({i}){ext}"));
        if !path_exists(&candidate) {
            return candidate;
        }
    }
    dir.join(format!("{stem} ({}){ext}", std::process::id()))
}

fn split_name(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(pos) if pos > 0 && pos + 1 < name.len() => (&name[..pos], &name[pos..]),
        _ => (name, ""),
    }
}

/// The subset of `sources` that would overwrite something in `dest`.
pub fn conflicts(sources: &[PathBuf], dest: &Path) -> Vec<PathBuf> {
    sources
        .iter()
        .filter_map(|src| src.file_name().map(|n| dest.join(n)))
        .filter(|p| path_exists(p))
        .collect()
}

/// Delete a file, symlink or directory tree.
pub fn remove_path(path: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if meta.is_dir() && !meta.file_type().is_symlink() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

/// Copy access/modification times from `src` to `dst` (Unix only).
pub fn copy_times(src: &Path, dst: &Path, follow: bool) -> io::Result<()> {
    let meta = if follow {
        fs::metadata(src)?
    } else {
        fs::symlink_metadata(src)?
    };
    let cpath = CString::new(dst.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "path contains NUL"))?;
    let times = [
        libc::timespec {
            tv_sec: meta.atime() as libc::time_t,
            tv_nsec: meta.atime_nsec() as libc::c_long,
        },
        libc::timespec {
            tv_sec: meta.mtime() as libc::time_t,
            tv_nsec: meta.mtime_nsec() as libc::c_long,
        },
    ];
    let flags = if follow { 0 } else { libc::AT_SYMLINK_NOFOLLOW };
    let rc = unsafe { libc::utimensat(libc::AT_FDCWD, cpath.as_ptr(), times.as_ptr(), flags) };
    if rc == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// `(free, total)` bytes for the filesystem containing `path`.
pub fn free_space(path: &Path) -> Option<(u64, u64)> {
    let cpath = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::statvfs(cpath.as_ptr(), &mut stat) };
    if rc != 0 {
        return None;
    }
    let block = stat.f_frsize as u64;
    let total = stat.f_blocks as u64 * block;
    let free = stat.f_bavail as u64 * block;
    Some((free, total))
}

/// Human-readable size, e.g. `1.50 KiB`.
// ---------------------------------------------------------------------------
// Formatting
// ---------------------------------------------------------------------------

pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if value >= 100.0 {
        format!("{value:.0} {}", UNITS[unit])
    } else if value >= 10.0 {
        format!("{value:.1} {}", UNITS[unit])
    } else {
        format!("{value:.2} {}", UNITS[unit])
    }
}

#[allow(dead_code)]
/// Thousands-separated integer, e.g. `1,234,567`.
#[allow(dead_code)]
pub fn format_count(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Short timestamp: today → `HH:MM`, this year → `DD Mon`, else with year.
pub fn format_datetime(time: SystemTime) -> String {
    let dt: DateTime<Local> = time.into();
    let today = Local::now().date_naive();
    let date = dt.date_naive();
    if date == today {
        format!("Today {}", dt.format("%H:%M"))
    } else if date == today.pred_opt().unwrap_or(today) {
        format!("Yesterday {}", dt.format("%H:%M"))
    } else if date.year() == today.year() {
        dt.format("%b %-d  %H:%M").to_string()
    } else {
        dt.format("%Y-%m-%d").to_string()
    }
}

/// Full timestamp `YYYY-MM-DD HH:MM:SS`.
pub fn format_datetime_full(time: SystemTime) -> String {
    let dt: DateTime<Local> = time.into();
    dt.format("%Y-%m-%d %H:%M:%S").to_string()
}

/// Render mode bits as `rwxr-xr-x` (with a leading `d`/`l`).
pub fn permissions_string(meta: &Metadata) -> String {
    let mode = meta.permissions().mode();
    let mut out = String::with_capacity(10);
    out.push(if meta.is_dir() {
        'd'
    } else if meta.file_type().is_symlink() {
        'l'
    } else {
        '-'
    });
    let bits = [
        (0o400, 'r'),
        (0o200, 'w'),
        (0o100, 'x'),
        (0o040, 'r'),
        (0o020, 'w'),
        (0o010, 'x'),
        (0o004, 'r'),
        (0o002, 'w'),
        (0o001, 'x'),
    ];
    for (bit, ch) in bits {
        out.push(if mode & bit != 0 { ch } else { '-' });
    }
    out
}

/// Change permission bits (Unix only).
pub fn chmod(path: &Path, mode: u32) -> io::Result<()> {
    fs::set_permissions(path, fs::Permissions::from_mode(mode & 0o7777))
}

/// Owner user name, or the numeric uid if it cannot be resolved.
pub fn owner_name(meta: &Metadata) -> String {
    unsafe {
        let mut pwd: libc::passwd = std::mem::zeroed();
        let mut buf = vec![0 as libc::c_char; 4096];
        let mut result: *mut libc::passwd = std::ptr::null_mut();
        let rc = libc::getpwuid_r(
            meta.uid(),
            &mut pwd,
            buf.as_mut_ptr(),
            buf.len(),
            &mut result,
        );
        if rc == 0 && !result.is_null() && !pwd.pw_name.is_null() {
            return std::ffi::CStr::from_ptr(pwd.pw_name)
                .to_string_lossy()
                .into_owned();
        }
    }
    meta.uid().to_string()
}

/// Group name, or the numeric gid if it cannot be resolved.
pub fn group_name(meta: &Metadata) -> String {
    unsafe {
        let mut grp: libc::group = std::mem::zeroed();
        let mut buf = vec![0 as libc::c_char; 4096];
        let mut result: *mut libc::group = std::ptr::null_mut();
        let rc = libc::getgrgid_r(
            meta.gid(),
            &mut grp,
            buf.as_mut_ptr(),
            buf.len(),
            &mut result,
        );
        if rc == 0 && !result.is_null() && !grp.gr_name.is_null() {
            return std::ffi::CStr::from_ptr(grp.gr_name)
                .to_string_lossy()
                .into_owned();
        }
    }
    meta.gid().to_string()
}

/// Heuristic: does this look like a text file we can preview?
pub fn is_text_file(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    const TEXT_EXTS: &[&str] = &[
        "txt",
        "md",
        "markdown",
        "rs",
        "py",
        "js",
        "jsx",
        "ts",
        "tsx",
        "c",
        "h",
        "cpp",
        "hpp",
        "cc",
        "java",
        "kt",
        "go",
        "rb",
        "php",
        "sh",
        "bash",
        "zsh",
        "fish",
        "css",
        "scss",
        "html",
        "htm",
        "xml",
        "json",
        "jsonc",
        "toml",
        "yaml",
        "yml",
        "ini",
        "conf",
        "cfg",
        "log",
        "csv",
        "tsv",
        "sql",
        "svg",
        "desktop",
        "service",
        "gitignore",
        "dockerfile",
        "makefile",
        "cmake",
        "lua",
        "vim",
        "el",
        "tex",
        "org",
        "nfo",
        "diff",
        "patch",
    ];
    if TEXT_EXTS.contains(&ext.as_str()) {
        return true;
    }
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };
    let mut buf = [0u8; 4096];
    let Ok(n) = file.read(&mut buf) else {
        return false;
    };
    if n == 0 {
        return true;
    }
    let sample = &buf[..n];
    if sample.contains(&0) {
        return false;
    }
    let control = sample
        .iter()
        .filter(|b| **b < 0x09 || (**b > 0x0d && **b < 0x20))
        .count();
    control * 20 < n
}

/// Read the first `max_chars` characters of a text file.
pub fn read_text_preview(path: &Path, max_chars: usize) -> Option<String> {
    if !is_text_file(path) {
        return None;
    }
    let mut file = fs::File::open(path).ok()?;
    let mut buf = vec![0u8; max_chars.min(256 * 1024)];
    let n = file.read(&mut buf).ok()?;
    buf.truncate(n);
    let text = String::from_utf8_lossy(&buf);
    let mut out = String::new();
    for line in text.lines().take(400) {
        if out.chars().count() + line.chars().count() + 1 > max_chars {
            out.push_str("…");
            break;
        }
        out.push_str(line);
        out.push('\n');
    }
    Some(out)
}

/// Sort entries by `key`, optionally folders-first.
// ---------------------------------------------------------------------------
// Sorting and comparison
// ---------------------------------------------------------------------------

pub fn sort_entries(
    entries: &mut [Entry],
    key: crate::config::SortKey,
    ascending: bool,
    folders_first: bool,
) {
    use crate::config::SortKey;
    entries.sort_by(|a, b| {
        if folders_first && a.is_dir != b.is_dir {
            return b.is_dir.cmp(&a.is_dir);
        }
        let ord = match key {
            SortKey::Name => natural_cmp(&a.name, &b.name),
            SortKey::Size => a.size.cmp(&b.size),
            SortKey::Type => a
                .type_name
                .to_lowercase()
                .cmp(&b.type_name.to_lowercase())
                .then_with(|| natural_cmp(&a.name, &b.name)),
            SortKey::Modified => a.modified.cmp(&b.modified),
        };
        let ord = if ascending { ord } else { ord.reverse() };
        ord.then_with(|| natural_cmp(&a.name, &b.name))
    });
}

/// Case-insensitive natural ordering ("file2" before "file10").
/// Compare strings so `file2` sorts before `file10`.
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let a = a.as_bytes();
    let b = b.as_bytes();
    let (mut i, mut j) = (0usize, 0usize);
    while i < a.len() && j < b.len() {
        if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let si = i;
            while i < a.len() && a[i].is_ascii_digit() {
                i += 1;
            }
            let sj = j;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            let mut na = &a[si..i];
            let mut nb = &b[sj..j];
            while na.first() == Some(&b'0') && na.len() > 1 {
                na = &na[1..];
            }
            while nb.first() == Some(&b'0') && nb.len() > 1 {
                nb = &nb[1..];
            }
            match na.len().cmp(&nb.len()).then_with(|| na.cmp(nb)) {
                Ordering::Equal => continue,
                other => return other,
            }
        }
        let ca = a[i].to_ascii_lowercase();
        let cb = b[j].to_ascii_lowercase();
        if ca != cb {
            return ca.cmp(&cb);
        }
        i += 1;
        j += 1;
    }
    a.len().cmp(&b.len()).then_with(|| a.cmp(b))
}

/// Path with `$HOME` collapsed to `~`.
pub fn display_path(path: &Path) -> String {
    if is_trash_path(path) {
        return "Trash".to_string();
    }
    if let Some(home) = dirs::home_dir() {
        if path == home {
            return "Home".to_string();
        }
        if let Ok(rest) = path.strip_prefix(&home) {
            if rest.as_os_str().is_empty() {
                return "Home".to_string();
            }
            return format!("~/{}", rest.display());
        }
    }
    path.display().to_string()
}

/// Last component of a path (or `/` for the root).
pub fn path_title(path: &Path) -> String {
    if is_trash_path(path) {
        return "Trash".to_string();
    }
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| {
            if path == Path::new("/") {
                "File System".to_string()
            } else {
                path.display().to_string()
            }
        })
}

/// Extensions that can hold a runnable program or script.
const EXECUTABLE_EXTENSIONS: &[&str] = &[
    "sh", "bash", "zsh", "fish", "ksh", "csh", "tcsh", "dash", "ash", "py", "pyw", "pyi", "pl",
    "pm", "pod", "rb", "ru", "js", "mjs", "cjs", "lua", "php", "php3", "php4", "php5", "phps",
    "tcl", "exp", "itcl", "awk", "sed", "run", "bin", "out", "appimage", "app", "elf", "exe",
    "com", "scr", "jar", "war", "groovy", "gradle", "swift", "dart", "ps1", "psm1", "bat", "cmd",
];

/// Whether a file is the kind of thing that can be marked executable.
///
/// True for native binaries (ELF), scripts with a `#!` line, and files whose
/// extension is a known runnable format. Also true when the execute bit is
/// already set, so it can be cleared again.
/// Whether a file is the kind of thing that can be marked executable.
///
/// True for ELF binaries, scripts with a `#!` line, known runnable extensions,
/// or files that already have an execute bit.
pub fn is_executable_candidate(path: &Path) -> bool {
    if let Ok(meta) = fs::metadata(path) {
        if meta.permissions().mode() & 0o111 != 0 {
            return true;
        }
    }
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        let ext = ext.to_ascii_lowercase();
        if EXECUTABLE_EXTENSIONS.contains(&ext.as_str()) {
            return true;
        }
    }
    // Sniff the first bytes: ELF magic or a shebang.
    if let Ok(mut file) = fs::File::open(path) {
        use std::io::Read;
        let mut buf = [0u8; 4];
        if let Ok(n) = file.read(&mut buf) {
            if n >= 4 && &buf == b"\x7fELF" {
                return true;
            }
            if n >= 2 && &buf[..2] == b"#!" {
                return true;
            }
        }
    }
    false
}

/// Whether the file extension is a supported archive.
pub fn is_archive(path: &Path) -> bool {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    [
        ".zip", ".tar", ".tar.gz", ".tgz", ".tar.xz", ".txz", ".tar.bz2", ".tbz2", ".tar.zst",
        ".7z", ".rar", ".gz", ".xz", ".bz2",
    ]
    .iter()
    .any(|ext| name.ends_with(ext))
}

#[allow(dead_code)]
/// Archive name without its extension (used for "Extract Here" folders).
#[allow(dead_code)]
pub fn archive_stem(path: &Path) -> String {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "archive".to_string());
    let lower = name.to_ascii_lowercase();
    for suffix in [
        ".tar.gz", ".tar.xz", ".tar.bz2", ".tar.zst", ".tgz", ".txz", ".tbz2", ".zip", ".tar",
        ".7z", ".rar", ".gz", ".xz", ".bz2",
    ] {
        if lower.ends_with(suffix) {
            return name[..name.len() - suffix.len()].to_string();
        }
    }
    name
}

fn type_name_for(path: &Path, name: &str, is_dir: bool, is_symlink: bool, is_exec: bool) -> String {
    if is_dir {
        return "Folder".to_string();
    }
    if is_symlink && !path_exists(path) {
        return "Broken link".to_string();
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let known = match ext.as_str() {
        "txt" | "text" => "Plain text document",
        "md" | "markdown" => "Markdown document",
        "pdf" => "PDF document",
        "png" => "PNG image",
        "jpg" | "jpeg" => "JPEG image",
        "gif" => "GIF image",
        "webp" => "WebP image",
        "bmp" => "Bitmap image",
        "tif" | "tiff" => "TIFF image",
        "svg" => "SVG image",
        "heic" | "avif" => "Image",
        "mp3" => "MP3 audio",
        "flac" => "FLAC audio",
        "wav" => "WAV audio",
        "ogg" | "oga" => "Ogg audio",
        "m4a" => "MPEG-4 audio",
        "mp4" | "m4v" => "MPEG-4 video",
        "mkv" => "Matroska video",
        "webm" => "WebM video",
        "avi" => "AVI video",
        "mov" => "QuickTime video",
        "zip" => "ZIP archive",
        "7z" => "7-Zip archive",
        "rar" => "RAR archive",
        "tar" => "Tar archive",
        "gz" => "Gzip archive",
        "xz" => "XZ archive",
        "bz2" => "Bzip2 archive",
        "zst" => "Zstandard archive",
        "deb" => "Debian package",
        "rpm" => "RPM package",
        "appimage" => "AppImage application",
        "iso" => "Disc image",
        "rs" => "Rust source file",
        "py" => "Python script",
        "js" => "JavaScript source",
        "ts" => "TypeScript source",
        "c" => "C source file",
        "h" => "C header",
        "cpp" | "cc" | "cxx" => "C++ source file",
        "hpp" => "C++ header",
        "java" => "Java source file",
        "go" => "Go source file",
        "rb" => "Ruby script",
        "php" => "PHP script",
        "sh" | "bash" | "zsh" => "Shell script",
        "json" => "JSON document",
        "toml" => "TOML document",
        "yaml" | "yml" => "YAML document",
        "xml" => "XML document",
        "html" | "htm" => "HTML document",
        "css" => "Stylesheet",
        "desktop" => "Desktop entry",
        "exe" => "Executable",
        "ttf" | "otf" => "Font file",
        "vcf" => "Contact card",
        "ics" => "Calendar file",
        _ => "",
    };
    if !known.is_empty() {
        return known.to_string();
    }

    if is_exec {
        return "Executable".to_string();
    }

    let lower = name.to_ascii_lowercase();
    if lower == "makefile" {
        return "Makefile".to_string();
    }
    if lower == "dockerfile" {
        return "Dockerfile".to_string();
    }
    if lower.starts_with("readme") || lower.starts_with("license") || lower.starts_with("copying") {
        return "Plain text document".to_string();
    }

    if let Some(mime) = mime_guess::from_path(path).first() {
        let essence = mime.essence_str();
        if let Some(sub) = essence.strip_prefix("text/") {
            return format!("{} text", capitalize(sub));
        }
        if let Some(sub) = essence.strip_prefix("image/") {
            return format!("{} image", sub.to_ascii_uppercase());
        }
        if let Some(sub) = essence.strip_prefix("audio/") {
            return format!("{} audio", sub.to_ascii_uppercase());
        }
        if let Some(sub) = essence.strip_prefix("video/") {
            return format!("{} video", sub.to_ascii_uppercase());
        }
    }

    if !ext.is_empty() {
        format!("{} file", ext.to_ascii_uppercase())
    } else {
        "File".to_string()
    }
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// Choose an icon name for an entry.
// ---------------------------------------------------------------------------
// Icons and type names
// ---------------------------------------------------------------------------

pub fn icon_for(path: &Path, name: &str, is_dir: bool, is_symlink: bool, is_exec: bool) -> String {
    if is_dir {
        if is_symlink {
            return "folder-symlink".to_string();
        }
        if let Some(icon) = special_folder_icon(path) {
            return icon.to_string();
        }
        return "folder".to_string();
    }

    if is_symlink {
        // Use the target's icon when it resolves; the link emblem is drawn on top.
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            if let Some(icon) = extension_icon(ext) {
                return icon.to_string();
            }
        }
        return "emblem-symbolic-link".to_string();
    }

    if is_exec {
        return "application-x-executable".to_string();
    }

    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        if let Some(icon) = extension_icon(ext) {
            return icon.to_string();
        }
        let mime = mime_guess::from_path(path).first();
        if let Some(mime) = mime {
            let name = mime.essence_str().replace('/', "-");
            return name;
        }
    }

    let lower = name.to_ascii_lowercase();
    if lower.starts_with("readme")
        || lower.starts_with("license")
        || lower.starts_with("makefile")
        || lower == "dockerfile"
    {
        return "text-x-generic".to_string();
    }

    if let Ok(meta) = fs::metadata(path) {
        if meta.len() == 0 {
            return "text-x-generic".to_string();
        }
    }
    "application-octet-stream".to_string()
}

fn special_folder_icon(path: &Path) -> Option<&'static str> {
    let checks: [(&str, Option<PathBuf>); 8] = [
        ("folder-desktop", dirs::desktop_dir()),
        ("folder-downloads", dirs::download_dir()),
        ("folder-documents", dirs::document_dir()),
        ("folder-pictures", dirs::picture_dir()),
        ("folder-music", dirs::audio_dir()),
        ("folder-videos", dirs::video_dir()),
        (
            "folder-templates",
            dirs::home_dir().map(|h| h.join("Templates")),
        ),
        (
            "folder-publicshare",
            dirs::home_dir().map(|h| h.join("Public")),
        ),
    ];
    for (icon, candidate) in checks {
        if let Some(candidate) = candidate {
            if path == candidate {
                return Some(icon);
            }
        }
    }
    None
}

fn extension_icon(ext: &str) -> Option<&'static str> {
    let icon = match ext.to_ascii_lowercase().as_str() {
        "png" => "image-png",
        "jpg" | "jpeg" => "image-jpeg",
        "gif" => "image-gif",
        "webp" => "image-webp",
        "bmp" => "image-bmp",
        "svg" => "image-svg+xml",
        "tif" | "tiff" => "image-tiff",
        "ico" => "image-x-ico",
        "pdf" => "application-pdf",
        "txt" | "log" | "nfo" => "text-plain",
        "md" | "markdown" => "text-markdown",
        "html" | "htm" => "text-html",
        "css" => "text-css",
        "xml" => "text-xml",
        "json" => "application-json",
        "js" => "application-javascript",
        "ts" => "text-x-generic",
        "rs" => "text-x-generic",
        "py" => "text-x-python",
        "c" | "h" => "text-x-csrc",
        "cpp" | "cc" | "hpp" | "cxx" => "text-x-c++src",
        "sh" | "bash" | "zsh" => "application-x-shellscript",
        "zip" => "application-zip",
        "7z" => "application-x-7z-compressed",
        "rar" => "application-x-rar",
        "tar" => "application-x-tar",
        "gz" => "application-gzip",
        "xz" => "application-x-xz-compressed-tar",
        "bz2" => "application-x-bzip-compressed-tar",
        "zst" => "application-zstd",
        "deb" => "application-x-deb",
        "rpm" => "application-x-rpm",
        "iso" => "application-x-cd-image",
        "mp3" => "audio-mpeg",
        "flac" => "audio-x-flac",
        "wav" => "audio-x-wav",
        "ogg" | "oga" => "audio-x-vorbis+ogg",
        "m4a" => "audio-mp4",
        "mp4" | "m4v" => "video-mp4",
        "mkv" => "video-x-matroska",
        "webm" => "video-webm",
        "avi" => "video-x-msvideo",
        "mov" => "video-quicktime",
        "ttf" => "font-ttf",
        "otf" => "font-otf",
        "desktop" => "application-x-desktop",
        "appimage" => "application-x-executable",
        "exe" => "application-x-ms-dos-executable",
        "vcf" => "text-vcard",
        "ics" => "text-calendar",
        _ => return None,
    };
    Some(icon)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cmp::Ordering;

    #[test]
    fn natural_order_handles_numbers() {
        assert_eq!(natural_cmp("file2", "file10"), Ordering::Less);
        assert_eq!(natural_cmp("file10", "file2"), Ordering::Greater);
        assert_eq!(natural_cmp("img9", "img009"), Ordering::Less);
        assert_eq!(natural_cmp("a", "a"), Ordering::Equal);
        assert_eq!(natural_cmp("Apple", "apple"), Ordering::Less);
        assert_eq!(natural_cmp("x2y", "x2z"), Ordering::Less);
    }

    #[test]
    fn size_formatting_is_readable() {
        assert_eq!(format_size(0), "0 B");
        assert_eq!(format_size(512), "512 B");
        assert_eq!(format_size(1023), "1023 B");
        assert_eq!(format_size(1024), "1.00 KiB");
        assert_eq!(format_size(1536), "1.50 KiB");
        assert_eq!(format_size(1024 * 1024), "1.00 MiB");
        assert_eq!(format_size(100 * 1024 * 1024), "100 MiB");
    }

    #[test]
    fn count_formatting_groups_thousands() {
        assert_eq!(format_count(0), "0");
        assert_eq!(format_count(999), "999");
        assert_eq!(format_count(1000), "1,000");
        assert_eq!(format_count(1_234_567), "1,234,567");
    }

    #[test]
    fn unique_path_avoids_collisions() {
        let dir = std::env::temp_dir().join(format!(
            "manatee-test-unique-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let first = dir.join("report.txt");
        assert_eq!(unique_path(&dir, "report.txt"), first);
        std::fs::write(&first, b"x").unwrap();
        assert_eq!(unique_path(&dir, "report.txt"), dir.join("report (1).txt"));
        std::fs::write(dir.join("report (1).txt"), b"x").unwrap();
        assert_eq!(unique_path(&dir, "report.txt"), dir.join("report (2).txt"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn executable_candidates_are_detected() {
        let dir = std::env::temp_dir().join(format!(
            "manatee-test-exec-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();

        let script = dir.join("run.sh");
        std::fs::write(&script, b"#!/bin/sh\necho hi\n").unwrap();
        assert!(is_executable_candidate(&script));

        let binary = dir.join("prog.bin");
        std::fs::write(&binary, b"\x7fELF\x02\x01\x01").unwrap();
        assert!(is_executable_candidate(&binary));

        let text = dir.join("notes.txt");
        std::fs::write(&text, b"hello").unwrap();
        assert!(!is_executable_candidate(&text));

        let image = dir.join("pic.png");
        std::fs::write(&image, b"\x89PNG").unwrap();
        assert!(!is_executable_candidate(&image));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn path_title_and_display() {
        assert_eq!(path_title(Path::new("/home/user/Documents")), "Documents");
        assert_eq!(path_title(Path::new("/")), "File System");
    }
}
