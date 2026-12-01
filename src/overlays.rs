//! Floating overlays: operation progress, notifications and external drop hints.

use std::time::Duration;

use eframe::egui::{
    self, Align, Align2, Color32, Context, FontFamily, FontId, Frame, Id, Layout, Margin, Pos2,
    Rect, RichText, Rounding, Stroke, Vec2,
};

use crate::app::{ManateeApp, ToastKind};
use crate::fs as fsu;
use crate::theme::Theme;
use crate::view;
use crate::widgets::{self, FallbackIcon};

impl ManateeApp {
    /// Render floating overlays: drag ghost, drop hint, jobs and toasts.
    pub fn render_overlays(&mut self, ctx: &Context) {
        view::resolve_drag(self, ctx);
        view::paint_drag_ghost(self, ctx);

        let theme = self.theme.clone();
        if self.ui.external_hover {
            paint_external_drop(self, ctx, &theme);
        }
        if self.ui.show_ops || self.ops.running() > 0 {
            operations_panel(self, ctx, &theme);
        }
        toasts_panel(self, ctx, &theme);
        self.ui
            .toasts
            .retain(|toast| toast.created.elapsed() < Duration::from_secs(6));
    }
} // impl ManateeApp

// ---------------------------------------------------------------------------
// Operations
// ---------------------------------------------------------------------------

/// Floating panel listing background jobs with progress/cancel.
fn operations_panel(app: &mut ManateeApp, ctx: &Context, theme: &Theme) {
    let running = app.ops.running();
    let mut close = false;
    egui::Area::new(Id::new("manatee-operations"))
        .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-12.0, -38.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            Frame::none()
                .fill(theme.toolbar)
                .rounding(Rounding::same(8.0))
                .stroke(Stroke::new(1.0, theme.border))
                .inner_margin(Margin::same(10.0))
                .show(ui, |ui| {
                    ui.set_width(320.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(if running == 0 {
                                "File Operations".to_string()
                            } else {
                                format!("File Operations · {running} running")
                            })
                            .size(12.5)
                            .family(FontFamily::Name("bold".into()))
                            .color(theme.text),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if widgets::icon_button(
                                ui,
                                &mut app.icons,
                                theme,
                                "window-close",
                                FallbackIcon::Close,
                                10.0,
                                true,
                                false,
                                "Hide",
                            )
                            .clicked()
                            {
                                close = true;
                            }
                        });
                    });
                    ui.add_space(4.0);
                    if app.ops.jobs.is_empty() {
                        ui.label(
                            RichText::new("No operations running.")
                                .size(11.0)
                                .color(theme.faint),
                        );
                        return;
                    }
                    egui::ScrollArea::vertical()
                        .max_height(230.0)
                        .show(ui, |ui| {
                            for job in &app.ops.jobs {
                                let Ok(state) = job.shared.lock() else {
                                    continue;
                                };
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(&state.title).size(11.5).color(theme.text),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if !state.finished {
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("Cancel").size(10.5),
                                                    )
                                                    .frame(false),
                                                )
                                                .clicked()
                                            {
                                                state.request_cancel();
                                            }
                                        }
                                    });
                                });
                                let fraction = state.fraction();
                                let text = if state.total_bytes > 0 {
                                    format!(
                                        "{} of {}",
                                        fsu::format_size(state.done_bytes),
                                        fsu::format_size(state.total_bytes)
                                    )
                                } else if state.total_items > 0 {
                                    format!(
                                        "{} of {} item{}",
                                        state.done_items,
                                        state.total_items,
                                        if state.total_items == 1 { "" } else { "s" }
                                    )
                                } else {
                                    String::new()
                                };
                                ui.add(
                                    egui::ProgressBar::new(fraction)
                                        .desired_width(300.0)
                                        .text(RichText::new(text).size(10.0))
                                        .fill(theme.accent),
                                );
                                if !state.detail.is_empty() {
                                    ui.label(
                                        RichText::new(widgets::elide(
                                            ui,
                                            &state.detail,
                                            &FontId::new(10.0, FontFamily::Proportional),
                                            294.0,
                                        ))
                                        .size(10.0)
                                        .color(theme.faint),
                                    );
                                }
                                ui.add_space(4.0);
                            }
                        });
                });
        });
    if close {
        app.ui.show_ops = false;
    }
}

// ---------------------------------------------------------------------------
// Toasts
// ---------------------------------------------------------------------------

/// Stack of transient notifications in the top-right.
fn toasts_panel(app: &mut ManateeApp, ctx: &Context, theme: &Theme) {
    if app.ui.toasts.is_empty() {
        return;
    }
    let mut dismiss: Option<usize> = None;
    egui::Area::new(Id::new("manatee-toasts"))
        .anchor(Align2::RIGHT_TOP, Vec2::new(-12.0, 52.0))
        .order(egui::Order::Tooltip)
        .show(ctx, |ui| {
            for (index, toast) in app.ui.toasts.iter().enumerate() {
                let color = match toast.kind {
                    ToastKind::Info => theme.accent,
                    ToastKind::Success => theme.green,
                    ToastKind::Error => theme.red,
                };
                let response = Frame::none()
                    .fill(theme.toast_bg())
                    .rounding(Rounding::same(6.0))
                    .stroke(Stroke::new(1.0, theme.border))
                    .inner_margin(Margin {
                        left: 0.0,
                        right: 10.0,
                        top: 7.0,
                        bottom: 7.0,
                    })
                    .show(ui, |ui| {
                        ui.set_max_width(360.0);
                        ui.horizontal(|ui| {
                            let (bar, _) =
                                ui.allocate_exact_size(Vec2::new(3.0, 18.0), egui::Sense::hover());
                            ui.painter().rect_filled(bar, Rounding::same(2.0), color);
                            ui.add_space(5.0);
                            let icon_rect = Rect::from_center_size(
                                Pos2::new(ui.cursor().left() + 7.0, ui.cursor().top() + 9.0),
                                Vec2::splat(13.0),
                            );
                            let (_, area) = ui.allocate_space(Vec2::new(18.0, 18.0));
                            let centered = Rect::from_center_size(area.center(), Vec2::splat(13.0));
                            let fallback = match toast.kind {
                                ToastKind::Success => FallbackIcon::Check,
                                ToastKind::Error => FallbackIcon::Warning,
                                ToastKind::Info => FallbackIcon::Info,
                            };
                            widgets::paint_fallback(ui.painter(), centered, fallback, color);
                            let _ = icon_rect;
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&toast.text)
                                        .size(11.5)
                                        .color(Color32::from_rgb(0xef, 0xf0, 0xf1)),
                                )
                                .wrap(),
                            );
                        });
                    })
                    .response;
                if response.clicked() {
                    dismiss = Some(index);
                }
                ui.add_space(4.0);
            }
        });
    if let Some(index) = dismiss {
        app.ui.toasts.remove(index);
    }
}

// ---------------------------------------------------------------------------
// External drop hint
// ---------------------------------------------------------------------------

/// Highlight the pane when files are dragged in from another app.
fn paint_external_drop(app: &ManateeApp, ctx: &Context, theme: &Theme) {
    let Some(pane) = app.active_pane() else {
        return;
    };
    if pane.is_trash() {
        return;
    }
    let rect = pane.content_rect;
    if !rect.is_positive() {
        return;
    }
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        Id::new("manatee-external-drop"),
    ));
    painter.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(61, 174, 233, 26));
    painter.rect_stroke(rect.shrink(2.0), 4.0, Stroke::new(2.0, theme.accent));
    let center = rect.center();
    painter.rect_filled(
        Rect::from_center_size(center, Vec2::new(280.0, 64.0)),
        Rounding::same(8.0),
        theme.toolbar,
    );
    painter.text(
        Pos2::new(center.x, center.y - 10.0),
        Align2::CENTER_CENTER,
        "Drop files to copy them here",
        FontId::new(13.0, FontFamily::Name("bold".into())),
        theme.text,
    );
    painter.text(
        Pos2::new(center.x, center.y + 12.0),
        Align2::CENTER_CENTER,
        fsu::display_path(&pane.path),
        FontId::new(10.5, FontFamily::Proportional),
        theme.faint,
    );
    let _ = theme;
}
