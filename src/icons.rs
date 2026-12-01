//! Icon-theme loading (SVG) and asynchronous thumbnails.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::SystemTime;

use eframe::egui::{self, Color32, ColorImage, TextureHandle, TextureOptions};

use crate::fs::Entry;

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
struct IconKey {
    name: String,
    px: u32,
    tint: Option<u32>,
}

/// Cache of rendered SVG icons and asynchronous thumbnails.
pub struct IconCache {
    index: HashMap<String, PathBuf>,
    textures: HashMap<IconKey, TextureHandle>,
    dark: bool,
    pub thumbs: Thumbnails,
}

impl IconCache {
    /// Build the cache for the given colour scheme.
    pub fn new(_ctx: &egui::Context, dark: bool) -> Self {
        Self {
            index: build_index(dark),
            textures: HashMap::new(),
            dark,
            thumbs: Thumbnails::new(),
        }
    }

    /// Switch light/dark icon sets, clearing cached textures.
    pub fn set_theme(&mut self, dark: bool) {
        if self.dark != dark {
            self.dark = dark;
            self.index = build_index(dark);
            self.textures.clear();
        }
    }

    /// Get (or render) a themed icon at `size` logical points.
    pub fn icon(
        &mut self,
        ctx: &egui::Context,
        name: &str,
        size: f32,
        tint: Option<Color32>,
    ) -> Option<TextureHandle> {
        let logical = size.max(8.0);
        let px = ((logical * 2.0).round() as u32).clamp(16, 1024);
        let tint_key = tint.map(|c| c.to_array()).map(|a| u32::from_le_bytes(a));
        let key = IconKey {
            name: name.to_string(),
            px,
            tint: tint_key,
        };
        if let Some(texture) = self.textures.get(&key) {
            return Some(texture.clone());
        }

        let path = self.lookup(name)?;
        let data = fs::read(&path).ok()?;
        let mut options = usvg::Options::default();
        options.resources_dir = path.parent().map(|p| p.to_path_buf());
        let tree = usvg::Tree::from_data(&data, &options).ok()?;
        let tree_size = tree.size();
        let scale = px as f32 / tree_size.width().max(tree_size.height()).max(1.0);
        let mut pixmap = tiny_skia::Pixmap::new(px, px)?;
        let tx = (px as f32 - tree_size.width() * scale) / 2.0;
        let ty = (px as f32 - tree_size.height() * scale) / 2.0;
        let transform = tiny_skia::Transform::from_translate(tx, ty).pre_scale(scale, scale);
        resvg::render(&tree, transform, &mut pixmap.as_mut());

        let mut rgba = pixmap.take();
        if let Some(tint) = tint {
            let [tr, tg, tb, _] = tint.to_array();
            for pixel in rgba.chunks_exact_mut(4) {
                let a = pixel[3] as u32;
                pixel[0] = ((tr as u32 * a) / 255) as u8;
                pixel[1] = ((tg as u32 * a) / 255) as u8;
                pixel[2] = ((tb as u32 * a) / 255) as u8;
            }
        }
        let image = ColorImage::from_rgba_premultiplied([px as usize, px as usize], &rgba);
        let texture = ctx.load_texture(
            format!("icon:{}:{}:{:?}", name, px, tint_key),
            image,
            TextureOptions::LINEAR,
        );
        if self.textures.len() > 1600 {
            self.textures.clear();
        }
        self.textures.insert(key, texture.clone());
        Some(texture)
    }

    /// Icon for a file/folder entry, honouring type and symlinks.
    pub fn file_icon(
        &mut self,
        ctx: &egui::Context,
        entry: &Entry,
        size: f32,
        tint: Option<Color32>,
    ) -> Option<TextureHandle> {
        self.icon(ctx, &entry.icon, size, tint)
    }

    fn lookup(&self, name: &str) -> Option<PathBuf> {
        let candidates = fallback_names(name);
        for candidate in candidates {
            if let Some(path) = self.index.get(&candidate) {
                return Some(path.clone());
            }
        }
        None
    }
}

fn fallback_names(name: &str) -> Vec<String> {
    let mut names = vec![name.to_string()];
    if let Some(base) = name.strip_suffix("-symbolic") {
        names.push(base.to_string());
    }
    let generic = if name.starts_with("folder") {
        Some("folder")
    } else if name.starts_with("image-") {
        Some("image-x-generic")
    } else if name.starts_with("video-") {
        Some("video-x-generic")
    } else if name.starts_with("audio-") {
        Some("audio-x-generic")
    } else if name.starts_with("text-") {
        Some("text-x-generic")
    } else if name.starts_with("application-") {
        Some("application-octet-stream")
    } else if name.starts_with("drive-") || name.starts_with("media-") {
        Some("drive-harddisk")
    } else if name.starts_with("network-") {
        Some("network-workgroup")
    } else if name.starts_with("emblem-") {
        Some("emblem-symbolic-link")
    } else {
        None
    };
    if let Some(generic) = generic {
        names.push(generic.to_string());
    }
    names.push("application-octet-stream".to_string());
    names.push("text-x-generic".to_string());
    names
}

/// Scan icon themes and pick the best file for each icon name.
fn build_index(dark: bool) -> HashMap<String, PathBuf> {
    let mut roots = Vec::new();
    if dark {
        roots.push(PathBuf::from("/usr/share/icons/breeze-dark"));
        roots.push(PathBuf::from("/usr/share/icons/breeze"));
    } else {
        roots.push(PathBuf::from("/usr/share/icons/breeze"));
        roots.push(PathBuf::from("/usr/share/icons/breeze-dark"));
    }
    roots.push(PathBuf::from("/usr/share/icons/hicolor"));
    if let Some(data) = dirs::data_dir() {
        roots.push(data.join("icons/hicolor"));
    }
    if let Some(home) = dirs::home_dir() {
        roots.push(home.join(".icons"));
    }

    let mut best: HashMap<String, (i32, PathBuf)> = HashMap::new();
    for (theme_rank, root) in roots.iter().enumerate() {
        if !root.is_dir() {
            continue;
        }
        scan_dir(root, 0, theme_rank as i32, &mut best);
    }
    best.into_iter().map(|(k, (_, v))| (k, v)).collect()
}

fn scan_dir(dir: &Path, depth: usize, theme_rank: i32, best: &mut HashMap<String, (i32, PathBuf)>) {
    if depth > 3 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    for item in rd.flatten() {
        let path = item.path();
        if path.is_dir() {
            scan_dir(&path, depth + 1, theme_rank, best);
            continue;
        }
        if path.extension().and_then(|e| e.to_str()) != Some("svg") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if stem.ends_with("-rtl") {
            continue;
        }
        let size = path
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .and_then(|n| n.split('x').next())
            .and_then(|n| n.parse::<u32>().ok())
            .unwrap_or(0);
        let size_score = match size {
            64 => 60,
            48 => 50,
            32 => 40,
            24 => 30,
            22 => 25,
            16 => 20,
            n => n.min(60) as i32,
        };
        let score = theme_rank * 1000 + (100 - size_score);
        // Lower score is better. Prefer the earlier theme root and larger icons.
        let candidate = (theme_rank * 1000) - size_score;
        let _ = score;
        match best.get(stem) {
            Some((existing, _)) if *existing <= candidate => {}
            _ => {
                best.insert(stem.to_string(), (candidate, path));
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Thumbnails
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
struct ThumbKey {
    path: PathBuf,
    size: u32,
}

struct ThumbRequest {
    key: ThumbKey,
    mtime: Option<SystemTime>,
    is_pdf: bool,
}

struct ThumbResult {
    key: ThumbKey,
    mtime: Option<SystemTime>,
    image: Option<ColorImage>,
}

/// Background thumbnail generator (images and first-page PDF renders).
pub struct Thumbnails {
    tx: Sender<ThumbRequest>,
    rx: Receiver<ThumbResult>,
    cache: HashMap<ThumbKey, (Option<SystemTime>, TextureHandle)>,
    order: VecDeque<ThumbKey>,
    pending: HashSet<ThumbKey>,
    failed: HashSet<ThumbKey>,
}

impl Thumbnails {
    fn new() -> Self {
        let (req_tx, req_rx) = mpsc::channel::<ThumbRequest>();
        let (res_tx, res_rx) = mpsc::channel::<ThumbResult>();
        let req_rx = Arc::new(Mutex::new(req_rx));
        for _ in 0..2 {
            let rx = req_rx.clone();
            let tx = res_tx.clone();
            thread::Builder::new()
                .name("manatee-thumb".into())
                .spawn(move || loop {
                    let request = {
                        let guard = rx.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                        guard.recv()
                    };
                    let Ok(request) = request else { break };
                    let image = load_thumbnail(&request);
                    if tx
                        .send(ThumbResult {
                            key: request.key,
                            mtime: request.mtime,
                            image,
                        })
                        .is_err()
                    {
                        break;
                    }
                })
                .ok();
        }
        Self {
            tx: req_tx,
            rx: res_rx,
            cache: HashMap::new(),
            order: VecDeque::new(),
            pending: HashSet::new(),
            failed: HashSet::new(),
        }
    }

    /// Upload finished thumbnails to the GPU.
    pub fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(result) = self.rx.try_recv() {
            self.pending.remove(&result.key);
            match result.image {
                Some(image) => {
                    let name = format!("thumb:{}:{}", result.key.path.display(), result.key.size);
                    let texture = ctx.load_texture(name, image, TextureOptions::LINEAR);
                    if self.cache.len() > 900 {
                        self.cache.clear();
                        self.order.clear();
                    }
                    self.cache
                        .insert(result.key.clone(), (result.mtime, texture));
                    self.order.push_back(result.key);
                }
                None => {
                    self.failed.insert(result.key);
                }
            }
        }
    }

    /// Request a thumbnail, returning a cached one immediately if available.
    pub fn get(
        &mut self,
        ctx: &egui::Context,
        path: &Path,
        mtime: Option<SystemTime>,
        size: u32,
    ) -> Option<TextureHandle> {
        let key = ThumbKey {
            path: path.to_path_buf(),
            size,
        };
        if let Some((cached_mtime, texture)) = self.cache.get(&key) {
            if *cached_mtime == mtime {
                return Some(texture.clone());
            }
        }
        if self.failed.contains(&key) || self.pending.contains(&key) {
            return None;
        }
        if self.pending.len() > 256 {
            return None;
        }
        let is_pdf = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("pdf"))
            .unwrap_or(false);
        if !is_thumbnailable(path) {
            return None;
        }
        self.pending.insert(key.clone());
        let _ = self.tx.send(ThumbRequest { key, mtime, is_pdf });
        let _ = ctx;
        None
    }

    #[allow(dead_code)]
    pub fn invalidate(&mut self, path: &Path) {
        self.failed.retain(|key| key.path != path);
    }

    /// Forget all cached thumbnails.
    pub fn clear(&mut self) {
        self.cache.clear();
        self.order.clear();
        self.failed.clear();
    }
}

/// Whether `path` is an image or PDF we can render a preview for.
pub fn is_thumbnailable(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "tif" | "tiff" | "avif" | "heic" | "pdf"
    )
}

/// Render a thumbnail on the worker thread.
fn load_thumbnail(request: &ThumbRequest) -> Option<ColorImage> {
    if request.is_pdf {
        return pdf_thumbnail(&request.key.path, request.key.size);
    }
    let meta = fs::metadata(&request.key.path).ok()?;
    if meta.len() > 80 * 1024 * 1024 {
        return None;
    }
    let (width, height) = image::image_dimensions(&request.key.path).ok()?;
    if width == 0 || height == 0 || width as u64 * height as u64 > 120_000_000 {
        return None;
    }
    let image = image::open(&request.key.path).ok()?;
    let thumb = image.thumbnail(request.key.size, request.key.size);
    let rgba = thumb.to_rgba8();
    let (w, h) = rgba.dimensions();
    Some(ColorImage::from_rgba_unmultiplied(
        [w as usize, h as usize],
        rgba.as_raw(),
    ))
}

/// Render page 1 of a PDF with `pdftoppm`.
fn pdf_thumbnail(path: &Path, size: u32) -> Option<ColorImage> {
    let stamp = format!(
        "{}-{}-{}",
        std::process::id(),
        path.file_name()?.to_string_lossy().len(),
        size
    );
    let prefix = std::env::temp_dir().join(format!("manatee-pdf-{stamp}"));
    let status = std::process::Command::new("pdftoppm")
        .args([
            "-png",
            "-f",
            "1",
            "-l",
            "1",
            "-scale-to",
            &size.to_string(),
            "-singlefile",
        ])
        .arg(path)
        .arg(&prefix)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .ok()?;
    let output = prefix.with_extension("png");
    let image = if status.success() {
        image::open(&output).ok()
    } else {
        None
    };
    let _ = fs::remove_file(&output);
    let image = image?;
    let rgba = image.to_rgba8();
    let (w, h) = rgba.dimensions();
    Some(ColorImage::from_rgba_unmultiplied(
        [w as usize, h as usize],
        rgba.as_raw(),
    ))
}
