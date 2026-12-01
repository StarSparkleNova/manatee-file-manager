//! Modal dialogs: rename, create, delete, properties, settings and more.

use std::path::PathBuf;

use eframe::egui::{
    self, Align, Color32, Context, FontFamily, FontId, Layout, Margin, RichText, Rounding, Stroke,
    TextEdit, Ui,
};

use crate::app::{Action, BatchRenameDialog, Dialog, ManateeApp, PropertiesDialog, ToastKind};
use crate::desktop;
use crate::fs as fsu;
use crate::ops::ArchiveFormat;
use crate::theme::Theme;
use crate::undo::UndoEntry;
use crate::widgets::{self, FallbackIcon};

impl ManateeApp {
    /// Render the active modal dialog, if any.
    pub fn render_dialogs(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let theme = self.theme.clone();
        let width = match &dialog {
            Dialog::Properties(_) => 520.0,
            Dialog::BatchRename(_) => 580.0,
            Dialog::OpenWith { .. } => 440.0,
            Dialog::Shortcuts => 480.0,
            Dialog::Settings => 440.0,
            Dialog::Connect { .. } => 420.0,
            _ => 400.0,
        };
        let mut close = false;
        let frame = egui::Frame::popup(&ctx.style())
            .inner_margin(Margin::same(16.0))
            .outer_margin(Margin::same(0.0))
            .rounding(Rounding::same(10.0))
            .fill(theme.panel)
            .stroke(Stroke::new(1.0, theme.border));

        let modal = egui::Modal::new(egui::Id::new("manatee-dialog"))
        .frame(frame)
        .backdrop_color(Color32::from_black_alpha(if theme.dark { 120 } else { 70 }))
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(dialog.title())
                        .size(15.0)
                        .family(FontFamily::Name("bold".into()))
                        .color(theme.text),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::icon_button(
                        ui,
                        &mut self.icons,
                        &theme,
                        "window-close",
                        FallbackIcon::Close,
                        12.0,
                        true,
                        false,
                        "Close (Esc)",
                    )
                    .clicked()
                    {
                        close = true;
                    }
                });
            });
            ui.add_space(4.0);
            widgets::separator(ui, theme.border_soft);
            ui.add_space(10.0);

            match &mut dialog {
                Dialog::Rename {
                    path,
                    name,
                    error,
                    focus,
                } => {
                    let parent = path
                        .parent()
                        .map(|p| p.display().to_string())
                        .unwrap_or_default();
                    ui.label(
                        RichText::new(format!("Rename in {parent}"))
                            .size(11.5)
                            .color(theme.faint),
                    );
                    ui.add_space(4.0);
                    let response = ui.add(
                        TextEdit::singleline(name)
                            .font(FontId::new(13.0, FontFamily::Proportional))
                            .desired_width(f32::INFINITY),
                    );
                    if *focus {
                        response.request_focus();
                        *focus = false;
                    }
                    if let Some(err) = error {
                        ui.add_space(4.0);
                        ui.label(RichText::new(err.as_str()).size(11.0).color(theme.red));
                    }
                    let submit = response.lost_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let (ok, cancel) = footer(ui, &theme, "Rename", false);
                    if ok || submit {
                        match rename_path(path, name) {
                            Ok(target) => {
                                self.undo.push(UndoEntry::Rename {
                                    from: path.clone(),
                                    to: target.clone(),
                                });
                                self.pending.push(Action::Refresh);
                                self.pending.push(Action::SelectPath(target));
                                self.ui.toast("Renamed", ToastKind::Success);
                                close = true;
                            }
                            Err(err) => *error = Some(err),
                        }
                    }
                    if cancel {
                        close = true;
                    }
                }
                Dialog::NewFolder {
                    parent,
                    name,
                    error,
                    focus,
                } => {
                    ui.label(
                        RichText::new(format!("Create a folder in {}", parent.display()))
                            .size(11.5)
                            .color(theme.faint),
                    );
                    ui.add_space(4.0);
                    let response = ui.add(
                        TextEdit::singleline(name)
                            .font(FontId::new(13.0, FontFamily::Proportional))
                            .desired_width(f32::INFINITY),
                    );
                    if *focus {
                        response.request_focus();
                        *focus = false;
                    }
                    if let Some(err) = error {
                        ui.add_space(4.0);
                        ui.label(RichText::new(err.as_str()).size(11.0).color(theme.red));
                    }
                    let submit = response.lost_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let (ok, cancel) = footer(ui, &theme, "Create", false);
                    if ok || submit {
                        match create_entry(parent, name, true) {
                            Ok(target) => {
                                self.undo.push(UndoEntry::Create {
                                    paths: vec![target.clone()],
                                    what: "folder",
                                });
                                self.pending.push(Action::Refresh);
                                self.pending.push(Action::SelectPath(target));
                                self.ui.toast("Folder created", ToastKind::Success);
                                close = true;
                            }
                            Err(err) => *error = Some(err),
                        }
                    }
                    if cancel {
                        close = true;
                    }
                }
                Dialog::NewFile {
                    parent,
                    name,
                    error,
                    focus,
                } => {
                    ui.label(
                        RichText::new(format!("Create a file in {}", parent.display()))
                            .size(11.5)
                            .color(theme.faint),
                    );
                    ui.add_space(4.0);
                    let response = ui.add(
                        TextEdit::singleline(name)
                            .font(FontId::new(13.0, FontFamily::Proportional))
                            .desired_width(f32::INFINITY),
                    );
                    if *focus {
                        response.request_focus();
                        *focus = false;
                    }
                    if let Some(err) = error {
                        ui.add_space(4.0);
                        ui.label(RichText::new(err.as_str()).size(11.0).color(theme.red));
                    }
                    let submit = response.lost_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let (ok, cancel) = footer(ui, &theme, "Create", false);
                    if ok || submit {
                        match create_entry(parent, name, false) {
                            Ok(target) => {
                                self.undo.push(UndoEntry::Create {
                                    paths: vec![target.clone()],
                                    what: "file",
                                });
                                self.pending.push(Action::Refresh);
                                self.pending.push(Action::SelectPath(target));
                                self.ui.toast("File created", ToastKind::Success);
                                close = true;
                            }
                            Err(err) => *error = Some(err),
                        }
                    }
                    if cancel {
                        close = true;
                    }
                }
                Dialog::Delete { paths, permanent } => {
                    if *permanent {
                        ui.label(
                            RichText::new("These items will be deleted permanently.")
                                .size(12.5)
                                .color(theme.red),
                        );
                    } else {
                        ui.label(
                            RichText::new("These items will be moved to the Trash.")
                                .size(12.5)
                                .color(theme.dim),
                        );
                    }
                    ui.add_space(8.0);
                    for path in paths.iter().take(12) {
                        ui.label(
                            RichText::new(
                                path.file_name()
                                    .map(|n| n.to_string_lossy().into_owned())
                                    .unwrap_or_else(|| path.display().to_string()),
                            )
                            .size(11.5)
                            .color(theme.text),
                        );
                    }
                    if paths.len() > 12 {
                        ui.label(
                            RichText::new(format!("… and {} more", paths.len() - 12))
                                .size(11.0)
                                .color(theme.faint),
                        );
                    }
                    let (ok, cancel) = footer(
                        ui,
                        &theme,
                        if *permanent {
                            "Delete Permanently"
                        } else {
                            "Move to Trash"
                        },
                        *permanent,
                    );
                    if ok {
                        if *permanent {
                            self.ops.delete(paths.clone());
                        } else {
                            self.ops.trash(paths.clone());
                        }
                        close = true;
                    }
                    if cancel {
                        close = true;
                    }
                }
                Dialog::Conflict {
                    sources,
                    dest,
                    cut,
                    count,
                } => {
                    ui.label(
                        RichText::new(format!(
                            "{count} item{} already exist{} in {}",
                            if *count == 1 { "" } else { "s" },
                            if *count == 1 { "s" } else { "" },
                            dest.display()
                        ))
                        .size(12.5)
                        .color(theme.text),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("Choose how to resolve the conflict.")
                            .size(11.5)
                            .color(theme.dim),
                    );
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        if ui.button("Keep Both").clicked() {
                            self.ops.copy(
                                sources.clone(),
                                dest.clone(),
                                *cut,
                                crate::ops::ConflictPolicy::KeepBoth,
                            );
                            close = true;
                        }
                        if ui.button("Replace").clicked() {
                            self.ops.copy(
                                sources.clone(),
                                dest.clone(),
                                *cut,
                                crate::ops::ConflictPolicy::Replace,
                            );
                            close = true;
                        }
                        if ui.button("Skip").clicked() {
                            self.ops.copy(
                                sources.clone(),
                                dest.clone(),
                                *cut,
                                crate::ops::ConflictPolicy::Skip,
                            );
                            close = true;
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                        });
                    });
                }
                Dialog::Properties(props) => {
                    properties_ui(ui, &theme, props, &mut self.ops, &mut self.icons, &mut close);
                }
                Dialog::BatchRename(batch) => {
                    match batch_rename_ui(ui, &theme, batch) {
                        BatchOutcome::None => {}
                        BatchOutcome::Cancel => close = true,
                        BatchOutcome::Apply(pairs) => {
                            if !pairs.is_empty() {
                                self.undo.push(UndoEntry::BatchRename {
                                    pairs: pairs.clone(),
                                });
                            }
                            self.pending.push(Action::Refresh);
                            self.ui.toast("Batch rename complete", ToastKind::Success);
                            close = true;
                        }
                    }
                }
                Dialog::OpenWith { path, apps, filter } => {
                    ui.label(
                        RichText::new(format!("Open “{}” with:", path.display()))
                            .size(11.5)
                            .color(theme.dim),
                    );
                    ui.add_space(4.0);
                    ui.add(
                        TextEdit::singleline(filter)
                            .hint_text("Filter applications…")
                            .desired_width(f32::INFINITY),
                    );
                    ui.add_space(6.0);
                    let needle = filter.to_lowercase();
                    let mut chosen: Option<usize> = None;
                    egui::ScrollArea::vertical()
                        .max_height(280.0)
                        .show(ui, |ui| {
                            for (index, app) in apps.iter().enumerate() {
                                if !needle.is_empty()
                                    && !app.name.to_lowercase().contains(&needle)
                                {
                                    continue;
                                }
                                let response = ui.add(
                                    egui::Button::new(
                                        RichText::new(&app.name)
                                            .size(12.0)
                                            .color(theme.text),
                                    )
                                    .frame(false)
                                    .min_size(egui::vec2(ui.available_width(), 28.0)),
                                );
                                if response.clicked() {
                                    chosen = Some(index);
                                }
                            }
                        });
                    if let Some(index) = chosen {
                        if let Some(app) = apps.get(index) {
                            if let Err(err) = desktop::open_with(app, path) {
                                self.ui.toast(
                                    format!("Could not open: {err}"),
                                    ToastKind::Error,
                                );
                            }
                        }
                        close = true;
                    }
                    if close_footer(ui, &theme) {
                        close = true;
                    }
                }
                Dialog::Compress {
                    paths,
                    dest,
                    name,
                    format,
                    error,
                } => {
                    ui.label(
                        RichText::new(format!("Create an archive in {}", dest.display()))
                            .size(11.5)
                            .color(theme.faint),
                    );
                    ui.add_space(4.0);
                    ui.add(
                        TextEdit::singleline(name)
                            .desired_width(f32::INFINITY)
                            .font(FontId::new(13.0, FontFamily::Proportional)),
                    );
                    ui.add_space(6.0);
                    for candidate in [
                        ArchiveFormat::TarGz,
                        ArchiveFormat::TarXz,
                        ArchiveFormat::Zip,
                    ] {
                        ui.radio_value(format, candidate, candidate.label());
                    }
                    if let Some(err) = error {
                        ui.add_space(4.0);
                        ui.label(RichText::new(err.as_str()).size(11.0).color(theme.red));
                    }
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(format!(
                            "{} item{}",
                            paths.len(),
                            if paths.len() == 1 { "" } else { "s" }
                        ))
                        .size(11.0)
                        .color(theme.faint),
                    );
                    let (ok, cancel) = footer(ui, &theme, "Compress", false);
                    if ok {
                        if name.trim().is_empty() {
                            *error = Some("Enter a name for the archive".to_string());
                        } else {
                            self.ops.compress(
                                paths.clone(),
                                dest.clone(),
                                name.clone(),
                                *format,
                            );
                            close = true;
                        }
                    }
                    if cancel {
                        close = true;
                    }
                }
                Dialog::Bookmark {
                    path,
                    name,
                    editing,
                    focus,
                } => {
                    ui.label(
                        RichText::new(path.display().to_string())
                            .size(11.0)
                            .color(theme.faint),
                    );
                    ui.add_space(4.0);
                    let response = ui.add(
                        TextEdit::singleline(name)
                            .desired_width(f32::INFINITY)
                            .hint_text("Bookmark name"),
                    );
                    if *focus {
                        response.request_focus();
                        *focus = false;
                    }
                    let submit = response.lost_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let (ok, cancel) = footer(
                        ui,
                        &theme,
                        if *editing { "Save" } else { "Add Bookmark" },
                        false,
                    );
                    if ok || submit {
                        let name = name.trim().to_string();
                        if name.is_empty() {
                            self.ui.toast("Enter a name", ToastKind::Error);
                        } else {
                            self.config.add_bookmark(name, path.clone());
                            self.config_dirty = true;
                            close = true;
                        }
                    }
                    if cancel {
                        close = true;
                    }
                }
                Dialog::Settings => {
                    settings_ui(ui, &theme, &mut self.config, &mut self.config_dirty);
                    if ui.button("Done").clicked() {
                        close = true;
                    }
                }
                Dialog::Shortcuts => {
                    shortcuts_ui(ui, &theme);
                    if close_footer(ui, &theme) {
                        close = true;
                    }
                }
                Dialog::About => {
                    ui.vertical_centered(|ui| {
                        if let Some(icon) = &self.app_icon {
                            let size = 88.0;
                            let (rect, _) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), size + 8.0),
                                egui::Sense::hover(),
                            );
                            let draw = egui::Rect::from_center_size(
                                egui::pos2(rect.center().x, rect.center().y),
                                egui::vec2(size, size),
                            );
                            ui.painter().image(
                                icon.id(),
                                draw,
                                egui::Rect::from_min_max(
                                    egui::Pos2::ZERO,
                                    egui::pos2(1.0, 1.0),
                                ),
                                Color32::WHITE,
                            );
                        }
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("Manatee File Manager")
                                .size(17.0)
                                .family(FontFamily::Name("bold".into()))
                                .color(theme.text),
                        );
                        ui.label(
                            RichText::new(format!("Version {}", crate::config::VERSION))
                                .size(11.5)
                                .color(theme.faint),
                        );
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(
                                "A fast file manager for Linux, built with Rust and egui.\n\
                                 Tabs, split view, bookmarks, search, previews, archives and Trash.",
                            )
                            .size(11.5)
                            .color(theme.dim),
                        );
                    });
                    if close_footer(ui, &theme) {
                        close = true;
                    }
                }
                Dialog::Connect {
                    protocol,
                    host,
                    user,
                    port,
                    path,
                    error,
                } => {
                    ui.label(
                        RichText::new("Connect to a remote server")
                            .size(12.0)
                            .color(theme.dim),
                    );
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Protocol").size(11.5).color(theme.faint));
                        egui::ComboBox::from_id_salt("connect-protocol")
                            .selected_text(protocol.clone())
                            .width(110.0)
                            .show_ui(ui, |ui| {
                                for option in ["sftp", "smb", "ftp", "dav"] {
                                    ui.selectable_value(protocol, option.to_string(), option);
                                }
                            });
                    });
                    ui.add_space(4.0);
                    labeled_field(ui, &theme, "Server", host);
                    labeled_field(ui, &theme, "User", user);
                    labeled_field(ui, &theme, "Port", port);
                    labeled_field(ui, &theme, "Path", path);
                    if let Some(err) = error {
                        ui.add_space(4.0);
                        ui.label(RichText::new(err.as_str()).size(11.0).color(theme.red));
                    }
                    let (ok, cancel) = footer(ui, &theme, "Connect", false);
                    if ok {
                        let host = host.trim();
                        if host.is_empty() {
                            *error = Some("Enter a server name".to_string());
                        } else {
                            let user = user.trim();
                            let port = port.trim();
                            let path = path.trim();
                            let mut uri = format!("{protocol}://");
                            if !user.is_empty() {
                                uri.push_str(user);
                                uri.push('@');
                            }
                            uri.push_str(host);
                            if !port.is_empty() {
                                uri.push(':');
                                uri.push_str(port);
                            }
                            if !path.is_empty() {
                                if !path.starts_with('/') {
                                    uri.push('/');
                                }
                                uri.push_str(path);
                            }
                            self.ops.mount(uri);
                            self.ui.toast("Connecting…", ToastKind::Info);
                            close = true;
                        }
                    }
                    if cancel {
                        close = true;
                    }
                }
                Dialog::EmptyTrash { count } => {
                    ui.label(
                        RichText::new(format!(
                            "Permanently delete all {count} item{} in the Trash?",
                            if *count == 1 { "" } else { "s" }
                        ))
                        .size(12.5)
                        .color(theme.text),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("This cannot be undone.")
                            .size(11.0)
                            .color(theme.red),
                    );
                    let (ok, cancel) = footer(ui, &theme, "Empty Trash", true);
                    if ok {
                        self.ops.empty_trash();
                        close = true;
                    }
                    if cancel {
                        close = true;
                    }
                }
                Dialog::DeleteTrash { items } => {
                    ui.label(
                        RichText::new(format!(
                            "Permanently delete {} item{} from the Trash?",
                            items.len(),
                            if items.len() == 1 { "" } else { "s" }
                        ))
                        .size(12.5)
                        .color(theme.text),
                    );
                    ui.add_space(4.0);
                    for item in items.iter().take(10) {
                        ui.label(
                            RichText::new(item.name())
                                .size(11.5)
                                .color(theme.dim),
                        );
                    }
                    let (ok, cancel) = footer(ui, &theme, "Delete Permanently", true);
                    if ok {
                        self.ops.delete_trash_items(items.clone());
                        close = true;
                    }
                    if cancel {
                        close = true;
                    }
                }
                Dialog::Error { title, message } => {
                    let _ = title;
                    ui.label(
                        RichText::new("The operation could not be completed.")
                            .size(12.0)
                            .color(theme.dim),
                    );
                    ui.add_space(6.0);
                    egui::ScrollArea::vertical()
                        .max_height(260.0)
                        .show(ui, |ui| {
                            egui::Frame::none()
                                .fill(theme.view_alt)
                                .rounding(Rounding::same(5.0))
                                .inner_margin(Margin::same(8.0))
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(message.as_str())
                                                .monospace()
                                                .size(11.0)
                                                .color(theme.text),
                                        )
                                        .wrap(),
                                    );
                                });
                        });
                    if close_footer(ui, &theme) {
                        close = true;
                    }
                }
            }
        });

        if modal.backdrop_response.clicked() && !matches!(dialog, Dialog::Conflict { .. }) {
            // Clicking outside dismisses lightweight dialogs; destructive ones stay.
            close = true;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape))
            && !matches!(dialog, Dialog::Conflict { .. })
        {
            close = true;
        }
        if !close {
            self.dialog = Some(dialog);
        }
    }
} // impl ManateeApp

/// Single Close-button footer; returns whether it was clicked.
fn close_footer(ui: &mut Ui, theme: &Theme) -> bool {
    ui.add_space(12.0);
    widgets::separator(ui, theme.border_soft);
    ui.add_space(8.0);
    let mut clicked = false;
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui
                .add(
                    egui::Button::new(RichText::new("Close").size(12.0).color(theme.on_accent))
                        .fill(theme.accent)
                        .rounding(Rounding::same(5.0)),
                )
                .clicked()
            {
                clicked = true;
            }
        });
    });
    clicked
}

/// Standard OK/Cancel footer; returns (ok, cancel).
fn footer(ui: &mut Ui, theme: &Theme, ok_label: &str, destructive: bool) -> (bool, bool) {
    ui.add_space(12.0);
    widgets::separator(ui, theme.border_soft);
    ui.add_space(8.0);
    let mut ok = false;
    let mut cancel = false;
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let button =
                egui::Button::new(RichText::new(ok_label).size(12.0).color(if destructive {
                    Color32::WHITE
                } else {
                    theme.on_accent
                }))
                .fill(if destructive { theme.red } else { theme.accent })
                .rounding(Rounding::same(5.0));
            if ui.add(button).clicked() {
                ok = true;
            }
            if ui.button("Cancel").clicked() {
                cancel = true;
            }
        });
    });
    (ok, cancel)
}

fn labeled_field(ui: &mut Ui, theme: &Theme, label: &str, value: &mut String) {
    ui.horizontal(|ui| {
        ui.add_sized(
            [82.0, 22.0],
            egui::Label::new(RichText::new(label).size(11.5).color(theme.faint)),
        );
        ui.add(
            TextEdit::singleline(value)
                .desired_width(f32::INFINITY)
                .font(FontId::new(12.5, FontFamily::Proportional)),
        );
    });
}

fn rename_path(path: &PathBuf, name: &mut String) -> Result<PathBuf, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("The name cannot be empty".to_string());
    }
    if name.contains('/') {
        return Err("The name cannot contain “/”".to_string());
    }
    let parent = path
        .parent()
        .ok_or_else(|| "This item cannot be renamed".to_string())?;
    let target = parent.join(name);
    if target == *path {
        return Err("The name is unchanged".to_string());
    }
    if fsu::path_exists(&target) {
        return Err(format!("“{name}” already exists"));
    }
    std::fs::rename(path, &target).map_err(|err| err.to_string())?;
    Ok(target)
}

fn create_entry(parent: &PathBuf, name: &mut String, folder: bool) -> Result<PathBuf, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("The name cannot be empty".to_string());
    }
    if name.contains('/') {
        return Err("The name cannot contain “/”".to_string());
    }
    let target = parent.join(name);
    if fsu::path_exists(&target) {
        return Err(format!("“{name}” already exists"));
    }
    let result = if folder {
        std::fs::create_dir(&target)
    } else {
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
            .map(|_| ())
    };
    result.map_err(|err| err.to_string())?;
    Ok(target)
}

/// Body of the Settings dialog.
fn settings_ui(ui: &mut Ui, theme: &Theme, config: &mut crate::config::Config, dirty: &mut bool) {
    widgets::section_label(ui, "Appearance", theme.faint);
    let mut dark = config.dark;
    if ui.checkbox(&mut dark, "Dark theme").changed() {
        config.dark = dark;
        *dirty = true;
    }
    if ui
        .checkbox(
            &mut config.show_thumbnails,
            "Show thumbnails for images and PDFs",
        )
        .changed()
    {
        *dirty = true;
    }
    if ui
        .checkbox(&mut config.folders_first, "Show folders before files")
        .changed()
    {
        *dirty = true;
    }
    widgets::section_label(ui, "Behaviour", theme.faint);
    if ui
        .checkbox(
            &mut config.confirm_delete,
            "Ask before moving items to the Trash",
        )
        .changed()
    {
        *dirty = true;
    }
    if ui
        .checkbox(&mut config.restore_session, "Restore tabs on startup")
        .changed()
    {
        *dirty = true;
    }
    if ui
        .checkbox(&mut config.show_hidden, "Show hidden files")
        .changed()
    {
        *dirty = true;
    }
    if ui
        .checkbox(
            &mut config.show_recent,
            "Show recently visited folders in the sidebar",
        )
        .changed()
    {
        *dirty = true;
    }
    widgets::section_label(ui, "Terminal", theme.faint);
    ui.horizontal(|ui| {
        ui.add_sized(
            [80.0, 22.0],
            egui::Label::new(RichText::new("Command").size(11.5).color(theme.faint)),
        );
        if ui
            .add(
                TextEdit::singleline(&mut config.terminal)
                    .desired_width(f32::INFINITY)
                    .hint_text("konsole"),
            )
            .changed()
        {
            *dirty = true;
        }
    });
    ui.add_space(8.0);
}

/// Body of the keyboard-shortcuts dialog.
fn shortcuts_ui(ui: &mut Ui, theme: &Theme) {
    let rows = [
        ("Ctrl+T", "New tab"),
        ("Ctrl+W", "Close tab"),
        ("Ctrl+Y", "Reopen last closed tab"),
        ("Ctrl+Tab", "Next / previous tab"),
        ("Ctrl+N", "New window"),
        ("Ctrl+Shift+N", "New folder"),
        ("F2", "Rename"),
        ("F3", "Toggle split view"),
        ("F4", "Open terminal here"),
        ("F5 / Ctrl+R", "Reload"),
        ("F9", "Toggle sidebar"),
        ("F10", "New folder"),
        ("F11", "Toggle information panel"),
        ("Ctrl+L", "Edit location"),
        ("Ctrl+F", "Search this folder"),
        ("Ctrl+H", "Show hidden files"),
        ("Ctrl+C / X / V", "Copy / Cut / Paste"),
        ("Ctrl+Z", "Undo"),
        ("Ctrl+1 / Ctrl+2", "Focus left / right pane"),
        ("Ctrl+Q", "Quit"),
        ("Ctrl+,", "Settings"),
        ("Ctrl+A", "Select all"),
        ("Delete", "Move to Trash"),
        ("Shift+Delete", "Delete permanently"),
        ("Alt+← / →", "Back / Forward"),
        ("Alt+↑ / Backspace", "Go up"),
        ("Enter", "Open selection"),
        ("Space", "Toggle selection"),
        ("Ctrl++ / - / 0", "Zoom icons"),
    ];
    egui::ScrollArea::vertical()
        .max_height(360.0)
        .show(ui, |ui| {
            for (keys, description) in rows {
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [130.0, 20.0],
                        egui::Label::new(
                            RichText::new(keys)
                                .monospace()
                                .size(11.0)
                                .color(theme.accent),
                        ),
                    );
                    ui.label(RichText::new(description).size(11.5).color(theme.dim));
                });
            }
        });
}

// ---------------------------------------------------------------------------
// Properties
// ---------------------------------------------------------------------------

/// Body of the Properties dialog.
fn properties_ui(
    ui: &mut Ui,
    theme: &Theme,
    props: &mut PropertiesDialog,
    ops: &mut crate::ops::Ops,
    icons: &mut crate::icons::IconCache,
    close: &mut bool,
) {
    let single = props.meta.len() == 1;
    let total: u64 = props.meta.iter().map(|meta| meta.size).sum();

    ui.horizontal(|ui| {
        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(ui.cursor().left() + 28.0, ui.cursor().top() + 28.0),
            egui::vec2(56.0, 56.0),
        );
        let (_, area) = ui.allocate_space(egui::vec2(64.0, 64.0));
        let centered = egui::Rect::from_center_size(area.center(), egui::vec2(52.0, 52.0));
        let entry = fsu::Entry::from_path(&props.paths[0]);
        match entry {
            Some(entry) => match icons.file_icon(ui.ctx(), &entry, 52.0, None) {
                Some(texture) => {
                    ui.painter().image(
                        texture.id(),
                        centered,
                        egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
                None => widgets::paint_fallback(
                    ui.painter(),
                    centered,
                    if props.meta[0].is_dir {
                        FallbackIcon::Folder
                    } else {
                        FallbackIcon::File
                    },
                    theme.dim,
                ),
            },
            None => widgets::paint_fallback(ui.painter(), centered, FallbackIcon::File, theme.dim),
        }
        let _ = icon_rect;
        ui.vertical(|ui| {
            let name = if single {
                props.meta[0].name.clone()
            } else {
                format!(
                    "{} item{} selected",
                    props.meta.len(),
                    if props.meta.len() == 1 { "" } else { "s" }
                )
            };
            ui.label(
                RichText::new(name)
                    .size(14.0)
                    .family(FontFamily::Name("bold".into()))
                    .color(theme.text),
            );
            if single {
                ui.label(
                    RichText::new(if props.meta[0].is_dir {
                        "Folder"
                    } else {
                        "File"
                    })
                    .size(11.5)
                    .color(theme.dim),
                );
            } else {
                ui.label(
                    RichText::new(format!("Total size {}", fsu::format_size(total)))
                        .size(11.5)
                        .color(theme.dim),
                );
            }
        });
    });
    ui.add_space(8.0);
    widgets::separator(ui, theme.border_soft);
    ui.add_space(6.0);

    egui::ScrollArea::vertical()
        .max_height(300.0)
        .show(ui, |ui| {
            if single {
                let meta = &props.meta[0];
                prop_line(ui, theme, "Location", &fsu::display_path(&props.paths[0]));
                if meta.is_dir {
                    prop_line(
                        ui,
                        theme,
                        "Contents",
                        &meta
                            .item_count
                            .map(|n| format!("{n} item{}", if n == 1 { "" } else { "s" }))
                            .unwrap_or_else(|| "—".to_string()),
                    );
                }
                prop_line(
                    ui,
                    theme,
                    "Type",
                    if meta.is_dir { "Folder" } else { "File" },
                );
                if let Some(modified) = meta.modified {
                    prop_line(ui, theme, "Modified", &fsu::format_datetime_full(modified));
                }
                if let Some(accessed) = meta.accessed {
                    prop_line(ui, theme, "Accessed", &fsu::format_datetime_full(accessed));
                }
                prop_line(ui, theme, "Owner", &meta.owner);
                prop_line(ui, theme, "Group", &meta.group);
                if let Some(target) = &meta.target {
                    prop_line(ui, theme, "Link target", &target.display().to_string());
                }
                prop_line(ui, theme, "Size", &fsu::format_size(meta.size));
            } else {
                for meta in props.meta.iter().take(40) {
                    ui.label(
                        RichText::new(format!("{}  ·  {}", meta.name, fsu::format_size(meta.size)))
                            .size(11.5)
                            .color(theme.dim),
                    );
                }
            }
        });

    let path = props.paths[0].clone();
    let is_dir = props.meta[0].is_dir;

    if is_dir {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let mut result: Option<String> = None;
            if let Some(job) = &props.dir_size_job {
                if let Ok(state) = job.lock() {
                    if state.finished {
                        if let Some(error) = &state.error {
                            result = Some(format!("Error: {error}"));
                        } else {
                            result = state.result_text.clone();
                        }
                    } else {
                        result = Some(format!("Calculating… {:.0}%", state.fraction() * 100.0));
                    }
                }
            }
            if let Some(result) = result {
                ui.label(RichText::new(result).size(11.5).color(theme.accent));
            } else if ui.button("Calculate Folder Size").clicked() {
                props.dir_size_job = Some(ops.dir_size(path.clone()));
            }
        });
    }

    if !is_dir {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Checksum").size(11.5).color(theme.faint));
            egui::ComboBox::from_id_salt("checksum-algo")
                .selected_text(props.checksum_algo)
                .width(100.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut props.checksum_algo, "SHA-256", "SHA-256");
                    ui.selectable_value(&mut props.checksum_algo, "MD5", "MD5");
                });
            if ui.button("Calculate").clicked() {
                let algo = if props.checksum_algo == "MD5" {
                    "MD5"
                } else {
                    "SHA-256"
                };
                props.checksum_job = Some(ops.checksum(path.clone(), algo));
            }
        });
        if let Some(job) = &props.checksum_job {
            if let Ok(state) = job.lock() {
                if state.finished {
                    if let Some(error) = &state.error {
                        ui.label(RichText::new(error.as_str()).size(11.0).color(theme.red));
                    } else if let Some(text) = &state.result_text {
                        ui.add(
                            egui::Label::new(
                                RichText::new(text.as_str())
                                    .monospace()
                                    .size(10.5)
                                    .color(theme.dim),
                            )
                            .wrap(),
                        );
                    }
                } else {
                    ui.label(
                        RichText::new("Calculating checksum…")
                            .size(11.0)
                            .color(theme.faint),
                    );
                }
            }
        }
    }

    ui.add_space(8.0);
    widgets::section_label(ui, "Permissions", theme.faint);
    ui.horizontal(|ui| {
        let mut text = props.mode_text.clone();
        let response = ui.add_sized(
            [86.0, 24.0],
            TextEdit::singleline(&mut text)
                .font(FontId::new(12.5, FontFamily::Monospace))
                .char_limit(4),
        );
        if response.changed() {
            props.mode_text = text.clone();
            if let Ok(mode) = u32::from_str_radix(text.trim().trim_start_matches('0'), 8) {
                props.mode = mode & 0o777;
                props.mode_changed = true;
            }
        }
        ui.label(
            RichText::new(fsu::permissions_string(
                &std::fs::metadata(&props.paths[0]).unwrap_or_else(|_| {
                    std::fs::metadata("/").unwrap_or_else(|_| std::fs::metadata(".").unwrap())
                }),
            ))
            .monospace()
            .size(11.0)
            .color(theme.dim),
        );
        if props.mode_changed && ui.button("Apply").clicked() {
            let mut errors = Vec::new();
            for path in &props.paths {
                if let Err(err) = fsu::chmod(path, props.mode) {
                    errors.push(format!("{}: {err}", path.display()));
                }
            }
            if errors.is_empty() {
                props.mode_changed = false;
                props.error = None;
            } else {
                props.error = Some(errors.join("\n"));
            }
        }
    });
    if !is_dir && fsu::is_executable_candidate(&props.paths[0]) {
        ui.add_space(4.0);
        let mut changed = false;
        if ui
            .checkbox(
                &mut props.executable,
                "Executable (allow running as a program)",
            )
            .changed()
        {
            changed = true;
        }
        if changed {
            let new_mode = if props.executable {
                props.mode | 0o111
            } else {
                props.mode & !0o111
            };
            let mut errors = Vec::new();
            for path in &props.paths {
                if let Err(err) = fsu::chmod(path, new_mode) {
                    errors.push(format!("{}: {err}", path.display()));
                }
            }
            if errors.is_empty() {
                props.mode = new_mode;
                props.mode_text = format!("{:04o}", new_mode & 0o7777);
                props.mode_changed = false;
                props.error = None;
            } else {
                props.error = Some(errors.join("\n"));
            }
        }
    }
    if let Some(error) = &props.error {
        ui.label(RichText::new(error.as_str()).size(11.0).color(theme.red));
    }

    if close_footer(ui, theme) {
        *close = true;
    }
}

/// One label/value row in the Properties dialog.
fn prop_line(ui: &mut Ui, theme: &Theme, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.add_sized(
            [92.0, 19.0],
            egui::Label::new(RichText::new(label).size(11.0).color(theme.faint)),
        );
        ui.add(egui::Label::new(RichText::new(value).size(11.5).color(theme.text)).wrap());
    });
}

// ---------------------------------------------------------------------------
// Batch rename
// ---------------------------------------------------------------------------

enum BatchOutcome {
    None,
    Cancel,
    Apply(Vec<(PathBuf, PathBuf)>),
}

/// Compute the before/after paths shown in the batch-rename preview.
fn batch_preview(batch: &BatchRenameDialog) -> Vec<(PathBuf, PathBuf)> {
    let mut pairs = Vec::new();
    for (index, path) in batch.paths.iter().enumerate() {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let (stem, ext) = if batch.include_ext {
            (name.as_str(), "")
        } else {
            match name.rfind('.') {
                Some(pos) if pos > 0 => (&name[..pos], &name[pos..]),
                _ => (name.as_str(), ""),
            }
        };
        let replaced = if batch.find.is_empty() {
            stem.to_string()
        } else {
            stem.replace(&batch.find, &batch.replace)
        };
        let mut new_name = format!("{}{}{}", batch.prefix, replaced, batch.suffix);
        if batch.number {
            let digits = batch.digits.max(1);
            new_name.push_str(&format!(
                " {:0width$}",
                batch.start.saturating_add(index as u32),
                width = digits
            ));
        }
        new_name.push_str(ext);
        let new_path = path
            .parent()
            .map(|parent| parent.join(&new_name))
            .unwrap_or_else(|| PathBuf::from(&new_name));
        pairs.push((path.clone(), new_path));
    }
    pairs
}

/// Body of the batch-rename dialog; returns the chosen outcome.
fn batch_rename_ui(ui: &mut Ui, theme: &Theme, batch: &mut BatchRenameDialog) -> BatchOutcome {
    ui.horizontal(|ui| {
        ui.add_sized(
            [78.0, 22.0],
            egui::Label::new(RichText::new("Find").size(11.5).color(theme.faint)),
        );
        ui.add(
            TextEdit::singleline(&mut batch.find)
                .desired_width(f32::INFINITY)
                .hint_text("Text to replace"),
        );
    });
    ui.horizontal(|ui| {
        ui.add_sized(
            [78.0, 22.0],
            egui::Label::new(RichText::new("Replace").size(11.5).color(theme.faint)),
        );
        ui.add(
            TextEdit::singleline(&mut batch.replace)
                .desired_width(f32::INFINITY)
                .hint_text("Replacement"),
        );
    });
    ui.horizontal(|ui| {
        ui.add_sized(
            [78.0, 22.0],
            egui::Label::new(RichText::new("Prefix").size(11.5).color(theme.faint)),
        );
        ui.add(TextEdit::singleline(&mut batch.prefix).desired_width(120.0));
        ui.label(RichText::new("Suffix").size(11.5).color(theme.faint));
        ui.add(TextEdit::singleline(&mut batch.suffix).desired_width(120.0));
    });
    ui.horizontal(|ui| {
        ui.checkbox(&mut batch.number, "Number items");
        ui.add(
            egui::DragValue::new(&mut batch.start)
                .speed(1.0)
                .prefix("from "),
        );
        ui.add(
            egui::DragValue::new(&mut batch.digits)
                .speed(0.2)
                .range(1..=6)
                .prefix("digits "),
        );
        ui.checkbox(&mut batch.include_ext, "Include extension");
    });

    ui.add_space(8.0);
    widgets::section_label(ui, "Preview", theme.faint);
    let pairs = batch_preview(batch);
    egui::ScrollArea::vertical()
        .max_height(150.0)
        .show(ui, |ui| {
            for (old, new) in pairs.iter().take(80) {
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [210.0, 18.0],
                        egui::Label::new(
                            RichText::new(
                                old.file_name()
                                    .map(|n| n.to_string_lossy().into_owned())
                                    .unwrap_or_default(),
                            )
                            .size(11.0)
                            .color(theme.faint),
                        ),
                    );
                    ui.label(RichText::new("→").size(11.0).color(theme.faint));
                    ui.add(
                        egui::Label::new(
                            RichText::new(new.display().to_string())
                                .size(11.0)
                                .color(if old == new { theme.faint } else { theme.text }),
                        )
                        .wrap(),
                    );
                });
            }
        });
    if let Some(error) = &batch.error {
        ui.add_space(4.0);
        ui.label(RichText::new(error.as_str()).size(11.0).color(theme.red));
    }

    ui.add_space(8.0);
    widgets::separator(ui, theme.border_soft);
    ui.add_space(6.0);
    let mut outcome = BatchOutcome::None;
    ui.horizontal(|ui| {
        if ui.button("Cancel").clicked() {
            outcome = BatchOutcome::Cancel;
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui
                .add(
                    egui::Button::new(RichText::new("Rename").size(12.0).color(theme.on_accent))
                        .fill(theme.accent),
                )
                .clicked()
            {
                match apply_batch(batch, &pairs) {
                    Ok(changed) => outcome = BatchOutcome::Apply(changed),
                    Err(err) => batch.error = Some(err),
                }
            }
        });
    });
    outcome
}

/// Validate and perform the batch rename, returning the changed pairs.
fn apply_batch(
    batch: &BatchRenameDialog,
    pairs: &[(PathBuf, PathBuf)],
) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    for field in [&batch.find, &batch.replace, &batch.prefix, &batch.suffix] {
        if field.contains('/') || field.contains("\0") {
            return Err("Names cannot contain “/”".to_string());
        }
    }
    let sources: std::collections::HashSet<&PathBuf> = pairs.iter().map(|(old, _)| old).collect();
    let mut targets = std::collections::HashSet::new();
    for (old, new) in pairs {
        if old == new {
            continue;
        }
        if !targets.insert(new.clone()) {
            return Err(format!(
                "Two files would be named “{}”",
                new.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            ));
        }
        if fsu::path_exists(new) && !sources.contains(new) {
            return Err(format!(
                "“{}” already exists",
                new.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            ));
        }
    }
    let mut temps = Vec::new();
    for (index, (old, new)) in pairs.iter().enumerate() {
        if old == new {
            temps.push(None);
            continue;
        }
        let temp = old.with_file_name(format!(".manatee-rename-{}-{index}", std::process::id()));
        std::fs::rename(old, &temp).map_err(|err| {
            format!(
                "Could not rename {}: {err}",
                old.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            )
        })?;
        temps.push(Some(temp));
    }
    for ((_, new), temp) in pairs.iter().zip(temps) {
        if let Some(temp) = temp {
            std::fs::rename(&temp, new).map_err(|err| {
                format!(
                    "Could not rename to {}: {err}",
                    new.file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default()
                )
            })?;
        }
    }
    let _ = batch;
    Ok(pairs
        .iter()
        .filter(|(old, new)| old != new)
        .cloned()
        .collect())
}
