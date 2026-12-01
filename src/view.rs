//! The central file views: icon grid, details list, drag & drop and context menus.

use std::collections::HashSet;
use std::path::PathBuf;

use eframe::egui::{
    self, Align, Align2, Color32, Context, FontFamily, FontId, Layout, Pos2, Rect, RichText,
    Rounding, Sense, Stroke, Ui, Vec2,
};

use crate::app::{Action, DragState, DropTarget, ManateeApp, Pane, RubberBand, ToastKind, UiState};
use crate::config::{SortKey, ViewMode};
use crate::fs as fsu;
use crate::icons::IconCache;
use crate::theme::Theme;
use crate::trash::TrashItem;
use crate::widgets::{self, FallbackIcon};

impl ManateeApp {
    /// Render the central area: one or two panes with a draggable divider.
    pub fn render_central(&mut self, ctx: &Context) {
        let theme = self.theme.clone();
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(theme.view))
            .show(ctx, |ui| {
                let tab_index = self.active_tab;
                let Some(tab) = self.tabs.get(tab_index) else {
                    return;
                };
                let pane_count = tab.panes.len();
                let active = tab.active;
                if pane_count == 0 {
                    return;
                }
                let rect = ui.available_rect_before_wrap();
                if pane_count == 1 {
                    self.render_pane(ui, tab_index, 0, rect, &theme, active == 0);
                } else {
                    let handle = 9.0;
                    let ratio = self.config.split_ratio;
                    let left_width = ((rect.width() - handle) * ratio).max(140.0);
                    let left = Rect::from_min_size(rect.min, Vec2::new(left_width, rect.height()));
                    let handle_rect = Rect::from_min_size(
                        Pos2::new(left.right(), rect.top()),
                        Vec2::new(handle, rect.height()),
                    );
                    let right =
                        Rect::from_min_max(Pos2::new(handle_rect.right(), rect.top()), rect.max);
                    self.render_pane(ui, tab_index, 0, left, &theme, active == 0);
                    self.render_pane(ui, tab_index, 1, right, &theme, active == 1);

                    ui.painter().rect_filled(handle_rect, 0.0, theme.bg);
                    let response = ui.interact(
                        handle_rect,
                        ui.id().with("manatee-split-handle"),
                        Sense::drag(),
                    );
                    let line = Rect::from_center_size(
                        handle_rect.center(),
                        Vec2::new(1.0, handle_rect.height()),
                    );
                    ui.painter().rect_filled(
                        line,
                        0.0,
                        if response.hovered() || response.dragged() {
                            theme.accent
                        } else {
                            theme.border
                        },
                    );
                    if response.hovered() || response.dragged() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                    }
                    if response.dragged() {
                        let delta = ui.input(|i| i.pointer.delta().x);
                        let ratio =
                            (self.config.split_ratio + delta / rect.width()).clamp(0.18, 0.82);
                        self.config.split_ratio = ratio;
                        self.config_dirty = true;
                    }
                }
            });
    }

    /// Render a single pane (chrome + icon/details view + drop targets).
    fn render_pane(
        &mut self,
        ui: &mut Ui,
        tab_index: usize,
        pane_index: usize,
        rect: Rect,
        theme: &Theme,
        active: bool,
    ) {
        if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
            if ui.input(|i| i.pointer.primary_pressed()) && rect.contains(pos) {
                if let Some(tab) = self.tabs.get_mut(tab_index) {
                    tab.active = pane_index;
                }
            }
        }

        let show_hidden = self.config.show_hidden;
        let show_thumbnails = self.config.show_thumbnails;
        let pending = &mut self.pending;
        let ui_state = &mut self.ui;
        let icons = &mut self.icons;
        // Auto-scroll while dragging near the top or bottom edge.
        let mut scroll_delta = 0.0;
        if ui_state.drag.is_some() {
            if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                let zone = 56.0;
                if pos.y > rect.bottom() - zone {
                    let t = ((pos.y - (rect.bottom() - zone)) / zone).clamp(0.0, 1.0);
                    scroll_delta = 14.0 * t;
                } else if pos.y < rect.top() + zone {
                    let t = (((rect.top() + zone) - pos.y) / zone).clamp(0.0, 1.0);
                    scroll_delta = -14.0 * t;
                }
            }
            if scroll_delta != 0.0 {
                ui.ctx().request_repaint();
            }
        }

        let pane = &mut self.tabs[tab_index].panes[pane_index];
        pane.item_rects.clear();

        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect)
                .id_salt(("manatee-pane", pane.id))
                .layout(Layout::top_down(Align::Min)),
        );
        child.set_clip_rect(rect);
        child.painter().rect_filled(rect, 0.0, theme.view);

        if pane.is_trash() {
            draw_trash_bar(&mut child, pane, theme, pending);
        }
        if pane.search.is_some() {
            draw_search_bar(&mut child, pane, theme, pending);
        }

        if let Some(error) = pane.error.clone() {
            child.add_space(40.0);
            child.vertical_centered(|ui| {
                widgets::paint_fallback(
                    ui.painter(),
                    Rect::from_center_size(
                        Pos2::new(ui.available_width() / 2.0, ui.cursor().top() + 32.0),
                        Vec2::splat(56.0),
                    ),
                    FallbackIcon::Warning,
                    theme.yellow,
                );
                ui.add_space(64.0);
                ui.label(
                    RichText::new(error)
                        .size(12.5)
                        .color(theme.dim)
                        .family(FontFamily::Proportional),
                );
                ui.add_space(8.0);
                if ui.button("Try Again").clicked() {
                    pending.push(Action::Refresh);
                }
            });
        } else {
            match pane.view {
                ViewMode::Details => draw_details(
                    &mut child,
                    pane,
                    icons,
                    theme,
                    show_hidden,
                    active,
                    pending,
                    ui_state,
                    scroll_delta,
                ),
                ViewMode::Icons => draw_icons(
                    &mut child,
                    pane,
                    icons,
                    theme,
                    show_hidden,
                    show_thumbnails,
                    active,
                    pending,
                    ui_state,
                    scroll_delta,
                ),
            }
        }

        // Drop target for the whole pane (moving into the current folder).
        if ui_state.drag.is_some() && !pane.is_trash() {
            ui_state.drop_targets.push(DropTarget {
                rect: pane.content_rect,
                path: pane.path.clone(),
                kind: crate::app::DropKind::Pane,
                tab: None,
            });
        }

        update_rubber(&child, pane, ui_state, theme);

        if let Some(rubber) = &ui_state.rubber {
            if rubber.pane == pane.id {
                child
                    .painter()
                    .rect_filled(rubber.rect, 0.0, theme.selection);
                child
                    .painter()
                    .rect_stroke(rubber.rect, 0.0, Stroke::new(1.0, theme.accent));
            }
        }

        let border = if active {
            theme.border
        } else {
            theme.border_soft
        };
        child
            .painter()
            .rect_stroke(rect.shrink(0.5), 0.0, Stroke::new(1.0, border));
    }
} // impl ManateeApp

// ---------------------------------------------------------------------------
// Trash and search bars
// ---------------------------------------------------------------------------

/// Toolbar shown above the virtual Trash view (restore/delete/empty).
fn draw_trash_bar(ui: &mut Ui, pane: &mut Pane, theme: &Theme, pending: &mut Vec<Action>) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 36.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, theme.panel);
    ui.painter().line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0, theme.border_soft),
    );
    let selected = pane.selected_entries();
    let items: Vec<TrashItem> = selected.iter().filter_map(trash_item).collect();
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(Vec2::new(9.0, 4.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    child.label(
        RichText::new(format!(
            "Trash · {} item{}",
            pane.entries.len(),
            if pane.entries.len() == 1 { "" } else { "s" }
        ))
        .size(12.0)
        .color(theme.dim),
    );
    child.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if ui
            .add_enabled(
                !items.is_empty(),
                egui::Button::new(RichText::new("Delete Permanently").size(11.5)),
            )
            .clicked()
        {
            pending.push(Action::DeleteTrash(items.clone()));
        }
        if ui
            .add_enabled(
                !items.is_empty(),
                egui::Button::new(RichText::new("Restore").size(11.5)),
            )
            .clicked()
        {
            pending.push(Action::RestoreTrash(items.clone()));
        }
        if ui
            .add(egui::Button::new(RichText::new("Empty Trash").size(11.5)))
            .clicked()
        {
            pending.push(Action::EmptyTrash);
        }
    });
}

/// Progress/status bar shown while a recursive search runs.
fn draw_search_bar(ui: &mut Ui, pane: &mut Pane, theme: &Theme, pending: &mut Vec<Action>) {
    let Some(search) = &pane.search else { return };
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 32.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, theme.panel);
    ui.painter().line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0, theme.border_soft),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(Vec2::new(9.0, 3.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    if !search.done {
        child.add(egui::Spinner::new().size(13.0));
    }
    let status = if let Some(error) = &search.error {
        format!("Search failed: {error}")
    } else if search.done {
        format!(
            "{} result{} for “{}”",
            search.results.len(),
            if search.results.len() == 1 { "" } else { "s" },
            search.query
        )
    } else {
        format!(
            "Searching “{}”… {} found",
            search.query,
            search.results.len()
        )
    };
    child.label(
        RichText::new(status)
            .size(11.5)
            .color(if search.error.is_some() {
                theme.red
            } else {
                theme.dim
            }),
    );
    child.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if ui
            .add(egui::Button::new(RichText::new("Clear").size(11.0)).frame(false))
            .clicked()
        {
            pending.push(Action::ClearSearch(pane.id));
        }
    });
}

// ---------------------------------------------------------------------------
// File views
// ---------------------------------------------------------------------------

/// Details (table) view with a sortable header and virtualised rows.
fn draw_details(
    ui: &mut Ui,
    pane: &mut Pane,
    icons: &mut IconCache,
    theme: &Theme,
    show_hidden: bool,
    active: bool,
    pending: &mut Vec<Action>,
    ui_state: &mut UiState,
    scroll_delta: f32,
) {
    let width = ui.available_width();
    let row_h = theme.row_height();
    let header_h = 26.0;
    let show_modified = width > 560.0;
    let show_type = width > 420.0;
    let size_w = 84.0;
    let type_w = if show_type { 108.0 } else { 0.0 };
    let mod_w = if show_modified { 138.0 } else { 0.0 };
    let name_w = (width - size_w - type_w - mod_w - 12.0).max(90.0);
    let name_x = 10.0;
    let size_x = name_x + name_w;
    let type_x = size_x + size_w;
    let mod_x = type_x + type_w;

    // Header
    let (header, _) = ui.allocate_exact_size(Vec2::new(width, header_h), Sense::hover());
    ui.painter().rect_filled(header, 0.0, theme.panel);
    ui.painter().line_segment(
        [header.left_bottom(), header.right_bottom()],
        Stroke::new(1.0, theme.border_soft),
    );
    let font = FontId::new(11.5, FontFamily::Name("bold".into()));
    let columns: [(SortKey, &str, f32, f32); 4] = [
        (SortKey::Name, "Name", name_x, name_w),
        (SortKey::Size, "Size", size_x, size_w),
        (SortKey::Type, "Type", type_x, type_w),
        (SortKey::Modified, "Modified", mod_x, mod_w),
    ];
    for (key, label, x, w) in columns {
        if w <= 0.0 {
            continue;
        }
        let col_rect = Rect::from_min_size(
            Pos2::new(header.left() + x, header.top()),
            Vec2::new(w, header.height()),
        );
        let response = ui.interact(
            col_rect,
            ui.id().with(("details-header", pane.id, key)),
            Sense::click(),
        );
        if response.hovered() {
            ui.painter().rect_filled(col_rect, 0.0, theme.hover);
        }
        let align = if key == SortKey::Name {
            Align2::LEFT_CENTER
        } else {
            Align2::RIGHT_CENTER
        };
        let text_pos = if key == SortKey::Name {
            Pos2::new(col_rect.left() + 3.0, col_rect.center().y)
        } else {
            Pos2::new(col_rect.right() - 6.0, col_rect.center().y)
        };
        ui.painter().text(
            text_pos,
            align,
            label,
            font.clone(),
            if pane.sort == key {
                theme.text
            } else {
                theme.dim
            },
        );
        if pane.sort == key {
            let arrow_x = if key == SortKey::Name {
                text_pos.x + 44.0
            } else {
                text_pos.x - 36.0
            };
            widgets::draw_sort_arrow(
                ui.painter(),
                Pos2::new(arrow_x, col_rect.center().y),
                pane.ascending,
                theme.accent,
            );
        }
        if response.clicked() {
            pending.push(Action::SetSort(key));
        }
    }

    let visible = pane.visible_indices(show_hidden);
    let total = visible.len() as f32 * row_h;
    if pane.scroll_top {
        pane.scroll_top = false;
        pane.scroll_offset = 0.0;
    }
    pane.scroll_offset += scroll_delta;
    let scroll = egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .id_salt(("details-scroll", pane.id))
        .vertical_scroll_offset(pane.scroll_offset);

    let output = scroll.show_viewport(ui, |ui, viewport| {
        let width = ui.available_width();
        ui.set_height(total.max(ui.available_height()));
        let base = ui.max_rect();
        let first = (viewport.min.y / row_h).floor().max(0.0) as usize;
        let last = ((viewport.max.y / row_h).ceil() as usize + 1).min(visible.len());
        let mut scroll_target = pane.scroll_to.clone();

        if visible.is_empty() {
            let text = if pane.search.is_some() {
                "No matching files"
            } else if !pane.filter.is_empty() {
                "No files match the filter"
            } else {
                "This folder is empty"
            };
            draw_empty(ui, base, theme, text);
            // The empty area still needs a click target so the context menu
            // (New Folder, Paste, Open in Terminal, …) works in empty folders.
            let background =
                ui.interact(base, ui.id().with(("details-bg", pane.id)), Sense::click());
            empty_context_menu(ui, &background, theme, pane, pending);
            if background.clicked() {
                pane.clear_selection();
            }
            pane.content_rect = base;
            return;
        }

        let background = ui.interact(base, ui.id().with(("details-bg", pane.id)), Sense::click());
        empty_context_menu(ui, &background, theme, pane, pending);

        for row in first..last {
            let index = visible[row];
            let entry = pane.displayed()[index].clone();
            let row_rect = Rect::from_min_size(
                Pos2::new(base.left(), base.top() + row as f32 * row_h),
                Vec2::new(width, row_h),
            );
            pane.item_rects.push((row_rect, entry.path.clone()));

            let selected = pane.selected.contains(&entry.path);
            let response = ui.interact(
                row_rect,
                ui.id().with(("details-row", pane.id, &entry.path)),
                Sense::click_and_drag(),
            );
            let hovered = response.hovered();
            if selected {
                ui.painter()
                    .rect_filled(row_rect, 0.0, theme.selection_strong);
            } else if hovered {
                ui.painter().rect_filled(row_rect, 0.0, theme.hover);
            } else if row % 2 == 1 {
                ui.painter().rect_filled(row_rect, 0.0, theme.view_alt);
            }
            if active && pane.cursor_path.as_ref() == Some(&entry.path) && !selected {
                ui.painter()
                    .rect_stroke(row_rect.shrink(0.5), 0.0, Stroke::new(1.0, theme.border));
            }

            let icon_rect = Rect::from_center_size(
                Pos2::new(row_rect.left() + 22.0, row_rect.center().y),
                Vec2::splat(17.0),
            );
            draw_entry_icon(ui, icons, &entry, icon_rect, 17.0, theme);
            if entry.is_symlink {
                draw_link_badge(ui, icon_rect, theme);
            }

            let name_rect = Rect::from_min_max(
                Pos2::new(row_rect.left() + 36.0, row_rect.top()),
                Pos2::new(row_rect.left() + 36.0 + name_w - 34.0, row_rect.bottom()),
            );
            let name_color = if selected { theme.text } else { theme.text };
            widgets::paint_elided(
                ui.painter(),
                name_rect,
                &entry.name,
                FontId::new(12.5, FontFamily::Proportional),
                name_color,
                Align2::LEFT_CENTER,
            );

            let size_text = if entry.is_dir {
                "—".to_string()
            } else {
                fsu::format_size(entry.size)
            };
            ui.painter().text(
                Pos2::new(row_rect.left() + size_x + size_w - 8.0, row_rect.center().y),
                Align2::RIGHT_CENTER,
                size_text,
                FontId::new(11.5, FontFamily::Proportional),
                theme.dim,
            );
            if show_type {
                widgets::paint_elided(
                    ui.painter(),
                    Rect::from_min_max(
                        Pos2::new(row_rect.left() + type_x, row_rect.top()),
                        Pos2::new(row_rect.left() + type_x + type_w - 8.0, row_rect.bottom()),
                    ),
                    &entry.type_name,
                    FontId::new(11.5, FontFamily::Proportional),
                    theme.faint,
                    Align2::LEFT_CENTER,
                );
            }
            if show_modified {
                let text = entry
                    .modified
                    .map(fsu::format_datetime)
                    .unwrap_or_else(|| "—".to_string());
                ui.painter().text(
                    Pos2::new(row_rect.right() - 10.0, row_rect.center().y),
                    Align2::RIGHT_CENTER,
                    text,
                    FontId::new(11.5, FontFamily::Proportional),
                    theme.faint,
                );
            }

            if scroll_target.as_ref() == Some(&entry.path) {
                ui.scroll_to_rect(row_rect, Some(Align::Center));
                scroll_target = None;
                pane.scroll_to = None;
            }

            if response.clicked() {
                handle_click(ui, pane, &entry, &visible);
            }
            if response.double_clicked() {
                if !pane.is_trash() {
                    if entry.is_dir {
                        pending.push(Action::Navigate {
                            pane: pane.id,
                            path: entry.path.clone(),
                            push: true,
                        });
                    } else {
                        pending.push(Action::OpenPath(entry.path.clone()));
                    }
                }
            }
            if response.middle_clicked() && entry.is_dir && !pane.is_trash() {
                pending.push(Action::OpenInNewTab(entry.path.clone()));
            }

            if response.drag_started() && !pane.is_trash() {
                start_drag(ui, pane, &entry, ui_state);
            }

            if ui_state.drag.is_some() && entry.is_dir {
                ui_state.drop_targets.push(DropTarget {
                    rect: row_rect,
                    path: entry.path.clone(),
                    kind: crate::app::DropKind::Folder,
                    tab: None,
                });
                if response.hovered() {
                    ui.painter().rect_filled(
                        row_rect,
                        0.0,
                        Color32::from_rgba_unmultiplied(61, 174, 233, 55),
                    );
                    ui.painter().rect_stroke(
                        row_rect.shrink(0.5),
                        0.0,
                        Stroke::new(1.5, theme.accent),
                    );
                }
            }

            let menu_paths = if pane.selected.contains(&entry.path) && pane.selected.len() > 1 {
                pane.selected_paths()
            } else {
                vec![entry.path.clone()]
            };
            let is_trash = pane.is_trash();
            response.context_menu(|ui| {
                entry_context_menu(ui, theme, &entry, menu_paths, is_trash, pending);
            });

            if response.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        }

        pane.content_rect = base;
        if scroll_target.is_some() {
            pane.scroll_to = None;
        }
    });

    pane.content_rect = output.inner_rect;
    pane.scroll_offset = output.state.offset.y;
    let _ = output;
}

/// Icon grid view with virtualised rows and rubber-band selection.
fn draw_icons(
    ui: &mut Ui,
    pane: &mut Pane,
    icons: &mut IconCache,
    theme: &Theme,
    show_hidden: bool,
    show_thumbnails: bool,
    active: bool,
    pending: &mut Vec<Action>,
    ui_state: &mut UiState,
    scroll_delta: f32,
) {
    let width = ui.available_width().max(80.0);
    let icon_size = pane.icon_size.clamp(24.0, 128.0);
    // Two 11.5pt lines plus a little breathing room above and below the text.
    let label_h = 2.0 * 11.5 * 1.18 + 8.0;
    let cell_w = (icon_size * 2.05).max(104.0);
    let columns = (width / cell_w).floor().max(1.0) as usize;
    let cell_w = width / columns as f32;
    let cell_h = 8.0 + icon_size + 5.0 + label_h + 4.0;
    pane.columns = columns;

    let visible = pane.visible_indices(show_hidden);
    let rows = (visible.len() + columns - 1) / columns.max(1);
    let total = rows as f32 * cell_h;
    if pane.scroll_top {
        pane.scroll_top = false;
        pane.scroll_offset = 0.0;
    }
    pane.scroll_offset += scroll_delta;
    let scroll = egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .id_salt(("icons-scroll", pane.id))
        .vertical_scroll_offset(pane.scroll_offset);

    let output = scroll.show_viewport(ui, |ui, viewport| {
        ui.set_height(total.max(ui.available_height()));
        let base = ui.max_rect();
        let first_row = (viewport.min.y / cell_h).floor().max(0.0) as usize;
        let last_row = ((viewport.max.y / cell_h).ceil() as usize + 1).min(rows);
        let mut scroll_target = pane.scroll_to.clone();

        if visible.is_empty() {
            let text = if pane.search.is_some() {
                "No matching files"
            } else if !pane.filter.is_empty() {
                "No files match the filter"
            } else {
                "This folder is empty"
            };
            draw_empty(ui, base, theme, text);
            // Same as above: keep the empty area interactive.
            let background =
                ui.interact(base, ui.id().with(("icons-bg", pane.id)), Sense::click());
            empty_context_menu(ui, &background, theme, pane, pending);
            if background.clicked() {
                pane.clear_selection();
            }
            pane.content_rect = base;
            return;
        }

        let background = ui.interact(base, ui.id().with(("icons-bg", pane.id)), Sense::click());
        empty_context_menu(ui, &background, theme, pane, pending);

        for row in first_row..last_row {
            for col in 0..columns {
                let index = row * columns + col;
                let Some(&display_index) = visible.get(index) else {
                    break;
                };
                let entry = pane.displayed()[display_index].clone();
                let cell = Rect::from_min_size(
                    Pos2::new(
                        base.left() + col as f32 * cell_w,
                        base.top() + row as f32 * cell_h,
                    ),
                    Vec2::new(cell_w, cell_h),
                );
                pane.item_rects.push((cell, entry.path.clone()));
                let selected = pane.selected.contains(&entry.path);
                let response = ui.interact(
                    cell,
                    ui.id().with(("icon-cell", pane.id, &entry.path)),
                    Sense::click_and_drag(),
                );
                let hovered = response.hovered();
                let inner = cell.shrink2(Vec2::new(4.0, 4.0));
                if selected {
                    ui.painter()
                        .rect_filled(inner, Rounding::same(6.0), theme.selection_strong);
                    ui.painter().rect_stroke(
                        inner,
                        Rounding::same(6.0),
                        Stroke::new(1.0, theme.accent),
                    );
                } else if hovered {
                    ui.painter()
                        .rect_filled(inner, Rounding::same(6.0), theme.hover);
                }
                if active && pane.cursor_path.as_ref() == Some(&entry.path) && !selected {
                    ui.painter().rect_stroke(
                        inner,
                        Rounding::same(6.0),
                        Stroke::new(1.0, theme.border),
                    );
                }

                let icon_rect = Rect::from_center_size(
                    Pos2::new(cell.center().x, cell.top() + 8.0 + icon_size / 2.0),
                    Vec2::splat(icon_size),
                );
                let thumb = if show_thumbnails && !entry.is_dir {
                    icons.thumbs.get(
                        ui.ctx(),
                        &entry.path,
                        entry.modified,
                        (icon_size * 1.5) as u32,
                    )
                } else {
                    None
                };
                if let Some(texture) = thumb {
                    let size = texture.size_vec2();
                    let scale = (icon_rect.width() / size.x)
                        .min(icon_rect.height() / size.y)
                        .min(1.0);
                    let draw = Rect::from_center_size(icon_rect.center(), size * scale);
                    ui.painter()
                        .rect_filled(icon_rect, Rounding::same(4.0), theme.view_alt);
                    ui.painter().image(
                        texture.id(),
                        draw,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                } else {
                    draw_entry_icon(ui, icons, &entry, icon_rect, icon_size, theme);
                }
                if entry.is_symlink {
                    draw_link_badge(ui, icon_rect, theme);
                }

                let label_rect = Rect::from_min_max(
                    Pos2::new(cell.left() + 5.0, icon_rect.bottom() + 5.0),
                    Pos2::new(cell.right() - 5.0, cell.bottom() - 2.0),
                );
                let label_font = FontId::new(11.5, FontFamily::Proportional);
                let galley = ui.painter().layout(
                    entry.name.clone(),
                    label_font.clone(),
                    theme.text,
                    label_rect.width(),
                );
                // Centre the (possibly two-line) block vertically inside the
                // label area so the last line is never clipped by the cell.
                let text_height = galley.size().y;
                let label_pos = Pos2::new(
                    label_rect.center().x - galley.size().x / 2.0,
                    label_rect.center().y - text_height / 2.0,
                );
                ui.painter().galley(label_pos, galley, theme.text);

                if scroll_target.as_ref() == Some(&entry.path) {
                    ui.scroll_to_rect(cell, Some(Align::Center));
                    scroll_target = None;
                    pane.scroll_to = None;
                }

                if response.clicked() {
                    handle_click(ui, pane, &entry, &visible);
                }
                if response.double_clicked() {
                    if !pane.is_trash() {
                        if entry.is_dir {
                            pending.push(Action::Navigate {
                                pane: pane.id,
                                path: entry.path.clone(),
                                push: true,
                            });
                        } else {
                            pending.push(Action::OpenPath(entry.path.clone()));
                        }
                    }
                }
                if response.middle_clicked() && entry.is_dir && !pane.is_trash() {
                    pending.push(Action::OpenInNewTab(entry.path.clone()));
                }
                if response.drag_started() && !pane.is_trash() {
                    start_drag(ui, pane, &entry, ui_state);
                }
                if ui_state.drag.is_some() && entry.is_dir {
                    ui_state.drop_targets.push(DropTarget {
                        rect: cell,
                        path: entry.path.clone(),
                        kind: crate::app::DropKind::Folder,
                        tab: None,
                    });
                    if response.hovered() {
                        ui.painter().rect_filled(
                            cell.shrink(2.0),
                            Rounding::same(6.0),
                            Color32::from_rgba_unmultiplied(61, 174, 233, 55),
                        );
                    }
                }

                let menu_paths = if pane.selected.contains(&entry.path) && pane.selected.len() > 1 {
                    pane.selected_paths()
                } else {
                    vec![entry.path.clone()]
                };
                let is_trash = pane.is_trash();
                response.context_menu(|ui| {
                    entry_context_menu(ui, theme, &entry, menu_paths, is_trash, pending);
                });
                if response.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
            }
        }

        pane.content_rect = base;
        if scroll_target.is_some() {
            pane.scroll_to = None;
        }
    });

    pane.content_rect = output.inner_rect;
    pane.scroll_offset = output.state.offset.y;
}

// ---------------------------------------------------------------------------
// Selection and dragging
// ---------------------------------------------------------------------------

/// Apply a click (with Ctrl/Shift modifiers) to the selection.
fn handle_click(ui: &Ui, pane: &mut Pane, entry: &fsu::Entry, visible: &[usize]) {
    let modifiers = ui.input(|i| i.modifiers);
    if modifiers.shift {
        if pane.anchor_path.is_none() {
            pane.anchor_path = pane.cursor_path.clone();
        }
        pane.select_range_to(entry.path.clone(), visible);
        pane.cursor_path = Some(entry.path.clone());
    } else if modifiers.ctrl || modifiers.command {
        pane.toggle(entry.path.clone());
    } else {
        pane.select_only(entry.path.clone());
    }
    pane.last_click = Some((entry.path.clone(), std::time::Instant::now()));
}

/// Begin an internal drag from an entry.
fn start_drag(ui: &Ui, pane: &mut Pane, entry: &fsu::Entry, ui_state: &mut UiState) {
    if !pane.selected.contains(&entry.path) {
        pane.select_only(entry.path.clone());
    }
    let paths = if pane.selected.len() > 1 {
        pane.selected_paths()
    } else {
        vec![entry.path.clone()]
    };
    let pos = ui
        .input(|i| i.pointer.interact_pos())
        .unwrap_or_else(|| ui.cursor().center());
    ui_state.drag = Some(DragState { paths, pos });
    ui_state.hover_key = None;
    ui_state.hover_fired = false;
}

/// Update the rubber-band rectangle and selection.
fn update_rubber(ui: &Ui, pane: &mut Pane, ui_state: &mut UiState, theme: &Theme) {
    let pointer = ui.input(|i| i.pointer.interact_pos());
    let pressed = ui.input(|i| i.pointer.primary_pressed());
    let released = ui.input(|i| i.pointer.primary_released());
    let modifiers = ui.input(|i| i.modifiers);

    if let Some(rubber) = &mut ui_state.rubber {
        if rubber.pane == pane.id {
            if let Some(pos) = pointer {
                rubber.rect = Rect::from_two_pos(rubber.start, pos).intersect(pane.content_rect);
            }
            if released {
                let mut selected = rubber.base.clone();
                for (rect, path) in &pane.item_rects {
                    if rect.intersects(rubber.rect) {
                        selected.insert(path.clone());
                    }
                }
                if rubber.rect.width() < 2.0 && rubber.rect.height() < 2.0 && !rubber.additive {
                    selected.clear();
                }
                pane.selected = selected;
                ui_state.rubber = None;
            }
        }
        return;
    }

    if pressed {
        if let Some(pos) = pointer {
            if pane.content_rect.contains(pos)
                && pos.x < pane.content_rect.right() - 14.0
                && !pane.item_rects.iter().any(|(rect, _)| rect.contains(pos))
            {
                let additive = modifiers.ctrl || modifiers.shift || modifiers.command;
                let base = if additive {
                    pane.selected.clone()
                } else {
                    pane.selected.clear();
                    HashSet::new()
                };
                ui_state.rubber = Some(RubberBand {
                    pane: pane.id,
                    start: pos,
                    rect: Rect::from_min_max(pos, pos),
                    additive,
                    base,
                });
                let _ = theme;
            }
        }
    }
}

/// Draw an entry's icon (themed, thumbnail or fallback).
fn draw_entry_icon(
    ui: &mut Ui,
    icons: &mut IconCache,
    entry: &fsu::Entry,
    rect: Rect,
    size: f32,
    theme: &Theme,
) {
    match icons.file_icon(ui.ctx(), entry, size, None) {
        Some(texture) => {
            ui.painter().image(
                texture.id(),
                rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        None => widgets::paint_fallback(
            ui.painter(),
            rect,
            if entry.is_dir {
                FallbackIcon::Folder
            } else {
                FallbackIcon::File
            },
            if entry.is_dir {
                theme.accent
            } else {
                theme.dim
            },
        ),
    }
}

/// Draw the small symlink badge over an icon.
fn draw_link_badge(ui: &Ui, icon_rect: Rect, theme: &Theme) {
    let badge = Rect::from_center_size(
        Pos2::new(icon_rect.right() - 3.0, icon_rect.bottom() - 3.0),
        Vec2::splat(11.0),
    );
    ui.painter().circle_filled(badge.center(), 5.5, theme.panel);
    ui.painter().text(
        badge.center(),
        Align2::CENTER_CENTER,
        "↗",
        FontId::new(9.0, FontFamily::Proportional),
        theme.accent,
    );
}

fn draw_empty(ui: &mut Ui, base: Rect, theme: &Theme, text: &str) {
    let center = Pos2::new(base.center().x, base.top() + 80.0);
    widgets::paint_fallback(
        ui.painter(),
        Rect::from_center_size(Pos2::new(center.x, center.y - 8.0), Vec2::splat(56.0)),
        FallbackIcon::Folder,
        theme.border,
    );
    ui.painter().text(
        Pos2::new(center.x, center.y + 38.0),
        Align2::CENTER_CENTER,
        text,
        FontId::new(12.5, FontFamily::Proportional),
        theme.faint,
    );
}

// ---------------------------------------------------------------------------
// Context menus
// ---------------------------------------------------------------------------

/// Context menu for the empty area of a pane.
fn empty_context_menu(
    _ui: &mut Ui,
    response: &egui::Response,
    theme: &Theme,
    pane: &Pane,
    pending: &mut Vec<Action>,
) {
    let path = pane.path.clone();
    let is_trash = pane.is_trash();
    let _ = theme;
    response.context_menu(|ui| {
        if is_trash {
            if ui.button("Empty Trash…").clicked() {
                pending.push(Action::EmptyTrash);
                ui.close_menu();
            }
            return;
        }
        if ui.button("New Folder…").clicked() {
            pending.push(Action::NewFolder(path.clone()));
            ui.close_menu();
        }
        if ui.button("New File…").clicked() {
            pending.push(Action::NewFile(path.clone()));
            ui.close_menu();
        }
        ui.separator();
        if ui.button("Paste").clicked() {
            pending.push(Action::Paste);
            ui.close_menu();
        }
        if ui.button("Select All").clicked() {
            pending.push(Action::SelectAll);
            ui.close_menu();
        }
        ui.separator();
        if ui.button("Open in Terminal").clicked() {
            pending.push(Action::OpenTerminal(path.clone()));
            ui.close_menu();
        }
        if ui.button("Add Bookmark").clicked() {
            pending.push(Action::AddBookmark(path.clone()));
            ui.close_menu();
        }
        ui.separator();
        if ui.button("Reload").clicked() {
            pending.push(Action::Refresh);
            ui.close_menu();
        }
        if ui.button("Show Hidden Files").clicked() {
            pending.push(Action::ToggleHidden);
            ui.close_menu();
        }
        if ui.button("Properties").clicked() {
            pending.push(Action::ShowProperties(vec![path.clone()]));
            ui.close_menu();
        }
    });
}

/// Context menu for one or more selected entries.
fn entry_context_menu(
    ui: &mut Ui,
    theme: &Theme,
    entry: &fsu::Entry,
    paths: Vec<PathBuf>,
    is_trash: bool,
    pending: &mut Vec<Action>,
) {
    let single = paths.len() == 1;
    if is_trash {
        let items: Vec<TrashItem> = paths
            .iter()
            .filter_map(|path| {
                entry
                    .trash
                    .as_ref()
                    .filter(|_| &entry.path == path)
                    .map(|meta| TrashItem {
                        stored: meta.stored.clone(),
                        original: meta.original.clone(),
                        deleted: meta.deleted,
                        info: meta.info.clone(),
                    })
            })
            .collect();
        if ui.button("Restore").clicked() {
            if !items.is_empty() {
                pending.push(Action::RestoreTrash(items.clone()));
            }
            ui.close_menu();
        }
        if ui.button("Delete Permanently").clicked() {
            if !items.is_empty() {
                pending.push(Action::DeleteTrash(items.clone()));
            }
            ui.close_menu();
        }
        ui.separator();
        if ui.button("Properties").clicked() {
            pending.push(Action::ShowProperties(vec![entry.path.clone()]));
            ui.close_menu();
        }
        return;
    }

    if entry.is_dir {
        if ui.button("Open").clicked() {
            pending.push(Action::OpenPath(entry.path.clone()));
            ui.close_menu();
        }
        if ui.button("Open in New Tab").clicked() {
            pending.push(Action::OpenInNewTab(entry.path.clone()));
            ui.close_menu();
        }
        if ui.button("Open in New Window").clicked() {
            pending.push(Action::OpenInNewWindow(entry.path.clone()));
            ui.close_menu();
        }
        if ui.button("Open in Terminal").clicked() {
            pending.push(Action::OpenTerminal(entry.path.clone()));
            ui.close_menu();
        }
        if ui.button("Add Bookmark").clicked() {
            pending.push(Action::AddBookmark(entry.path.clone()));
            ui.close_menu();
        }
    } else {
        if ui.button("Open").clicked() {
            pending.push(Action::OpenPath(entry.path.clone()));
            ui.close_menu();
        }
        if ui.button("Open in New Tab").clicked() {
            pending.push(Action::OpenInNewTab(entry.path.clone()));
            ui.close_menu();
        }
        if ui.button("Open With…").clicked() {
            pending.push(Action::OpenWith(entry.path.clone()));
            ui.close_menu();
        }
        if fsu::is_archive(&entry.path) {
            if ui.button("Extract Here").clicked() {
                pending.push(Action::ExtractHere(entry.path.clone()));
                ui.close_menu();
            }
            if ui.button("Extract to…").clicked() {
                pending.push(Action::ExtractTo(entry.path.clone()));
                ui.close_menu();
            }
        }
    }
    ui.separator();
    if ui.button("Cut").clicked() {
        pending.push(Action::Cut(paths.clone()));
        ui.close_menu();
    }
    if ui.button("Copy").clicked() {
        pending.push(Action::Copy(paths.clone()));
        ui.close_menu();
    }
    if entry.is_dir && ui.button("Paste Into Folder").clicked() {
        pending.push(Action::PasteInto(entry.path.clone()));
        ui.close_menu();
    }
    if ui.button("Copy Path").clicked() {
        pending.push(Action::CopyText(
            paths
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join("\n"),
        ));
        ui.close_menu();
    }
    ui.separator();
    if single && ui.button("Rename…").clicked() {
        pending.push(Action::Rename(entry.path.clone()));
        ui.close_menu();
    }
    if !single && ui.button("Rename Multiple…").clicked() {
        pending.push(Action::BatchRename(paths.clone()));
        ui.close_menu();
    }
    if ui.button("Compress…").clicked() {
        pending.push(Action::Compress(paths.clone()));
        ui.close_menu();
    }
    if ui.button("Move to Trash").clicked() {
        pending.push(Action::Delete {
            paths: paths.clone(),
            permanent: false,
        });
        ui.close_menu();
    }
    if ui.button("Delete Permanently").clicked() {
        pending.push(Action::Delete {
            paths: paths.clone(),
            permanent: true,
        });
        ui.close_menu();
    }
    ui.separator();
    if ui.button("Properties").clicked() {
        pending.push(Action::ShowProperties(paths.clone()));
        ui.close_menu();
    }
    let _ = theme;
}

fn trash_item(entry: &fsu::Entry) -> Option<TrashItem> {
    entry.trash.as_ref().map(|meta| TrashItem {
        stored: meta.stored.clone(),
        original: meta.original.clone(),
        deleted: meta.deleted,
        info: meta.info.clone(),
    })
}

// ---------------------------------------------------------------------------
// Drag & drop resolution (called from the overlay pass)
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Drag and drop
// ---------------------------------------------------------------------------

/// Resolve an in-flight drag: hover-to-preview, then drop.
pub fn resolve_drag(app: &mut ManateeApp, ctx: &Context) {
    let Some(drag) = app.ui.drag.clone() else {
        return;
    };
    if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
        if let Some(state) = &mut app.ui.drag {
            state.pos = pos;
        }
    }
    // Hover-to-preview ("spring-loaded" folders): dwelling over a tab or
    // folder navigates there so the user can drop deeper into the tree.
    // The timer resets whenever the pointer moves to a different target.
    if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
        let hovered = app
            .ui
            .drop_targets
            .iter()
            .filter(|target| target.rect.contains(pos))
            .min_by(|a, b| {
                let area = |r: Rect| r.width() * r.height();
                area(a.rect)
                    .partial_cmp(&area(b.rect))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .cloned();
        let key = hovered
            .as_ref()
            .map(|target| format!("{:?}|{:?}|{:?}", target.kind, target.path, target.tab));
        if key != app.ui.hover_key {
            app.ui.hover_key = key;
            app.ui.hover_since = std::time::Instant::now();
            app.ui.hover_fired = false;
        }
        if let Some(target) = hovered {
            if !app.ui.hover_fired
                && app.ui.hover_since.elapsed() > std::time::Duration::from_millis(650)
            {
                app.ui.hover_fired = true;
                match target.kind {
                    crate::app::DropKind::Tab => {
                        if let Some(tab_id) = target.tab {
                            if let Some(index) = app.tabs.iter().position(|tab| tab.id == tab_id) {
                                app.active_tab = index;
                                app.session_dirty = true;
                            }
                        }
                    }
                    crate::app::DropKind::Folder
                    | crate::app::DropKind::Crumb
                    | crate::app::DropKind::Sidebar => {
                        if target.path.is_dir() && !fsu::is_trash_path(&target.path) {
                            if let Some(pane) = app.active_pane_mut() {
                                if pane.path != target.path {
                                    pane.navigate(target.path.clone(), true);
                                    app.config.touch_recent(&target.path);
                                    app.config_dirty = true;
                                    app.session_dirty = true;
                                }
                            }
                        }
                    }
                    crate::app::DropKind::Pane => {}
                }
            }
        }
    }

    // Nothing to drop yet: keep tracking the pointer for the hover preview.
    let released = ctx.input(|i| i.pointer.any_released());
    if !released {
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            app.ui.drag = None;
        }
        return;
    }

    let pos = app
        .ui
        .drag
        .as_ref()
        .map(|state| state.pos)
        .unwrap_or_default();
    let target = app
        .ui
        .drop_targets
        .iter()
        .filter(|target| target.rect.contains(pos))
        .min_by(|a, b| {
            let area = |r: Rect| r.width() * r.height();
            area(a.rect)
                .partial_cmp(&area(b.rect))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .cloned();

    let Some(target) = target else {
        app.ui.drag = None;
        return;
    };
    // Dropping on a tab activates it and targets its active folder.
    // Ctrl/Cmd toggles copy vs move (handled below).
    if let Some(tab_id) = target.tab {
        if let Some(index) = app.tabs.iter().position(|tab| tab.id == tab_id) {
            app.active_tab = index;
            app.session_dirty = true;
        }
    }
    let dest = target.path.clone();
    let mut sources = drag.paths.clone();
    sources.retain(|path| path.exists());
    if fsu::is_trash_path(&dest) {
        if !sources.is_empty() {
            app.ops.trash(sources);
        }
        app.ui.drag = None;
        return;
    }
    if sources.is_empty() {
        app.ui.drag = None;
        return;
    }
    if sources.iter().any(|source| dest.starts_with(source)) {
        app.ui
            .toast("Cannot move a folder into itself", ToastKind::Error);
        app.ui.drag = None;
        return;
    }
    if sources
        .iter()
        .all(|source| source.parent() == Some(dest.as_path()))
    {
        app.ui.drag = None;
        return;
    }
    let copy = ctx.input(|i| i.modifiers.ctrl || i.modifiers.command);
    let conflicts = fsu::conflicts(&sources, &dest);
    if conflicts.is_empty() {
        app.ops
            .copy(sources, dest, !copy, crate::ops::ConflictPolicy::KeepBoth);
    } else {
        app.dialog = Some(crate::app::Dialog::Conflict {
            sources,
            dest,
            cut: !copy,
            count: conflicts.len(),
        });
    }
    app.ui.drag = None;
}

/// Draw the floating drag ghost under the pointer.
pub fn paint_drag_ghost(app: &ManateeApp, ctx: &Context) {
    let Some(drag) = &app.ui.drag else { return };
    let theme = &app.theme;
    let pos = drag.pos;
    let count = drag.paths.len();
    let label = if count == 1 {
        drag.paths[0]
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "1 item".to_string())
    } else {
        format!("{count} item{}", if count == 1 { "" } else { "s" })
    };
    let font = FontId::new(12.0, FontFamily::Proportional);
    let width = ctx.fonts(|f| {
        f.layout_no_wrap(label.clone(), font.clone(), theme.text)
            .size()
            .x
    }) + 54.0;
    let rect = Rect::from_min_size(
        Pos2::new(pos.x + 12.0, pos.y + 10.0),
        Vec2::new(width.min(260.0), 32.0),
    );
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        egui::Id::new("manatee-drag-ghost"),
    ));
    painter.rect_filled(rect, Rounding::same(6.0), theme.toolbar);
    painter.rect_stroke(rect, Rounding::same(6.0), Stroke::new(1.0, theme.accent));
    painter.rect_filled(
        Rect::from_center_size(
            Pos2::new(rect.left() + 17.0, rect.center().y),
            Vec2::splat(18.0),
        ),
        3.0,
        theme.selection_strong,
    );
    painter.text(
        Pos2::new(rect.left() + 32.0, rect.center().y),
        Align2::LEFT_CENTER,
        {
            let mut short: String = label.chars().take(34).collect();
            if label.chars().count() > 34 {
                short.push('…');
            }
            short
        },
        font,
        theme.text,
    );
}
