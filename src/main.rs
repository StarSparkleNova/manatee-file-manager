//! Manatee File Manager — entry point.
//!
//! The application is a single `eframe` window. All of the real work lives in
//! `ManateeApp` (see `app.rs`); this file only prepares the native window
//! (size, title, icon) and hands control to the egui event loop.

#![allow(float_literal_f32_fallback)]

mod app;
mod chrome;
mod config;
mod desktop;
mod dialogs;
mod fs;
mod icons;
mod mounts;
mod ops;
mod overlays;
mod search;
mod theme;
mod trash;
mod undo;
mod view;
mod widgets;

/// Build the window/taskbar icon.
///
/// The source art only fills about 88% of its canvas, which made the window
/// icon look noticeably smaller than its neighbours in the panel. We crop the
/// transparent margin and rescale the artwork to fill the full 64×64 canvas
/// before handing it to the compositor.
fn app_icon() -> Option<egui::IconData> {
    // Load the highest-resolution asset we embed; we downsample it ourselves.
    let bytes = include_bytes!("../assets/icons/manatee-256.png");
    let image = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = image.dimensions();
    let raw = image.as_raw();

    // Find the bounding box of pixels that are not (near) fully transparent.
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    for y in 0..h {
        for x in 0..w {
            if raw[(y * w + x) as usize * 4 + 3] > 20 {
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                min_y = min_y.min(y);
                max_y = max_y.max(y);
            }
        }
    }
    if max_x <= min_x || max_y <= min_y {
        return None; // The image was empty; nothing to show.
    }

    // Scale the cropped artwork so its longest side spans the full 64px canvas.
    let crop_w = max_x - min_x + 1;
    let crop_h = max_y - min_y + 1;
    let side = crop_w.max(crop_h);
    let scale = 64.0 / side as f32;
    let draw_w = crop_w as f32 * scale;
    let draw_h = crop_h as f32 * scale;
    let offset_x = (64.0 - draw_w) / 2.0;
    let offset_y = (64.0 - draw_h) / 2.0;

    // Nearest-neighbour resample into a fresh RGBA buffer.
    let mut out = vec![0u8; 64 * 64 * 4];
    for y in 0..64u32 {
        for x in 0..64u32 {
            let sx = ((x as f32 - offset_x) / scale).floor();
            let sy = ((y as f32 - offset_y) / scale).floor();
            if sx < 0.0 || sy < 0.0 || sx >= crop_w as f32 || sy >= crop_h as f32 {
                continue; // Outside the artwork: leave transparent.
            }
            let src = ((min_y + sy as u32) * w + (min_x + sx as u32)) as usize * 4;
            let dst = (y * 64 + x) as usize * 4;
            out[dst..dst + 4].copy_from_slice(&raw[src..src + 4]);
        }
    }

    Some(egui::IconData {
        width: 64,
        height: 64,
        rgba: out,
    })
}

/// Program entry point: configure the native window and run the egui loop.
fn main() -> eframe::Result<()> {
    // Restore the window geometry saved by the previous session.
    let saved = config::Config::load().window;
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([saved[0].max(720.0), saved[1].max(460.0)])
        .with_min_inner_size([720.0, 460.0])
        .with_title("Manatee File Manager")
        .with_app_id("manatee");
    if let Some(icon) = app_icon() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Manatee File Manager",
        options,
        // The app constructor is given the egui context so it can install fonts,
        // load the window icon texture and build the icon cache.
        Box::new(|cc| Ok(Box::new(app::ManateeApp::new(cc)))),
    )
}
