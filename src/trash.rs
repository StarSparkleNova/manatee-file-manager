//! XDG Trash specification implementation (home trash).
//!
//! Layout:
//!   ~/.local/share/Trash/files/<name>
//!   ~/.local/share/Trash/info/<name>.trashinfo

use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use chrono::Local;
use percent_encoding::{percent_decode_str, utf8_percent_encode, AsciiSet, CONTROLS};

use crate::fs::{self as fsu, Entry, TrashMeta};

const PATH_SET: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'#')
    .add(b'%')
    .add(b'\'')
    .add(b'?')
    .add(b'`')
    .add(b'{')
    .add(b'}')
    .add(b'^')
    .add(b'\\')
    .add(b'|')
    .add(b'<')
    .add(b'>');

#[derive(Clone, Debug)]
pub struct TrashItem {
    pub stored: PathBuf,
    pub original: PathBuf,
    pub deleted: Option<chrono::DateTime<Local>>,
    pub info: PathBuf,
}

impl TrashItem {
    /// Display name of the trashed item.
    pub fn name(&self) -> String {
        self.original
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "?".to_string())
    }

    /// Metadata embedded in the directory entry.
    pub fn meta(&self) -> TrashMeta {
        TrashMeta {
            original: self.original.clone(),
            deleted: self.deleted,
            info: self.info.clone(),
            stored: self.stored.clone(),
        }
    }
}

/// Root of the home Trash (`~/.local/share/Trash`).
pub fn root() -> PathBuf {
    if let Some(dir) = std::env::var_os("MANATEE_TRASH_DIR") {
        return PathBuf::from(dir);
    }
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Trash")
}

/// Directory holding the trashed files.
pub fn files_dir() -> PathBuf {
    root().join("files")
}

/// Directory holding the `.trashinfo` metadata.
pub fn info_dir() -> PathBuf {
    root().join("info")
}

/// Create the Trash directories if needed.
pub fn ensure_dirs() -> io::Result<()> {
    for dir in [root(), files_dir(), info_dir()] {
        fs::create_dir_all(&dir)?;
        let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));
    }
    Ok(())
}

/// List trashed items whose stored file still exists, newest first.
pub fn list() -> Vec<TrashItem> {
    let mut items = Vec::new();
    let Ok(rd) = fs::read_dir(info_dir()) else {
        return items;
    };
    for item in rd.flatten() {
        let path = item.path();
        if path.extension().and_then(|e| e.to_str()) != Some("trashinfo") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let mut original = None;
        let mut deleted = None;
        for line in text.lines() {
            if let Some(value) = line.strip_prefix("Path=") {
                let decoded = percent_decode_str(value.trim())
                    .decode_utf8_lossy()
                    .into_owned();
                original = Some(PathBuf::from(decoded));
            } else if let Some(value) = line.strip_prefix("DeletionDate=") {
                deleted = chrono::NaiveDateTime::parse_from_str(value.trim(), "%Y-%m-%dT%H:%M:%S")
                    .ok()
                    .and_then(|naive| naive.and_local_timezone(Local).single());
            }
        }
        let Some(original) = original else { continue };
        let stored = files_dir().join(stem);
        if !fsu::path_exists(&stored) {
            continue;
        }
        items.push(TrashItem {
            stored,
            original,
            deleted,
            info: path,
        });
    }
    items.sort_by(|a, b| {
        b.deleted
            .cmp(&a.deleted)
            .then_with(|| a.name().cmp(&b.name()))
    });
    items
}

/// The Trash as directory entries (for the virtual `trash://` view).
pub fn list_entries() -> Vec<Entry> {
    let mut entries = Vec::new();
    for item in list() {
        let name = item.name();
        if let Some(mut entry) = Entry::from_path_named(&item.stored, name, Some(item.meta())) {
            if let Some(deleted) = item.deleted {
                entry.modified = Some(SystemTime::from(deleted));
            }
            entries.push(entry);
        }
    }
    entries
}

/// Number of listed Trash items (matches what the UI shows).
pub fn count() -> usize {
    // Only count entries whose stored file still exists, so the badge matches
    // what list() actually shows.
    fs::read_dir(info_dir())
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("trashinfo"))
                .filter(|e| {
                    let path = e.path();
                    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                    fsu::path_exists(&files_dir().join(stem))
                })
                .count()
        })
        .unwrap_or(0)
}

/// Move a path into the Trash, writing its `.trashinfo` record.
pub fn move_to_trash(path: &Path) -> io::Result<TrashItem> {
    let path = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    let _meta = fs::symlink_metadata(&path)?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "cannot trash this path"))?;

    let home = dirs::home_dir();
    let data = dirs::data_dir();
    if path == Path::new("/")
        || home.as_deref() == Some(path.as_path())
        || data.as_deref() == Some(path.as_path())
        || fsu::is_within(&path, &root())
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "refusing to move this location to the trash",
        ));
    }

    ensure_dirs()?;
    let stored = unique_trash_path(&name);
    let stored_name = stored
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or(name);
    let info = info_dir().join(format!("{stored_name}.trashinfo"));

    let encoded = utf8_percent_encode(&path.to_string_lossy(), PATH_SET).to_string();
    let date = Local::now().format("%Y-%m-%dT%H:%M:%S");
    let contents = format!("[Trash Info]\nPath={encoded}\nDeletionDate={date}\n");
    fs::write(&info, contents)?;

    let result = if fs::rename(&path, &stored).is_ok() {
        Ok(())
    } else {
        move_across(&path, &stored)
    };
    if let Err(err) = result {
        let _ = fs::remove_file(&info);
        return Err(err);
    }

    Ok(TrashItem {
        stored,
        original: path,
        deleted: Some(Local::now()),
        info,
    })
}

/// Pick a non-colliding name inside the Trash files directory.
fn unique_trash_path(name: &str) -> PathBuf {
    let first = files_dir().join(name);
    if !fsu::path_exists(&first) {
        return first;
    }
    for i in 1..10_000u32 {
        let candidate = files_dir().join(format!("{name}.{i}"));
        if !fsu::path_exists(&candidate) {
            return candidate;
        }
    }
    files_dir().join(format!("{name}.{}", std::process::id()))
}

/// Restore an item to its recorded original path.
pub fn restore(item: &TrashItem) -> io::Result<PathBuf> {
    // A .trashinfo file is just text; validate the recorded path before using
    // it so a tampered entry cannot redirect a restore somewhere unexpected.
    if !item.original.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "trash entry has a non-absolute original path",
        ));
    }
    let parent = item
        .original
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid original path"))?;
    if parent == Path::new("/") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "refusing to restore into the filesystem root",
        ));
    }
    fs::create_dir_all(parent)?;
    let dest = if fsu::path_exists(&item.original) {
        let name = item.name();
        fsu::unique_path(parent, &name)
    } else {
        item.original.clone()
    };
    if fs::rename(&item.stored, &dest).is_err() {
        move_across(&item.stored, &dest)?;
    }
    let _ = fs::remove_file(&item.info);
    Ok(dest)
}

/// Delete a trashed file and its metadata for good.
pub fn delete_permanently(item: &TrashItem) -> io::Result<()> {
    fsu::remove_path(&item.stored)?;
    let _ = fs::remove_file(&item.info);
    Ok(())
}

#[allow(dead_code)]
/// Delete every item in the Trash.
#[allow(dead_code)]
pub fn empty() -> io::Result<()> {
    let mut first_error = None;
    for dir in [files_dir(), info_dir()] {
        let Ok(rd) = fs::read_dir(dir) else { continue };
        for entry in rd.flatten() {
            if let Err(err) = fsu::remove_path(&entry.path()) {
                if first_error.is_none() {
                    first_error = Some(err);
                }
            }
        }
    }
    match first_error {
        Some(err) => Err(err),
        None => Ok(()),
    }
}

/// Copy then remove, for moves across filesystems.
fn move_across(src: &Path, dst: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(src)?;
    if meta.file_type().is_symlink() {
        let target = fs::read_link(src)?;
        std::os::unix::fs::symlink(target, dst)?;
        fs::remove_file(src)?;
        return Ok(());
    }
    if meta.is_dir() {
        fs::create_dir(dst)?;
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            let child_dst = dst.join(entry.file_name());
            move_across(&entry.path(), &child_dst)?;
        }
        let _ = fs::set_permissions(dst, fs::Permissions::from_mode(meta.permissions().mode()));
        fs::remove_dir(src)?;
    } else {
        fs::copy(src, dst)?;
        let _ = fs::set_permissions(dst, fs::Permissions::from_mode(meta.permissions().mode()));
        fs::remove_file(src)?;
    }
    Ok(())
}
