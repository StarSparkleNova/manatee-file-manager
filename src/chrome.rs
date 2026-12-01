//! Window chrome: tabs, toolbar, sidebar, information panel and status bar.

use std::path::{Path, PathBuf};

use eframe::egui::{
    self, Align, Align2, Color32, Context, FontFamily, FontId, Frame, Layout, Margin, Pos2, Rect,
    RichText, Rounding, Sense, Stroke, TextEdit, TopBottomPanel, Ui, Vec2,
};

use crate::app::{Action, ManateeApp, PathEdit};
use crate::config::ViewMode;
use crate::fs as fsu;
use crate::icons::IconCache;
use crate::theme::Theme;
use crate::widgets::{self, FallbackIcon};

// ---------------------------------------------------------------------------
// Tab strip
// ---------------------------------------------------------------------------

impl ManateeApp {
    /// Render the tab strip (tabs, new-tab button, window menu).
    pub fn render_tab_bar(&mut self, ctx: &Context) {
        let theme = self.theme.clone();
        let mut actions: Vec<Action> = Vec::new();
        let active = self.active_tab;
        let tabs: Vec<(u64, String, bool, PathBuf)> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(index, tab)| {
                let path = tab
                    .panes
                    .first()
                    .map(|pane| pane.path.clone())
                    .unwrap_or_else(|| PathBuf::from("/"));
                (tab.id, tab.title(), index == active, path)
            })
            .collect();
        let current = self
            .active_pane()
            .map(|pane| pane.path.clone())
            .unwrap_or_else(|| dirs::home_dir().unwrap_or_else(|| PathBuf::from("/")));
        let mut show_hidden = self.config.show_hidden;
        let mut show_sidebar = self.config.show_sidebar;
        let mut show_info = self.config.show_info;
        let dragging = self.ui.drag.is_some();
        let pane_view = self.active_pane().map(|pane| pane.view);
        let split = self
            .active_tab()
            .map(|tab| tab.panes.len() > 1)
            .unwrap_or(false);
        let icons = &mut self.icons;
        let mut self_drop_targets: Vec<crate::app::DropTarget> = Vec::new();

        TopBottomPanel::top("manatee-tabs")
            .exact_height(38.0)
            .frame(Frame::none().fill(theme.bg).inner_margin(Margin {
                left: 6.0,
                right: 6.0,
                top: 3.0,
                bottom: 0.0,
            }))
            .show(ctx, |ui| {
                let strip = ui.max_rect();
                let _ = &mut self_drop_targets;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let mut close_request: Option<u64> = None;
                    let mut activate: Option<usize> = None;
                    // Tabs scroll horizontally so a long row never pushes the
                    // controls off-screen. Reserve room for the trailing buttons.
                    let reserved = 150.0;
                    let scroll_w = (ui.available_width() - reserved).max(120.0);
                    let scroll = egui::ScrollArea::horizontal()
                        .auto_shrink([true, false])
                        .max_width(scroll_w)
                        .max_height(30.0)
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            for (index, (id, title, is_active, tab_path)) in tabs.iter().enumerate()
                            {
                                let (response, close) =
                                    tab_item(ui, &theme, *id, title, *is_active);
                                if dragging {
                                    if response.hovered() {
                                        ui.painter().rect_stroke(
                                            response.rect,
                                            Rounding::same(9.0),
                                            Stroke::new(2.0, theme.accent),
                                        );
                                    }
                                    self_drop_targets.push(crate::app::DropTarget {
                                        rect: response.rect,
                                        path: tab_path.clone(),
                                        kind: crate::app::DropKind::Tab,
                                        tab: Some(*id),
                                    });
                                }
                                if close.clicked() {
                                    close_request = Some(*id);
                                } else if response.clicked() {
                                    activate = Some(index);
                                }
                                if response.middle_clicked() {
                                    close_request = Some(*id);
                                }
                                if close.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                response.context_menu(|ui| {
                                    if ui.button("New Tab").clicked() {
                                        actions.push(Action::NewTab(current.clone()));
                                        ui.close_menu();
                                    }
                                    if ui.button("Duplicate Tab").clicked() {
                                        actions.push(Action::DuplicateTab(*id));
                                        ui.close_menu();
                                    }
                                    ui.separator();
                                    if ui.button("Close Tab").clicked() {
                                        actions.push(Action::CloseTab(*id));
                                        ui.close_menu();
                                    }
                                    if ui.button("Close Other Tabs").clicked() {
                                        actions.push(Action::CloseOtherTabs(*id));
                                        ui.close_menu();
                                    }
                                });
                            }
                        });
                    let _ = scroll;
                    if let Some(index) = activate {
                        actions.push(Action::ActivateTab(index));
                    }
                    if let Some(id) = close_request {
                        actions.push(Action::CloseTab(id));
                    }

                    ui.add_space(2.0);
                    if widgets::icon_button(
                        ui,
                        icons,
                        &theme,
                        "tab-new",
                        FallbackIcon::Plus,
                        15.0,
                        true,
                        false,
                        "New tab (Ctrl+T)",
                    )
                    .clicked()
                    {
                        actions.push(Action::NewTab(current.clone()));
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.menu_button(RichText::new("☰").size(16.0), |ui| {
                            ui.set_min_width(220.0);
                            if ui.button("New Tab").clicked() {
                                actions.push(Action::NewTab(current.clone()));
                                ui.close_menu();
                            }
                            if ui.button("New Window").clicked() {
                                actions.push(Action::NewWindow(current.clone()));
                                ui.close_menu();
                            }
                            if ui.button("New Folder…").clicked() {
                                actions.push(Action::NewFolder(current.clone()));
                                ui.close_menu();
                            }
                            if ui.button("New File…").clicked() {
                                actions.push(Action::NewFile(current.clone()));
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui.checkbox(&mut show_hidden, "Show Hidden Files").changed() {
                                actions.push(Action::ToggleHidden);
                            }
                            if ui.checkbox(&mut show_sidebar, "Show Sidebar").changed() {
                                actions.push(Action::ToggleSidebar);
                            }
                            if ui
                                .checkbox(&mut show_info, "Show Information Panel")
                                .changed()
                            {
                                actions.push(Action::ToggleInfo);
                            }
                            ui.separator();
                            if let Some(view) = pane_view {
                                if ui
                                    .selectable_label(view == ViewMode::Icons, "Icons View")
                                    .clicked()
                                {
                                    actions.push(Action::SetView(ViewMode::Icons));
                                    ui.close_menu();
                                }
                                if ui
                                    .selectable_label(view == ViewMode::Details, "Details View")
                                    .clicked()
                                {
                                    actions.push(Action::SetView(ViewMode::Details));
                                    ui.close_menu();
                                }
                            }
                            if ui.selectable_label(split, "Split View").clicked() {
                                actions.push(Action::ToggleSplit);
                                ui.close_menu();
                            }
                            if ui.button("Reload").clicked() {
                                actions.push(Action::Refresh);
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui.button("Settings…").clicked() {
                                actions.push(Action::ShowSettings);
                                ui.close_menu();
                            }
                            if ui.button("Keyboard Shortcuts").clicked() {
                                actions.push(Action::ShowShortcuts);
                                ui.close_menu();
                            }
                            if ui.button("About Manatee").clicked() {
                                actions.push(Action::ShowAbout);
                                ui.close_menu();
                            }
                        });
                    });
                });
                // Signature brand rule under the tab strip.
                ui.painter().rect_filled(
                    Rect::from_min_size(
                        Pos2::new(strip.left(), strip.bottom() - 2.0),
                        Vec2::new(strip.width(), 2.0),
                    ),
                    Rounding::same(1.0),
                    theme.brand,
                );
            });

        self.ui.drop_targets.extend(self_drop_targets);
        self.pending.extend(actions);
    }
} // impl ManateeApp

/// A single tab pill; returns (tab response, close-button response).
fn tab_item(
    ui: &mut Ui,
    theme: &Theme,
    id: u64,
    title: &str,
    active: bool,
) -> (egui::Response, egui::Response) {
    let font = FontId::new(12.5, FontFamily::Proportional);
    let text_width = ui
        .fonts(|f| {
            f.layout_no_wrap(title.to_string(), font.clone(), theme.text)
                .size()
                .x
        })
        .min(190.0);
    let width = (text_width + 52.0).max(96.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 30.0), Sense::click());
    let rounding = Rounding::same(9.0);
    let fill = if active {
        theme.tab_active
    } else if response.hovered() {
        theme.hover
    } else {
        theme.tab_inactive
    };
    ui.painter().rect_filled(rect, rounding, fill);
    if active {
        ui.painter()
            .rect_stroke(rect, rounding, Stroke::new(1.0, theme.brand));
        // Brand dot marks the active tab.
        ui.painter().circle_filled(
            Pos2::new(rect.left() + 11.0, rect.center().y),
            3.0,
            theme.accent,
        );
    }
    let text_rect = Rect::from_min_max(
        Pos2::new(rect.left() + (if active { 20.0 } else { 12.0 }), rect.top()),
        Pos2::new(rect.right() - 28.0, rect.bottom()),
    );
    widgets::paint_elided(
        ui.painter(),
        text_rect,
        title,
        font,
        if active { theme.text } else { theme.dim },
        Align2::LEFT_CENTER,
    );

    let close_rect = Rect::from_center_size(
        Pos2::new(rect.right() - 15.0, rect.center().y),
        Vec2::splat(19.0),
    );
    let close = ui.interact(close_rect, ui.id().with(("tab-close", id)), Sense::click());
    if close.hovered() {
        ui.painter()
            .rect_filled(close_rect, Rounding::same(6.0), theme.selection_strong);
    }
    let color = if close.hovered() {
        theme.text
    } else {
        theme.faint
    };
    let stroke = Stroke::new(1.4, color);
    let inner = close_rect.shrink(6.0);
    ui.painter()
        .line_segment([inner.left_top(), inner.right_bottom()], stroke);
    ui.painter()
        .line_segment([inner.right_top(), inner.left_bottom()], stroke);

    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    (response, close)
}

// ---------------------------------------------------------------------------
// Toolbar
// ---------------------------------------------------------------------------

impl ManateeApp {
    /// Render the navigation/search/breadcrumb toolbar.
    pub fn render_toolbar(&mut self, ctx: &Context) {
        let theme = self.theme.clone();
        let Some(pane) = self.active_pane() else {
            return;
        };
        let pane_id = pane.id;
        let path = pane.path.clone();
        let can_back = pane.hist_pos > 0;
        let can_forward = pane.hist_pos + 1 < pane.history.len();
        let mut actions: Vec<Action> = Vec::new();
        let mut path_edit = self.ui.path_edit.take();
        let icons = &mut self.icons;
        let dragging = self.ui.drag.is_some();
        let mut crumb_drops: Vec<crate::app::DropTarget> = Vec::new();

        TopBottomPanel::top("manatee-toolbar")
            .exact_height(46.0)
            .frame(Frame::none().fill(theme.toolbar).inner_margin(Margin {
                left: 8.0,
                right: 8.0,
                top: 8.0,
                bottom: 8.0,
            }))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if widgets::icon_button(
                        ui,
                        icons,
                        &theme,
                        "go-previous",
                        FallbackIcon::Back,
                        16.0,
                        can_back,
                        false,
                        "Back (Alt+Left)",
                    )
                    .clicked()
                    {
                        actions.push(Action::Back(pane_id));
                    }
                    if widgets::icon_button(
                        ui,
                        icons,
                        &theme,
                        "go-next",
                        FallbackIcon::Forward,
                        16.0,
                        can_forward,
                        false,
                        "Forward (Alt+Right)",
                    )
                    .clicked()
                    {
                        actions.push(Action::Forward(pane_id));
                    }
                    if widgets::icon_button(
                        ui,
                        icons,
                        &theme,
                        "go-up",
                        FallbackIcon::Up,
                        16.0,
                        !fsu::is_trash_path(&path) || dirs::home_dir().is_some(),
                        false,
                        "Up (Alt+Up)",
                    )
                    .clicked()
                    {
                        actions.push(Action::Up(pane_id));
                    }
                    if widgets::icon_button(
                        ui,
                        icons,
                        &theme,
                        "edit-find",
                        FallbackIcon::Search,
                        16.0,
                        true,
                        self.ui.show_search,
                        "Search this folder (Ctrl+F)",
                    )
                    .clicked()
                    {
                        actions.push(Action::ToggleSearch);
                    }
                    ui.add_space(4.0);

                    let bar_width = ui.available_width().max(120.0);
                    let (bar_rect, bar_response) =
                        ui.allocate_exact_size(Vec2::new(bar_width, 30.0), Sense::click());
                    ui.painter()
                        .rect_filled(bar_rect, Rounding::same(10.0), theme.view_alt);
                    ui.painter().rect_stroke(
                        bar_rect,
                        Rounding::same(10.0),
                        Stroke::new(1.0, theme.border_soft),
                    );

                    if let Some(edit) = &mut path_edit {
                        let inner = bar_rect.shrink2(Vec2::new(6.0, 3.0));
                        let response = ui
                            .scope_builder(
                                egui::UiBuilder::new()
                                    .max_rect(inner)
                                    .layout(Layout::left_to_right(Align::Center)),
                                |ui| {
                                    let response = ui.add_sized(
                                        [inner.width() - 4.0, 22.0],
                                        TextEdit::singleline(&mut edit.text)
                                            .font(FontId::new(12.5, FontFamily::Proportional))
                                            .frame(false)
                                            .hint_text("Enter a path…"),
                                    );
                                    if edit.focus {
                                        response.request_focus();
                                        edit.focus = false;
                                    }
                                    response
                                },
                            )
                            .inner;
                        if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            let target = expand_path(edit.text.trim(), &path);
                            actions.push(Action::Navigate {
                                pane: pane_id,
                                path: target,
                                push: true,
                            });
                            path_edit = None;
                        } else if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            path_edit = None;
                        }
                    } else {
                        if bar_response.double_clicked() {
                            path_edit = Some(PathEdit {
                                text: path.display().to_string(),
                                focus: true,
                            });
                        }
                        if bar_response.secondary_clicked() {
                            actions.push(Action::CopyText(path.display().to_string()));
                        }
                        if bar_response.hovered() {
                            bar_response.clone().on_hover_text(
                            "Click a folder to navigate — double-click the bar to edit the path",
                        );
                        }
                        let inner = bar_rect.shrink2(Vec2::new(7.0, 2.0));
                        ui.scope_builder(
                            egui::UiBuilder::new()
                                .max_rect(inner)
                                .layout(Layout::left_to_right(Align::Center)),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 1.0;
                                let segments = breadcrumb_segments(&path);
                                for (index, (label, target)) in segments.iter().enumerate() {
                                    if index > 0 {
                                        ui.label(RichText::new("›").size(12.0).color(theme.faint));
                                    }
                                    let selected = index + 1 == segments.len();
                                    let button = egui::Button::new(
                                        RichText::new(label).size(12.5).color(if selected {
                                            theme.text
                                        } else {
                                            theme.dim
                                        }),
                                    )
                                    .frame(false)
                                    .fill(Color32::TRANSPARENT);
                                    let response = ui.add(button);
                                    if dragging {
                                        if response.hovered() {
                                            ui.painter().rect_stroke(
                                                response.rect,
                                                Rounding::same(6.0),
                                                Stroke::new(2.0, theme.accent),
                                            );
                                        }
                                        crumb_drops.push(crate::app::DropTarget {
                                            rect: response.rect,
                                            path: target.clone(),
                                            kind: crate::app::DropKind::Crumb,
                                            tab: None,
                                        });
                                    }
                                    if response.clicked() {
                                        actions.push(Action::Navigate {
                                            pane: pane_id,
                                            path: target.clone(),
                                            push: true,
                                        });
                                    }
                                }
                            },
                        );
                    }
                });
            });

        self.ui.path_edit = path_edit;
        self.ui.drop_targets.extend(crumb_drops);
        self.pending.extend(actions);
    }
} // impl ManateeApp

impl ManateeApp {
    /// Render the toggleable search row below the toolbar.
    pub fn render_search_row(&mut self, ctx: &Context) {
        if !self.ui.show_search {
            return;
        }
        let theme = self.theme.clone();
        let Some(pane) = self.active_pane() else {
            return;
        };
        let pane_id = pane.id;
        let mut filter = pane.filter.clone();
        let mut actions: Vec<Action> = Vec::new();
        let mut close = false;
        let focus = std::mem::take(&mut self.ui.search_focus);

        TopBottomPanel::top("manatee-search-row")
            .exact_height(38.0)
            .frame(Frame::none().fill(theme.toolbar).inner_margin(Margin {
                left: 8.0,
                right: 8.0,
                top: 4.0,
                bottom: 4.0,
            }))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let (rect, _) = ui
                        .allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::hover());
                    ui.painter()
                        .rect_filled(rect, Rounding::same(9.0), theme.view_alt);
                    ui.painter().rect_stroke(
                        rect,
                        Rounding::same(9.0),
                        Stroke::new(1.0, theme.border_soft),
                    );
                    let icon_rect = Rect::from_center_size(
                        Pos2::new(rect.left() + 14.0, rect.center().y),
                        Vec2::splat(14.0),
                    );
                    widgets::paint_fallback(
                        ui.painter(),
                        icon_rect,
                        FallbackIcon::Search,
                        theme.faint,
                    );
                    let edit_rect = Rect::from_min_max(
                        Pos2::new(rect.left() + 28.0, rect.top() + 3.0),
                        Pos2::new(rect.right() - 30.0, rect.bottom() - 3.0),
                    );
                    let response = ui
                        .scope_builder(
                            egui::UiBuilder::new()
                                .max_rect(edit_rect)
                                .layout(Layout::left_to_right(Align::Center)),
                            |ui| {
                                let response = ui.add_sized(
                                    [edit_rect.width(), 22.0],
                                    TextEdit::singleline(&mut filter)
                                        .font(FontId::new(12.5, FontFamily::Proportional))
                                        .frame(false)
                                        .hint_text("Search this folder (glob: *.rs, photo?.png)"),
                                );
                                if focus {
                                    response.request_focus();
                                }
                                response
                            },
                        )
                        .inner;
                    if response.changed() {
                        if let Some(pane) = self.pane_by_id_mut(pane_id) {
                            pane.filter = filter.clone();
                        }
                    }
                    if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        if filter.trim().is_empty() {
                            actions.push(Action::ClearSearch(pane_id));
                        } else {
                            actions.push(Action::StartSearch {
                                pane: pane_id,
                                query: filter.clone(),
                            });
                        }
                        close = true;
                    }
                    if response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        actions.push(Action::ClearSearch(pane_id));
                        close = true;
                    }
                    let clear_rect = Rect::from_center_size(
                        Pos2::new(rect.right() - 16.0, rect.center().y),
                        Vec2::splat(18.0),
                    );
                    let clear =
                        ui.interact(clear_rect, ui.id().with("clear-search-row"), Sense::click());
                    if clear.hovered() {
                        ui.painter().rect_filled(
                            clear_rect,
                            Rounding::same(6.0),
                            theme.selection_strong,
                        );
                    }
                    let stroke = Stroke::new(1.2, theme.faint);
                    let x = clear_rect.shrink(6.0);
                    ui.painter()
                        .line_segment([x.left_top(), x.right_bottom()], stroke);
                    ui.painter()
                        .line_segment([x.right_top(), x.left_bottom()], stroke);
                    if clear.clicked() {
                        if let Some(pane) = self.pane_by_id_mut(pane_id) {
                            pane.filter.clear();
                        }
                        actions.push(Action::ClearSearch(pane_id));
                    }
                });
            });

        if close {
            self.ui.show_search = false;
        }
        self.pending.extend(actions);
    }
} // impl ManateeApp

/// Split a path into clickable breadcrumb segments.
fn breadcrumb_segments(path: &Path) -> Vec<(String, PathBuf)> {
    if fsu::is_trash_path(path) {
        return vec![("Trash".to_string(), path.to_path_buf())];
    }
    let mut segments = Vec::new();
    let home = dirs::home_dir();
    let mut base = PathBuf::from("/");
    if let Some(home) = &home {
        if let Ok(rest) = path.strip_prefix(home) {
            segments.push(("Home".to_string(), home.clone()));
            for component in rest.components() {
                base = home.join(component);
                segments.push((
                    component.as_os_str().to_string_lossy().into_owned(),
                    base.clone(),
                ));
            }
            return segments;
        }
    }
    segments.push(("File System".to_string(), base.clone()));
    for component in path.components() {
        let text = component.as_os_str().to_string_lossy().into_owned();
        if text == "/" || text.is_empty() {
            continue;
        }
        base = base.join(&text);
        segments.push((text, base.clone()));
    }
    segments
}

fn expand_path(text: &str, current: &Path) -> PathBuf {
    if text == "~" {
        return dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));
    }
    if let Some(rest) = text.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    let path = PathBuf::from(text);
    if path.is_absolute() {
        path
    } else {
        current.join(path)
    }
}

// ---------------------------------------------------------------------------
// Sidebar
// ---------------------------------------------------------------------------

impl ManateeApp {
    /// Render the places sidebar (places, bookmarks, recent, devices).
    pub fn render_sidebar(&mut self, ctx: &Context) {
        if !self.config.show_sidebar {
            return;
        }
        let theme = self.theme.clone();
        let mut actions: Vec<Action> = Vec::new();
        let active_path = self.active_pane().map(|pane| pane.path.clone());
        let pane_id = self.active_pane().map(|pane| pane.id).unwrap_or(0);
        let bookmarks = self.config.bookmarks.clone();
        let recent = if self.config.show_recent {
            self.config.recent.clone()
        } else {
            Vec::new()
        };
        let mounts = self.mounts.clone();
        let trash_count = self.trash_count;
        let width = self.config.sidebar_width;
        let dragging = self.ui.drag.clone();
        let icons = &mut self.icons;
        let mut drops: Vec<crate::app::DropTarget> = Vec::new();

        let panel = egui::SidePanel::left("manatee-sidebar")
            .resizable(true)
            .default_width(width)
            .width_range(156.0..=400.0)
            .frame(Frame::none().fill(theme.sidebar).inner_margin(Margin {
                left: 8.0,
                right: 8.0,
                top: 8.0,
                bottom: 6.0,
            }))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        widgets::section_label(ui, "Places", theme.accent);
                        let places = [
                            ("Home", dirs::home_dir(), "user-home", FallbackIcon::Home),
                            (
                                "Desktop",
                                dirs::home_dir().map(|h| h.join("Desktop")),
                                "user-desktop",
                                FallbackIcon::Folder,
                            ),
                            (
                                "Documents",
                                dirs::home_dir().map(|h| h.join("Documents")),
                                "folder-documents",
                                FallbackIcon::Folder,
                            ),
                            (
                                "Downloads",
                                dirs::home_dir().map(|h| h.join("Downloads")),
                                "folder-download",
                                FallbackIcon::Folder,
                            ),
                            (
                                "Music",
                                dirs::home_dir().map(|h| h.join("Music")),
                                "folder-music",
                                FallbackIcon::Folder,
                            ),
                            (
                                "Pictures",
                                dirs::home_dir().map(|h| h.join("Pictures")),
                                "folder-pictures",
                                FallbackIcon::Folder,
                            ),
                            (
                                "Videos",
                                dirs::home_dir().map(|h| h.join("Videos")),
                                "folder-videos",
                                FallbackIcon::Folder,
                            ),
                        ];
                        for (label, path, icon, fallback) in places {
                            let Some(path) = path.filter(|p| p.is_dir()) else {
                                continue;
                            };
                            let selected = active_path.as_deref() == Some(path.as_path());
                            let response = sidebar_row(
                                ui, icons, &theme, icon, fallback, label, selected, None,
                            );
                            register_sidebar_drop(&response, &path, &dragging, ui, &mut drops);
                            if response.clicked() {
                                actions.push(Action::Navigate {
                                    pane: pane_id,
                                    path: path.clone(),
                                    push: true,
                                });
                            }
                            response.context_menu(|ui| {
                                if ui.button("Open in New Tab").clicked() {
                                    actions.push(Action::OpenInNewTab(path.clone()));
                                    ui.close_menu();
                                }
                                if ui.button("Open in Terminal").clicked() {
                                    actions.push(Action::OpenTerminal(path.clone()));
                                    ui.close_menu();
                                }
                            });
                        }

                        let trash = PathBuf::from(fsu::TRASH_URI);
                        let selected = active_path.as_deref() == Some(trash.as_path());
                        let response = sidebar_row(
                            ui,
                            icons,
                            &theme,
                            "user-trash",
                            FallbackIcon::Trash,
                            "Trash",
                            selected,
                            if trash_count > 0 {
                                Some(trash_count.to_string())
                            } else {
                                None
                            },
                        );
                        register_sidebar_drop(&response, &trash, &dragging, ui, &mut drops);
                        if response.clicked() {
                            actions.push(Action::Navigate {
                                pane: pane_id,
                                path: trash.clone(),
                                push: true,
                            });
                        }
                        response.context_menu(|ui| {
                            if ui.button("Empty Trash…").clicked() {
                                actions.push(Action::EmptyTrash);
                                ui.close_menu();
                            }
                        });

                        ui.horizontal(|ui| {
                            widgets::section_label(ui, "Bookmarks", theme.accent);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if widgets::icon_button(
                                    ui,
                                    icons,
                                    &theme,
                                    "list-add",
                                    FallbackIcon::Plus,
                                    12.0,
                                    true,
                                    false,
                                    "Bookmark the current folder",
                                )
                                .clicked()
                                {
                                    if let Some(path) = active_path.clone() {
                                        actions.push(Action::AddBookmark(path));
                                    }
                                }
                            });
                        });
                        if bookmarks.is_empty() {
                            ui.add_space(2.0);
                            ui.label(
                                RichText::new("Right-click a folder to bookmark it")
                                    .size(11.0)
                                    .color(theme.faint),
                            );
                        }
                        for bookmark in &bookmarks {
                            let selected = active_path.as_deref() == Some(bookmark.path.as_path());
                            let response = sidebar_row(
                                ui,
                                icons,
                                &theme,
                                "bookmark",
                                FallbackIcon::Bookmark,
                                &bookmark.name,
                                selected,
                                None,
                            );
                            register_sidebar_drop(
                                &response,
                                &bookmark.path,
                                &dragging,
                                ui,
                                &mut drops,
                            );
                            if response.clicked() {
                                actions.push(Action::Navigate {
                                    pane: pane_id,
                                    path: bookmark.path.clone(),
                                    push: true,
                                });
                            }
                            response.context_menu(|ui| {
                                if ui.button("Open in New Tab").clicked() {
                                    actions.push(Action::OpenInNewTab(bookmark.path.clone()));
                                    ui.close_menu();
                                }
                                if ui.button("Rename Bookmark…").clicked() {
                                    actions.push(Action::AddBookmark(bookmark.path.clone()));
                                    ui.close_menu();
                                }
                                if ui.button("Remove Bookmark").clicked() {
                                    actions.push(Action::RemoveBookmark(bookmark.path.clone()));
                                    ui.close_menu();
                                }
                            });
                        }

                        if !recent.is_empty() {
                            widgets::section_label(ui, "Recent", theme.accent);
                            for path in recent.iter().take(8) {
                                if !path.is_dir() {
                                    continue;
                                }
                                let label = path
                                    .file_name()
                                    .map(|n| n.to_string_lossy().into_owned())
                                    .unwrap_or_else(|| path.display().to_string());
                                let selected = active_path.as_deref() == Some(path.as_path());
                                let response = sidebar_row(
                                    ui,
                                    icons,
                                    &theme,
                                    "document-open-recent",
                                    FallbackIcon::Clock,
                                    &label,
                                    selected,
                                    None,
                                );
                                register_sidebar_drop(&response, path, &dragging, ui, &mut drops);
                                if response.clicked() {
                                    actions.push(Action::Navigate {
                                        pane: pane_id,
                                        path: path.clone(),
                                        push: true,
                                    });
                                }
                                response.context_menu(|ui| {
                                    if ui.button("Open in New Tab").clicked() {
                                        actions.push(Action::OpenInNewTab(path.clone()));
                                        ui.close_menu();
                                    }
                                    if ui.button("Remove from Recent").clicked() {
                                        actions.push(Action::ForgetRecent(path.clone()));
                                        ui.close_menu();
                                    }
                                });
                            }
                        }

                        widgets::section_label(ui, "Devices", theme.accent);
                        let mut shown = 0;
                        for mount in &mounts {
                            if mount.path == Path::new("/") {
                                continue;
                            }
                            shown += 1;
                            let selected = active_path
                                .as_ref()
                                .map(|p| p.starts_with(&mount.path))
                                .unwrap_or(false);
                            let fallback = if mount.network {
                                FallbackIcon::Network
                            } else {
                                FallbackIcon::Drive
                            };
                            let response = sidebar_row(
                                ui,
                                icons,
                                &theme,
                                &mount.icon,
                                fallback,
                                &mount.label,
                                selected,
                                None,
                            );
                            register_sidebar_drop(
                                &response,
                                &mount.path,
                                &dragging,
                                ui,
                                &mut drops,
                            );
                            if response.clicked() {
                                actions.push(Action::Navigate {
                                    pane: pane_id,
                                    path: mount.path.clone(),
                                    push: true,
                                });
                            }
                            response.context_menu(|ui| {
                                if ui.button("Open").clicked() {
                                    actions.push(Action::Navigate {
                                        pane: pane_id,
                                        path: mount.path.clone(),
                                        push: true,
                                    });
                                    ui.close_menu();
                                }
                                if mount.removable && ui.button("Eject").clicked() {
                                    actions.push(Action::Eject(mount.clone()));
                                    ui.close_menu();
                                }
                            });
                        }
                        if shown == 0 {
                            ui.add_space(2.0);
                            ui.label(
                                RichText::new("No removable devices")
                                    .size(11.0)
                                    .color(theme.faint),
                            );
                        }
                        let response = sidebar_row(
                            ui,
                            icons,
                            &theme,
                            "network-workgroup",
                            FallbackIcon::Network,
                            "Connect to Server…",
                            false,
                            None,
                        );
                        if response.clicked() {
                            actions.push(Action::ConnectServer);
                        }
                    });
            });

        let actual = panel.response.rect.width();
        if (actual - self.config.sidebar_width).abs() > 0.5 {
            self.config.sidebar_width = actual;
            self.config_dirty = true;
        }

        self.ui.drop_targets.extend(drops);
        self.pending.extend(actions);
    }
} // impl ManateeApp

/// Register a sidebar row as a drop target and paint hover feedback.
fn register_sidebar_drop(
    response: &egui::Response,
    path: &Path,
    dragging: &Option<crate::app::DragState>,
    ui: &mut Ui,
    drops: &mut Vec<crate::app::DropTarget>,
) {
    if dragging.is_some() {
        if response.hovered() {
            ui.painter().rect_filled(
                response.rect,
                Rounding::same(10.0),
                Color32::from_rgba_unmultiplied(44, 194, 190, 60),
            );
        }
        drops.push(crate::app::DropTarget {
            rect: response.rect,
            path: path.to_path_buf(),
            kind: crate::app::DropKind::Sidebar,
            tab: None,
        });
    }
}

/// One clickable sidebar row with an icon badge and optional count.
fn sidebar_row(
    ui: &mut Ui,
    icons: &mut IconCache,
    theme: &Theme,
    icon_name: &str,
    fallback: FallbackIcon,
    label: &str,
    selected: bool,
    badge: Option<String>,
) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::click());
    let rounding = Rounding::same(10.0);
    if selected {
        ui.painter()
            .rect_filled(rect, rounding, theme.selection_strong);
        ui.painter()
            .rect_stroke(rect, rounding, Stroke::new(1.0, theme.brand));
    } else if response.hovered() {
        ui.painter().rect_filled(rect, rounding, theme.hover);
    }
    // Rounded badge behind the icon gives the sidebar its own rhythm.
    let icon_badge = Rect::from_center_size(
        Pos2::new(rect.left() + 17.0, rect.center().y),
        Vec2::splat(22.0),
    );
    ui.painter().rect_filled(
        icon_badge,
        Rounding::same(7.0),
        if selected {
            theme.brand
        } else {
            theme.brand_soft
        },
    );
    let icon_rect = Rect::from_center_size(icon_badge.center(), Vec2::splat(15.0));
    match icons.icon(ui.ctx(), icon_name, 15.0, None) {
        Some(texture) => {
            ui.painter().image(
                texture.id(),
                icon_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        None => widgets::paint_fallback(
            ui.painter(),
            icon_rect,
            fallback,
            if selected { Color32::WHITE } else { theme.dim },
        ),
    }
    let badge_width = badge
        .as_ref()
        .map(|text| {
            ui.fonts(|f| {
                f.layout_no_wrap(
                    text.clone(),
                    FontId::new(10.5, FontFamily::Proportional),
                    theme.faint,
                )
                .size()
                .x
            }) + 14.0
        })
        .unwrap_or(0.0);
    let text_rect = Rect::from_min_max(
        Pos2::new(rect.left() + 32.0, rect.top()),
        Pos2::new(rect.right() - badge_width - 6.0, rect.bottom()),
    );
    widgets::paint_elided(
        ui.painter(),
        text_rect,
        label,
        FontId::new(12.5, FontFamily::Proportional),
        if selected { theme.text } else { theme.dim },
        Align2::LEFT_CENTER,
    );
    if let Some(badge) = badge {
        let badge_rect = Rect::from_min_max(
            Pos2::new(rect.right() - badge_width, rect.top()),
            Pos2::new(rect.right() - 6.0, rect.bottom()),
        );
        widgets::paint_elided(
            ui.painter(),
            badge_rect,
            &badge,
            FontId::new(10.5, FontFamily::Proportional),
            theme.faint,
            Align2::RIGHT_CENTER,
        );
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

// ---------------------------------------------------------------------------
// Information panel
// ---------------------------------------------------------------------------

impl ManateeApp {
    /// Render the information panel for the current selection.
    pub fn render_info(&mut self, ctx: &Context) {
        if !self.config.show_info {
            return;
        }
        // On a cramped window the information panel would squeeze the file view
        // too much, so it steps aside until there is room again.
        if ctx.screen_rect().width() < 1000.0 {
            return;
        }
        let theme = self.theme.clone();
        let width = self.config.info_width;
        let mut actions: Vec<Action> = Vec::new();
        let selected = self
            .active_pane()
            .map(|pane| pane.selected_entries())
            .unwrap_or_default();
        let pane_info = self.active_pane().map(|pane| {
            (
                pane.path.clone(),
                pane.entries.len(),
                pane.selected.len(),
                pane.free,
            )
        });
        let icons = &mut self.icons;
        let show_thumbnails = self.config.show_thumbnails;
        let mut close = false;

        let panel = egui::SidePanel::right("manatee-info")
            .resizable(true)
            .default_width(width)
            .width_range(230.0..=520.0)
            .frame(Frame::none().fill(theme.sidebar).inner_margin(Margin {
                left: 10.0,
                right: 10.0,
                top: 8.0,
                bottom: 8.0,
            }))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Details")
                            .size(13.0)
                            .family(FontFamily::Name("bold".into()))
                            .color(theme.text),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::icon_button(
                            ui,
                            icons,
                            &theme,
                            "window-close",
                            FallbackIcon::Close,
                            11.0,
                            true,
                            false,
                            "Hide information panel",
                        )
                        .clicked()
                        {
                            close = true;
                        }
                    });
                });
                ui.add_space(6.0);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if selected.is_empty() {
                            let Some((path, count, _, free)) = &pane_info else {
                                return;
                            };
                            let (_, icon_area) =
                                ui.allocate_space(Vec2::new(ui.available_width(), 92.0));
                            let centered = Rect::from_center_size(
                                Pos2::new(icon_area.center().x, icon_area.center().y),
                                Vec2::splat(64.0),
                            );
                            match icons.icon(ui.ctx(), "folder", 64.0, None) {
                                Some(texture) => {
                                    ui.painter().image(
                                        texture.id(),
                                        centered,
                                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                        Color32::WHITE,
                                    );
                                }
                                None => widgets::paint_fallback(
                                    ui.painter(),
                                    centered,
                                    FallbackIcon::Folder,
                                    theme.dim,
                                ),
                            }
                            ui.add_space(4.0);
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    RichText::new(fsu::path_title(path))
                                        .size(14.0)
                                        .color(theme.text)
                                        .family(FontFamily::Name("bold".into())),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "{} · {}",
                                        pluralize(*count, "item"),
                                        fsu::format_size(
                                            free.as_ref().map(|(_, total)| *total).unwrap_or(0)
                                        )
                                    ))
                                    .size(11.5)
                                    .color(theme.dim),
                                );
                            });
                            ui.add_space(10.0);
                            info_row(ui, &theme, "Location", &fsu::display_path(path));
                            if let Some((free, total)) = free {
                                info_row(ui, &theme, "Free space", &fsu::format_size(*free));
                                info_row(ui, &theme, "Capacity", &fsu::format_size(*total));
                            }
                            return;
                        }

                        if selected.len() == 1 {
                            let entry = &selected[0];
                            let thumb_size = 148u32;
                            let texture = if show_thumbnails && !entry.is_dir {
                                icons
                                    .thumbs
                                    .get(ui.ctx(), &entry.path, entry.modified, thumb_size)
                            } else {
                                None
                            };
                            let (_, area) =
                                ui.allocate_space(Vec2::new(ui.available_width(), 150.0));
                            let preview = Rect::from_center_size(
                                Pos2::new(area.center().x, area.center().y),
                                Vec2::splat(140.0),
                            );
                            ui.painter()
                                .rect_filled(preview, Rounding::same(6.0), theme.view_alt);
                            if let Some(texture) = texture {
                                let size = texture.size_vec2();
                                let scale = (preview.width() / size.x)
                                    .min(preview.height() / size.y)
                                    .min(1.0);
                                let draw = Rect::from_center_size(preview.center(), size * scale);
                                ui.painter().image(
                                    texture.id(),
                                    draw,
                                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                    Color32::WHITE,
                                );
                            } else {
                                let icon_rect =
                                    Rect::from_center_size(preview.center(), Vec2::splat(72.0));
                                match icons.file_icon(ui.ctx(), entry, 72.0, None) {
                                    Some(texture) => {
                                        ui.painter().image(
                                            texture.id(),
                                            icon_rect,
                                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                            Color32::WHITE,
                                        );
                                    }
                                    None => widgets::paint_fallback(
                                        ui.painter(),
                                        icon_rect,
                                        if entry.is_dir {
                                            FallbackIcon::Folder
                                        } else {
                                            FallbackIcon::File
                                        },
                                        theme.dim,
                                    ),
                                }
                            }
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(&entry.name)
                                    .size(14.0)
                                    .family(FontFamily::Name("bold".into()))
                                    .color(theme.text),
                            );
                            ui.add_space(2.0);
                            ui.label(RichText::new(&entry.type_name).size(11.5).color(theme.dim));
                            ui.add_space(8.0);
                            widgets::separator(ui, theme.border_soft);
                            ui.add_space(6.0);
                            info_row(
                                ui,
                                &theme,
                                "Size",
                                &if entry.is_dir {
                                    "—".to_string()
                                } else {
                                    fsu::format_size(entry.size)
                                },
                            );
                            if let Some(modified) = entry.modified {
                                info_row(ui, &theme, "Modified", &fsu::format_datetime(modified));
                            }
                            info_row(ui, &theme, "Location", &entry.parent_display());
                            if let Ok(meta) = std::fs::metadata(&entry.path) {
                                info_row(
                                    ui,
                                    &theme,
                                    "Permissions",
                                    &fsu::permissions_string(&meta),
                                );
                                info_row(ui, &theme, "Owner", &fsu::owner_name(&meta));
                            }
                            if entry.is_symlink {
                                if let Ok(target) = std::fs::read_link(&entry.path) {
                                    info_row(
                                        ui,
                                        &theme,
                                        "Link target",
                                        &target.display().to_string(),
                                    );
                                }
                            }
                            if entry.is_trash() {
                                if let Some(trash) = &entry.trash {
                                    info_row(
                                        ui,
                                        &theme,
                                        "Deleted from",
                                        &trash.original.display().to_string(),
                                    );
                                }
                            }
                            if entry.is_dir {
                                ui.add_space(8.0);
                                if ui
                                    .add_sized(
                                        [ui.available_width(), 26.0],
                                        egui::Button::new("Calculate folder size"),
                                    )
                                    .clicked()
                                {
                                    actions.push(Action::ShowProperties(vec![entry.path.clone()]));
                                }
                            } else if fsu::is_text_file(&entry.path) {
                                ui.add_space(8.0);
                                widgets::section_label(ui, "Preview", theme.accent);
                                if let Some(text) = fsu::read_text_preview(&entry.path, 1600) {
                                    egui::Frame::none()
                                        .fill(theme.view_alt)
                                        .rounding(Rounding::same(5.0))
                                        .inner_margin(Margin::same(7.0))
                                        .show(ui, |ui| {
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(text)
                                                        .monospace()
                                                        .size(10.5)
                                                        .color(theme.dim),
                                                )
                                                .wrap(),
                                            );
                                        });
                                }
                            }
                        } else {
                            let total: u64 = selected.iter().map(|e| e.size).sum();
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(format!("{} selected", selected.len()))
                                    .size(14.0)
                                    .family(FontFamily::Name("bold".into()))
                                    .color(theme.text),
                            );
                            ui.add_space(4.0);
                            info_row(ui, &theme, "Total size", &fsu::format_size(total));
                            ui.add_space(6.0);
                            widgets::separator(ui, theme.border_soft);
                            ui.add_space(4.0);
                            for entry in selected.iter().take(60) {
                                ui.label(RichText::new(&entry.name).size(11.5).color(theme.dim));
                            }
                        }
                    });
            });

        let actual = panel.response.rect.width();
        if (actual - self.config.info_width).abs() > 0.5 {
            self.config.info_width = actual;
            self.config_dirty = true;
        }

        if close {
            self.config.show_info = false;
            self.config_dirty = true;
        }
        self.pending.extend(actions);
    }
} // impl ManateeApp

/// A label/value pair in the information panel.
fn info_row(ui: &mut Ui, theme: &Theme, label: &str, value: &str) {
    ui.add_space(2.0);
    ui.label(
        RichText::new(label)
            .size(10.5)
            .color(theme.faint)
            .family(FontFamily::Name("bold".into())),
    );
    ui.label(RichText::new(value).size(11.5).color(theme.dim));
    ui.add_space(3.0);
}

fn pluralize(count: usize, word: &str) -> String {
    if count == 1 {
        format!("1 {word}")
    } else {
        format!("{count} {word}s")
    }
}

// ---------------------------------------------------------------------------
// Status bar
// ---------------------------------------------------------------------------

impl ManateeApp {
    /// Render the bottom status bar (counts, selection, free space).
    pub fn render_status(&mut self, ctx: &Context) {
        let theme = self.theme.clone();
        let Some(pane) = self.active_pane() else {
            return;
        };
        let count = pane.visible_indices(self.config.show_hidden).len();
        let selected = pane.selected.len();
        let selected_size = pane.selected_size();
        let free = pane.free;
        let error = pane.error.clone();
        let searching = pane.search.as_ref().map(|s| !s.done).unwrap_or(false);
        let running = self.ops.running();
        let show_ops = self.ui.show_ops;

        TopBottomPanel::bottom("manatee-status")
            .exact_height(28.0)
            .frame(Frame::none().fill(theme.panel).inner_margin(Margin {
                left: 10.0,
                right: 10.0,
                top: 4.0,
                bottom: 4.0,
            }))
            .show(ctx, |ui| {
                let bar = ui.max_rect();
                ui.painter().rect_filled(
                    Rect::from_min_size(bar.left_top(), Vec2::new(bar.width(), 2.0)),
                    Rounding::same(1.0),
                    theme.brand,
                );
                ui.horizontal(|ui| {
                    if let Some(error) = &error {
                        ui.label(
                            RichText::new(error.lines().next().unwrap_or("Error"))
                                .size(11.0)
                                .color(theme.red),
                        );
                    } else {
                        ui.label(
                            RichText::new(pluralize(count, "item"))
                                .size(11.5)
                                .color(theme.dim),
                        );
                        if selected > 0 {
                            ui.label(RichText::new("·").size(11.5).color(theme.faint));
                            ui.label(
                                RichText::new(format!(
                                    "{} selected ({})",
                                    selected,
                                    fsu::format_size(selected_size)
                                ))
                                .size(11.5)
                                .color(theme.accent),
                            );
                        }
                    }
                    if searching {
                        ui.add(egui::Spinner::new().size(12.0));
                        ui.label(RichText::new("Searching…").size(11.0).color(theme.faint));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some((free, total)) = free {
                            ui.label(
                                RichText::new(format!(
                                    "{} free of {}",
                                    fsu::format_size(free),
                                    fsu::format_size(total)
                                ))
                                .size(11.0)
                                .color(theme.faint),
                            );
                        }
                        if running > 0 {
                            ui.add_space(6.0);
                            let text = format!(
                                "{running} operation{}",
                                if running == 1 { "" } else { "s" }
                            );
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(format!("⟳ {text}"))
                                            .size(11.0)
                                            .color(theme.accent),
                                    )
                                    .frame(false),
                                )
                                .clicked()
                            {
                                self.ui.show_ops = !show_ops;
                            }
                        }
                    });
                });
            });
    }
} // impl ManateeApp
