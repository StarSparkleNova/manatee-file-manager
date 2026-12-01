//! Background file operations with progress, cancellation and undo records.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use crate::fs as fsu;
use crate::trash::{self, TrashItem};
use crate::undo::UndoEntry;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictPolicy {
    Replace,
    Skip,
    KeepBoth,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArchiveFormat {
    TarGz,
    TarXz,
    Zip,
}

impl ArchiveFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::TarGz => ".tar.gz",
            Self::TarXz => ".tar.xz",
            Self::Zip => ".zip",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::TarGz => "Tar archive (gzip)",
            Self::TarXz => "Tar archive (xz)",
            Self::Zip => "ZIP archive",
        }
    }
}

// ---------------------------------------------------------------------------
// Job state
// ---------------------------------------------------------------------------

pub struct JobShared {
    pub title: String,
    pub detail: String,
    pub done_bytes: u64,
    pub total_bytes: u64,
    pub done_items: u64,
    pub total_items: u64,
    pub finished: bool,
    pub was_cancelled: bool,
    pub error: Option<String>,
    pub cancel: AtomicBool,
    pub undo: Option<UndoEntry>,
    pub result_text: Option<String>,
    pub result_bytes: Option<u64>,
    pub result_paths: Vec<PathBuf>,
    /// True when the job changes the file system (so views must refresh).
    pub mutates: bool,
}

impl JobShared {
    fn new(title: &str) -> Arc<Mutex<Self>> {
        Arc::new(Mutex::new(Self {
            title: title.to_string(),
            detail: String::new(),
            done_bytes: 0,
            total_bytes: 0,
            done_items: 0,
            total_items: 0,
            finished: false,
            was_cancelled: false,
            error: None,
            cancel: AtomicBool::new(false),
            undo: None,
            result_text: None,
            result_bytes: None,
            result_paths: Vec::new(),
            mutates: false,
        }))
    }

    /// Progress in 0.0-1.0 (bytes if known, else items).
    pub fn fraction(&self) -> f32 {
        if self.total_bytes > 0 {
            (self.done_bytes as f32 / self.total_bytes as f32).clamp(0.0, 1.0)
        } else if self.total_items > 0 {
            (self.done_items as f32 / self.total_items as f32).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// Ask the worker to stop at the next checkpoint.
    pub fn request_cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

pub struct Job {
    pub shared: Arc<Mutex<JobShared>>,
    notified: bool,
}

pub struct FinishedJob {
    pub title: String,
    pub error: Option<String>,
    pub was_cancelled: bool,
    pub undo: Option<UndoEntry>,
    pub result_text: Option<String>,
    pub result_paths: Vec<PathBuf>,
    pub mutates: bool,
}

#[derive(Default)]
pub struct Ops {
    pub jobs: Vec<Job>,
    pub refresh: u64,
}

impl Ops {
    /// Number of jobs not yet finished.
    pub fn running(&self) -> usize {
        self.jobs
            .iter()
            .filter(|j| !j.shared.lock().map(|s| s.finished).unwrap_or(true))
            .count()
    }

    /// Collect finished jobs (and apply their undo entries).
    pub fn poll(&mut self) -> Vec<FinishedJob> {
        let mut finished = Vec::new();
        for job in &mut self.jobs {
            let mut shared = match job.shared.lock() {
                Ok(s) => s,
                Err(_) => continue,
            };
            if shared.finished && !job.notified {
                job.notified = true;
                finished.push(FinishedJob {
                    title: shared.title.clone(),
                    error: shared.error.clone(),
                    was_cancelled: shared.was_cancelled,
                    undo: shared.undo.take(),
                    result_text: shared.result_text.clone(),
                    result_paths: shared.result_paths.clone(),
                    mutates: shared.mutates,
                });
            }
        }
        if !finished.is_empty() {
            self.refresh = self.refresh.wrapping_add(1);
        }
        self.jobs.retain(|j| !j.notified);
        finished
    }

    fn spawn<F>(&mut self, title: &str, work: F)
    where
        F: FnOnce(Arc<Mutex<JobShared>>) + Send + 'static,
    {
        let shared = JobShared::new(title);
        if matches!(
            title,
            "Copying"
                | "Moving"
                | "Deleting"
                | "Moving to Trash"
                | "Restoring from Trash"
                | "Deleting from Trash"
                | "Emptying Trash"
                | "Compressing"
                | "Extracting"
        ) {
            if let Ok(mut state) = shared.lock() {
                state.mutates = true;
            }
        }
        self.spawn_with(shared, work);
    }

    fn spawn_with<F>(&mut self, shared: Arc<Mutex<JobShared>>, work: F)
    where
        F: FnOnce(Arc<Mutex<JobShared>>) + Send + 'static,
    {
        let thread_shared = shared.clone();
        let spawned = thread::Builder::new()
            .name("manatee-op".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    work(thread_shared.clone());
                }));
                if let Ok(mut state) = thread_shared.lock() {
                    if result.is_err() && state.error.is_none() {
                        state.error = Some("The operation failed unexpectedly.".to_string());
                    }
                    if state.cancel.load(Ordering::Relaxed) {
                        state.was_cancelled = true;
                    }
                    state.finished = true;
                }
            });
        if spawned.is_err() {
            if let Ok(mut state) = shared.lock() {
                state.error = Some("Could not start the operation.".to_string());
                state.finished = true;
            }
        }
        self.jobs.push(Job {
            shared,
            notified: false,
        });
    }

    /// Copy or move `sources` into `dest`, resolving conflicts with `policy`.
    // ---------------------------------------------------------------------------
    // Public operations
    // ---------------------------------------------------------------------------

    pub fn copy(
        &mut self,
        sources: Vec<PathBuf>,
        dest: PathBuf,
        cut: bool,
        policy: ConflictPolicy,
    ) {
        let title = if cut { "Moving" } else { "Copying" };
        self.spawn(title, move |shared| {
            run_copy(sources, dest, cut, policy, shared);
        });
    }

    /// Move paths to the Trash.
    pub fn trash(&mut self, paths: Vec<PathBuf>) {
        self.spawn("Moving to Trash", move |shared| {
            let total = paths.len() as u64;
            set_totals(&shared, total, 0);
            let mut items = Vec::new();
            let mut errors = Vec::new();
            for path in paths {
                if cancelled(&shared) {
                    break;
                }
                set_detail(&shared, &path);
                match trash::move_to_trash(&path) {
                    Ok(item) => items.push(item),
                    Err(err) => errors.push(format!("{}: {}", path.display(), err)),
                }
                bump_items(&shared, 1);
            }
            if !items.is_empty() {
                set_undo(&shared, UndoEntry::Trash { items });
            }
            finish_with_errors(&shared, errors);
        });
    }

    /// Permanently delete paths.
    pub fn delete(&mut self, paths: Vec<PathBuf>) {
        self.spawn("Deleting", move |shared| {
            let total = paths.len() as u64;
            set_totals(&shared, total, 0);
            let mut errors = Vec::new();
            for path in paths {
                if cancelled(&shared) {
                    break;
                }
                set_detail(&shared, &path);
                if let Err(err) = fsu::remove_path(&path) {
                    errors.push(format!("{}: {}", path.display(), err));
                }
                bump_items(&shared, 1);
            }
            finish_with_errors(&shared, errors);
        });
    }

    /// Restore Trash items to their original locations.
    pub fn restore(&mut self, items: Vec<TrashItem>) {
        self.spawn("Restoring from Trash", move |shared| {
            let total = items.len() as u64;
            set_totals(&shared, total, 0);
            let mut errors = Vec::new();
            for item in items {
                if cancelled(&shared) {
                    break;
                }
                set_detail(&shared, &item.original);
                if let Err(err) = trash::restore(&item) {
                    errors.push(format!("{}: {}", item.name(), err));
                }
                bump_items(&shared, 1);
            }
            finish_with_errors(&shared, errors);
        });
    }

    /// Permanently delete specific Trash items.
    pub fn delete_trash_items(&mut self, items: Vec<TrashItem>) {
        self.spawn("Deleting from Trash", move |shared| {
            let total = items.len() as u64;
            set_totals(&shared, total, 0);
            let mut errors = Vec::new();
            for item in items {
                if cancelled(&shared) {
                    break;
                }
                set_detail(&shared, &item.stored);
                if let Err(err) = trash::delete_permanently(&item) {
                    errors.push(format!("{}: {}", item.name(), err));
                }
                bump_items(&shared, 1);
            }
            finish_with_errors(&shared, errors);
        });
    }

    /// Empty the Trash.
    pub fn empty_trash(&mut self) {
        self.spawn("Emptying Trash", move |shared| {
            let items = trash::list();
            set_totals(&shared, items.len() as u64, 0);
            let mut errors = Vec::new();
            for item in items {
                if cancelled(&shared) {
                    break;
                }
                set_detail(&shared, &item.stored);
                if let Err(err) = trash::delete_permanently(&item) {
                    errors.push(format!("{}: {}", item.name(), err));
                }
                bump_items(&shared, 1);
            }
            finish_with_errors(&shared, errors);
        });
    }

    /// Compute a folder's size recursively; returns a handle to poll.
    pub fn dir_size(&mut self, path: PathBuf) -> Arc<Mutex<JobShared>> {
        let handle = JobShared::new("Calculating folder size");
        self.spawn_with(handle.clone(), move |shared| {
            let mut bytes = 0u64;
            let mut count = 0u64;
            for item in walkdir::WalkDir::new(&path).follow_links(false) {
                if cancelled(&shared) {
                    break;
                }
                let Ok(item) = item else { continue };
                if item.depth() == 0 {
                    continue;
                }
                if let Ok(meta) = item.metadata() {
                    if meta.is_file() {
                        bytes += meta.len();
                    }
                }
                count += 1;
                if count % 64 == 0 {
                    let mut state = lock(&shared);
                    state.done_items = count;
                    state.detail = item.path().to_string_lossy().into_owned();
                }
            }
            if !cancelled(&shared) {
                let mut state = lock(&shared);
                state.result_bytes = Some(bytes);
                state.result_text = Some(format!("{} ({} items)", fsu::format_size(bytes), count));
            }
        });
        handle
    }

    pub fn checksum(&mut self, path: PathBuf, algorithm: &'static str) -> Arc<Mutex<JobShared>> {
        let handle = JobShared::new("Calculating checksum");
        self.spawn_with(handle.clone(), move |shared| {
            let program = if algorithm == "MD5" {
                "md5sum"
            } else {
                "sha256sum"
            };
            set_detail(&shared, &path);
            let output = Command::new(program)
                .arg(&path)
                .stdin(Stdio::null())
                .output();
            match output {
                Ok(output) if output.status.success() => {
                    let text = String::from_utf8_lossy(&output.stdout);
                    let hash = text.split_whitespace().next().unwrap_or("").to_string();
                    let mut state = lock(&shared);
                    state.result_text = Some(format!("{algorithm}: {hash}"));
                }
                Ok(output) => {
                    let mut state = lock(&shared);
                    state.error = Some(String::from_utf8_lossy(&output.stderr).trim().to_string());
                }
                Err(err) => {
                    let mut state = lock(&shared);
                    state.error = Some(err.to_string());
                }
            }
        });
        handle
    }

    /// Create an archive from `paths` in `dest_dir`.
    pub fn compress(
        &mut self,
        paths: Vec<PathBuf>,
        dest_dir: PathBuf,
        name: String,
        format: ArchiveFormat,
    ) {
        self.spawn("Compressing", move |shared| {
            set_detail(&shared, &dest_dir);
            let base = if name.trim().is_empty() {
                "Archive".to_string()
            } else {
                name.trim().to_string()
            };
            let file_name = if base.ends_with(format.extension()) {
                base
            } else {
                format!("{base}{}", format.extension())
            };
            let archive = fsu::unique_path(&dest_dir, &file_name);
            let common = common_ancestor(&paths).unwrap_or_else(|| dest_dir.clone());
            let relatives: Vec<PathBuf> = paths
                .iter()
                .map(|p| p.strip_prefix(&common).unwrap_or(p).to_path_buf())
                .collect();

            let result = match format {
                ArchiveFormat::Zip => {
                    let mut cmd = Command::new("zip");
                    cmd.arg("-r")
                        .arg(&archive)
                        .args(&relatives)
                        .current_dir(&common);
                    run_status(cmd)
                }
                ArchiveFormat::TarGz | ArchiveFormat::TarXz => {
                    let mut cmd = Command::new("tar");
                    cmd.arg("-c");
                    if format == ArchiveFormat::TarGz {
                        cmd.arg("-z");
                    } else {
                        cmd.arg("-J");
                    }
                    cmd.arg("-f")
                        .arg(&archive)
                        .arg("-C")
                        .arg(&common)
                        .args(&relatives);
                    run_status(cmd)
                }
            };

            match result {
                Ok(()) => {
                    let mut state = lock(&shared);
                    state.result_text = Some(format!("Created {}", archive.display()));
                    state.result_paths = vec![archive.clone()];
                    state.undo = Some(UndoEntry::Create {
                        paths: vec![archive],
                        what: "archive",
                    });
                }
                Err(err) => {
                    let mut state = lock(&shared);
                    state.error = Some(err);
                    let _ = fsu::remove_path(&archive);
                }
            }
        });
    }

    /// Reject archives that contain absolute paths or `..` members (zip-slip).
    fn check_archive_members(archive: &Path) -> Result<(), String> {
        let lower = archive
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let output = if lower.ends_with(".zip") {
            Command::new("unzip").arg("-Z1").arg(archive).output()
        } else if lower.ends_with(".7z") || lower.ends_with(".rar") {
            Command::new("7z").arg("l").arg("-ba").arg(archive).output()
        } else {
            Command::new("tar").arg("-tf").arg(archive).output()
        };
        let output = match output {
            Ok(output) => output,
            Err(err) => return Err(format!("could not list archive: {err}")),
        };
        if !output.status.success() {
            return Err("could not read the archive contents".to_string());
        }
        for line in String::from_utf8_lossy(&output.stdout).lines() {
            let name = line.trim();
            if name.is_empty() {
                continue;
            }
            let path = Path::new(name);
            let unsafe_member = path.is_absolute()
                || name.starts_with('/')
                || path
                    .components()
                    .any(|c| matches!(c, std::path::Component::ParentDir));
            if unsafe_member {
                return Err(format!("unsafe archive member: {name}"));
            }
        }
        Ok(())
    }

    /// Extract an archive into the given destination directory.
    /// Extract an archive into the given destination directory.
    pub fn extract(&mut self, archive: PathBuf, dest: PathBuf) {
        self.spawn("Extracting", move |shared| {
            set_detail(&shared, &archive);
            if let Err(err) = Self::check_archive_members(&archive) {
                let mut state = lock(&shared);
                state.error = Some(err);
                return;
            }
            let lower = archive
                .file_name()
                .map(|n| n.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            let mut cmd = if lower.ends_with(".zip") {
                let mut cmd = Command::new("unzip");
                cmd.arg("-o").arg(&archive).arg("-d").arg(&dest);
                cmd
            } else if lower.ends_with(".7z") || lower.ends_with(".rar") {
                let mut cmd = Command::new("7z");
                cmd.arg("x")
                    .arg("-y")
                    .arg(format!("-o{}", dest.display()))
                    .arg(&archive);
                cmd
            } else if lower.ends_with(".tar")
                || lower.ends_with(".tar.gz")
                || lower.ends_with(".tgz")
                || lower.ends_with(".tar.xz")
                || lower.ends_with(".txz")
                || lower.ends_with(".tar.bz2")
                || lower.ends_with(".tar.zst")
            {
                let mut cmd = Command::new("tar");
                cmd.arg("-xf").arg(&archive).arg("-C").arg(&dest);
                cmd
            } else {
                let mut cmd = Command::new("7z");
                cmd.arg("x")
                    .arg("-y")
                    .arg(format!("-o{}", dest.display()))
                    .arg(&archive);
                cmd
            };
            cmd.stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::piped());
            match cmd.output() {
                Ok(output) if output.status.success() => {
                    let mut state = lock(&shared);
                    state.result_text = Some(format!(
                        "Extracted {}",
                        archive
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default()
                    ));
                }
                Ok(output) => {
                    let mut state = lock(&shared);
                    state.error = Some(String::from_utf8_lossy(&output.stderr).trim().to_string());
                }
                Err(err) => {
                    let mut state = lock(&shared);
                    state.error = Some(err.to_string());
                }
            }
        });
    }

    /// Extract an archive into a freshly created folder named after it
    /// (what most file managers do for "Extract Here" on an archive).
    /// Extract an archive into a new folder named after it.
    pub fn extract_new_folder(&mut self, archive: PathBuf, dest: PathBuf) {
        self.spawn("Extracting", move |shared| {
            let folder = fsu::unique_path(&dest, &fsu::archive_stem(&archive));
            if let Err(err) = std::fs::create_dir_all(&folder) {
                let mut state = lock(&shared);
                state.error = Some(format!("Could not create {}: {err}", folder.display()));
                return;
            }
            set_detail(&shared, &archive);
            if let Err(err) = Self::check_archive_members(&archive) {
                let mut state = lock(&shared);
                state.error = Some(err);
                return;
            }
            let lower = archive
                .file_name()
                .map(|n| n.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            let mut cmd = if lower.ends_with(".zip") {
                let mut cmd = Command::new("unzip");
                cmd.arg("-o").arg(&archive).arg("-d").arg(&folder);
                cmd
            } else if lower.ends_with(".7z") || lower.ends_with(".rar") {
                let mut cmd = Command::new("7z");
                cmd.arg("x")
                    .arg("-y")
                    .arg(format!("-o{}", folder.display()))
                    .arg(&archive);
                cmd
            } else if lower.ends_with(".tar")
                || lower.ends_with(".tar.gz")
                || lower.ends_with(".tgz")
                || lower.ends_with(".tar.xz")
                || lower.ends_with(".txz")
                || lower.ends_with(".tar.bz2")
                || lower.ends_with(".tar.zst")
            {
                let mut cmd = Command::new("tar");
                cmd.arg("-xf").arg(&archive).arg("-C").arg(&folder);
                cmd
            } else {
                let mut cmd = Command::new("7z");
                cmd.arg("x")
                    .arg("-y")
                    .arg(format!("-o{}", folder.display()))
                    .arg(&archive);
                cmd
            };
            cmd.stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::piped());
            match cmd.output() {
                Ok(output) if output.status.success() => {
                    let mut state = lock(&shared);
                    state.result_text = Some(format!(
                        "Extracted {} to {}",
                        archive
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default(),
                        folder.display()
                    ));
                    state.result_paths = vec![folder];
                }
                Ok(output) => {
                    let mut state = lock(&shared);
                    state.error = Some(String::from_utf8_lossy(&output.stderr).trim().to_string());
                }
                Err(err) => {
                    let mut state = lock(&shared);
                    state.error = Some(err.to_string());
                }
            }
        });
    }

    /// Mount a remote URI with `gio`.
    pub fn mount(&mut self, uri: String) {
        self.spawn("Connecting", move |shared| {
            set_detail(&shared, &PathBuf::from(&uri));
            let output = Command::new("gio")
                .args(["mount", &uri])
                .stdin(Stdio::null())
                .output();
            match output {
                Ok(output) if output.status.success() => {
                    let mut state = lock(&shared);
                    state.result_text = Some(format!("Connected to {uri}"));
                }
                Ok(output) => {
                    let mut state = lock(&shared);
                    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                    state.error = Some(if stderr.is_empty() {
                        format!("Could not connect to {uri}")
                    } else {
                        stderr
                    });
                }
                Err(err) => {
                    let mut state = lock(&shared);
                    state.error = Some(err.to_string());
                }
            }
        });
    }
}

// ---------------------------------------------------------------------------
// Workers and helpers
// ---------------------------------------------------------------------------

/// Worker for copy/move, including conflict resolution and undo records.
fn run_copy(
    sources: Vec<PathBuf>,
    dest: PathBuf,
    cut: bool,
    policy: ConflictPolicy,
    shared: Arc<Mutex<JobShared>>,
) {
    if !dest.is_dir() {
        let mut state = lock(&shared);
        state.error = Some(format!("{} is not a folder", dest.display()));
        return;
    }

    let mut total_items = 0u64;
    let mut total_bytes = 0u64;
    for src in &sources {
        let (items, bytes) = dir_stats(src, &shared);
        total_items += items;
        total_bytes += bytes;
    }
    set_totals(&shared, total_items, total_bytes);

    let mut errors = Vec::new();
    let mut created = Vec::new();
    let mut moved = Vec::new();

    for src in &sources {
        if cancelled(&shared) {
            break;
        }
        let Some(name_os) = src.file_name() else {
            errors.push(format!("{}: invalid name", src.display()));
            continue;
        };
        let name = name_os.to_string_lossy().into_owned();
        let mut target = dest.join(name_os);
        let existed = fsu::path_exists(&target);

        // Resolve any name clash up front according to the chosen policy.
        match policy {
            ConflictPolicy::Skip if existed => {
                let (items, bytes) = dir_stats(src, &shared);
                bump_bytes(&shared, bytes);
                bump_items(&shared, items);
                continue;
            }
            ConflictPolicy::Replace if existed => {
                if let Err(err) = fsu::remove_path(&target) {
                    errors.push(format!("{}: {}", target.display(), err));
                    continue;
                }
            }
            ConflictPolicy::KeepBoth if existed => {
                target = fsu::unique_path(&dest, &name);
            }
            _ => {}
        }

        set_detail(&shared, src);
        let target_existed = fsu::path_exists(&target);

        // Moving is a rename (fast, same filesystem); copying walks the tree.
        if cut {
            let (items, bytes) = dir_stats(src, &shared);
            match fs::rename(src, &target) {
                Ok(()) => {
                    moved.push((src.clone(), target.clone()));
                    bump_bytes(&shared, bytes);
                    bump_items(&shared, items);
                    continue;
                }
                Err(_) => {
                    // Cross-device or permission issue: fall through to copy+delete.
                }
            }
        }

        match copy_tree(src, &target, policy, &shared) {
            Ok(()) => {
                if !target_existed {
                    created.push(target.clone());
                }
                if cut {
                    match fsu::remove_path(src) {
                        Ok(()) => moved.push((src.clone(), target.clone())),
                        Err(err) => {
                            errors.push(format!("{}: {}", src.display(), err));
                        }
                    }
                }
            }
            Err(err) => {
                if err.kind() == io::ErrorKind::Interrupted {
                    if !target_existed {
                        let _ = fsu::remove_path(&target);
                    }
                    break;
                }
                errors.push(format!("{}: {}", src.display(), err));
                if !target_existed {
                    let _ = fsu::remove_path(&target);
                }
            }
        }
    }

    if cut {
        if !moved.is_empty() {
            set_undo(&shared, UndoEntry::Move { pairs: moved });
        }
    } else if !created.is_empty() {
        set_undo(&shared, UndoEntry::Copy { created });
    }

    finish_with_errors(&shared, errors);
}

/// Recursively copy a directory, updating progress and collecting created paths.
fn copy_tree(
    src: &Path,
    dst: &Path,
    policy: ConflictPolicy,
    shared: &Arc<Mutex<JobShared>>,
) -> io::Result<()> {
    if cancelled(shared) {
        return Err(io::Error::new(io::ErrorKind::Interrupted, "Cancelled"));
    }
    let meta = fs::symlink_metadata(src)?;
    let mut dst_buf = dst.to_path_buf();

    if fsu::path_exists(&dst_buf) {
        match policy {
            ConflictPolicy::Skip => {
                let (items, bytes) = dir_stats(src, shared);
                bump_bytes(shared, bytes);
                bump_items(shared, items);
                return Ok(());
            }
            ConflictPolicy::KeepBoth => {
                if let (Some(parent), Some(name)) = (dst.parent(), dst.file_name()) {
                    dst_buf = fsu::unique_path(parent, &name.to_string_lossy());
                }
            }
            ConflictPolicy::Replace => {
                let dst_is_dir = fs::metadata(&dst_buf).map(|m| m.is_dir()).unwrap_or(false);
                let src_is_dir = meta.is_dir();
                if !(src_is_dir && dst_is_dir) {
                    fsu::remove_path(&dst_buf)?;
                }
            }
        }
    }

    if meta.file_type().is_symlink() {
        let target = fs::read_link(src)?;
        symlink(target, &dst_buf)?;
        bump_items(shared, 1);
        return Ok(());
    }

    if meta.is_dir() {
        if !fsu::path_exists(&dst_buf) {
            fs::create_dir(&dst_buf)?;
        }
        for child in fs::read_dir(src)? {
            if cancelled(shared) {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "Cancelled"));
            }
            let child = child?;
            let child_dst = dst_buf.join(child.file_name());
            copy_tree(&child.path(), &child_dst, policy, shared)?;
        }
        let _ = fs::set_permissions(
            &dst_buf,
            fs::Permissions::from_mode(meta.permissions().mode()),
        );
        let _ = fsu::copy_times(src, &dst_buf, false);
        bump_items(shared, 1);
        return Ok(());
    }

    let mut input = File::open(src)?;
    let mut output = File::create(&dst_buf)?;
    let mut buffer = vec![0u8; 256 * 1024];
    loop {
        if cancelled(shared) {
            drop(output);
            let _ = fs::remove_file(&dst_buf);
            return Err(io::Error::new(io::ErrorKind::Interrupted, "Cancelled"));
        }
        let n = input.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        output.write_all(&buffer[..n])?;
        bump_bytes(shared, n as u64);
    }
    drop(output);
    let _ = fs::set_permissions(
        &dst_buf,
        fs::Permissions::from_mode(meta.permissions().mode()),
    );
    let _ = fsu::copy_times(src, &dst_buf, false);
    bump_items(shared, 1);
    Ok(())
}

/// Sum size and item count under `path`, reporting progress.
fn dir_stats(path: &Path, shared: &Arc<Mutex<JobShared>>) -> (u64, u64) {
    let mut items = 0u64;
    let mut bytes = 0u64;
    for item in walkdir::WalkDir::new(path).follow_links(false) {
        if cancelled(shared) {
            break;
        }
        let Ok(item) = item else { continue };
        items += 1;
        if let Ok(meta) = item.metadata() {
            if meta.is_file() {
                bytes += meta.len();
            }
        }
    }
    (items, bytes)
}

/// Deepest directory containing every path (used as the archive root).
fn common_ancestor(paths: &[PathBuf]) -> Option<PathBuf> {
    let mut iter = paths.iter();
    let first = iter.next()?;
    let mut common = first.parent()?.to_path_buf();
    for path in iter {
        let parent = path.parent()?;
        while !parent.starts_with(&common) {
            if !common.pop() {
                return Some(PathBuf::from("/"));
            }
        }
    }
    Some(common)
}

/// Run an external command to completion, capturing stderr on failure.
fn run_status(mut cmd: Command) -> Result<(), String> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    match cmd.output() {
        Ok(output) if output.status.success() => Ok(()),
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            Err(if stderr.is_empty() {
                "Command failed".to_string()
            } else {
                stderr
            })
        }
        Err(err) => Err(err.to_string()),
    }
}

/// Lock shared state, recovering from poisoning.
fn lock(shared: &Arc<Mutex<JobShared>>) -> std::sync::MutexGuard<'_, JobShared> {
    shared
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn cancelled(shared: &Arc<Mutex<JobShared>>) -> bool {
    shared
        .lock()
        .map(|s| s.cancel.load(Ordering::Relaxed))
        .unwrap_or(false)
}

fn set_totals(shared: &Arc<Mutex<JobShared>>, items: u64, bytes: u64) {
    let mut state = lock(shared);
    state.total_items = items;
    state.total_bytes = bytes;
}

fn set_detail(shared: &Arc<Mutex<JobShared>>, path: &Path) {
    let mut state = lock(shared);
    state.detail = path.to_string_lossy().into_owned();
}

fn bump_items(shared: &Arc<Mutex<JobShared>>, n: u64) {
    let mut state = lock(shared);
    state.done_items = state.done_items.saturating_add(n);
}

fn bump_bytes(shared: &Arc<Mutex<JobShared>>, n: u64) {
    let mut state = lock(shared);
    state.done_bytes = state.done_bytes.saturating_add(n);
}

fn set_undo(shared: &Arc<Mutex<JobShared>>, undo: UndoEntry) {
    let mut state = lock(shared);
    state.undo = Some(undo);
}

fn finish_with_errors(shared: &Arc<Mutex<JobShared>>, errors: Vec<String>) {
    if !errors.is_empty() {
        let mut state = lock(shared);
        state.error = Some(errors.join("\n"));
    }
}

/// Move a path back for undo. Returns an error string when it cannot be restored.
pub fn undo_move(from: &Path, to: &Path) -> Result<(), String> {
    if !fsu::path_exists(from) {
        return Err(format!("{} no longer exists", from.display()));
    }
    if fsu::path_exists(to) {
        return Err(format!("{} already exists", to.display()));
    }
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::rename(from, to).map_err(|e| e.to_string())
}
