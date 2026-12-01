//! Small custom-painted widgets used throughout the interface.

use eframe::egui::{
    self, Align2, Color32, FontFamily, FontId, Pos2, Rect, Response, Sense, Stroke, TextureHandle,
    Ui, Vec2,
};

use crate::icons::IconCache;
use crate::theme::Theme;

#[derive(Clone, Copy, Debug)]
#[allow(dead_code)]
/// Simple vector icons painted when no theme icon is available.
#[allow(dead_code)]
pub enum FallbackIcon {
    Folder,
    File,
    Image,
    Search,
    Back,
    Forward,
    Up,
    Home,
    Trash,
    Menu,
    Close,
    Plus,
    Info,
    Grid,
    List,
    Split,
    Refresh,
    Terminal,
    Copy,
    Cut,
    Paste,
    Delete,
    Rename,
    Settings,
    Drive,
    Network,
    Bookmark,
    Warning,
    Check,
    Link,
    Clock,
    SortAsc,
    SortDesc,
}

/// A square icon button that paints a themed icon (or a fallback).
pub fn icon_button(
    ui: &mut Ui,
    icons: &mut IconCache,
    theme: &Theme,
    name: &str,
    fallback: FallbackIcon,
    size: f32,
    enabled: bool,
    selected: bool,
    tooltip: &str,
) -> Response {
    let button_size = Vec2::splat(size + 12.0);
    let (rect, response) = ui.allocate_exact_size(
        button_size,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hovered = enabled && response.hovered();
    if selected {
        ui.painter()
            .rect_filled(rect, egui::Rounding::same(8.0), theme.selection_strong);
        ui.painter().rect_stroke(
            rect,
            egui::Rounding::same(8.0),
            Stroke::new(1.0, theme.brand),
        );
    } else if hovered {
        ui.painter()
            .rect_filled(rect, egui::Rounding::same(8.0), theme.hover);
    }

    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(size));
    let tint = if enabled { None } else { Some(theme.faint) };
    match icons.icon(ui.ctx(), name, size, tint) {
        Some(texture) => {
            ui.painter().image(
                texture.id(),
                icon_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                if enabled {
                    Color32::WHITE
                } else {
                    Color32::from_white_alpha(120)
                },
            );
        }
        None => {
            let color = if enabled { theme.text } else { theme.faint };
            paint_fallback(ui.painter(), icon_rect, fallback, color);
        }
    }

    if !tooltip.is_empty() {
        response.clone().on_hover_text(tooltip);
    }
    response
}

#[allow(dead_code)]
/// A text button with an optional leading icon.
#[allow(dead_code)]
pub fn text_icon_button(
    ui: &mut Ui,
    theme: &Theme,
    label: &str,
    icon: Option<&TextureHandle>,
    fallback: FallbackIcon,
    selected: bool,
    tooltip: &str,
) -> Response {
    let font = FontId::new(12.5, FontFamily::Proportional);
    let text_width = ui.fonts(|f| {
        f.layout_no_wrap(label.to_string(), font.clone(), theme.text)
            .size()
            .x
    });
    let size = Vec2::new(text_width + 38.0, 28.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if selected {
        ui.painter()
            .rect_filled(rect, egui::Rounding::same(5.0), theme.selection_strong);
    } else if response.hovered() {
        ui.painter()
            .rect_filled(rect, egui::Rounding::same(5.0), theme.hover);
    }
    let icon_rect = Rect::from_center_size(
        Pos2::new(rect.left() + 15.0, rect.center().y),
        Vec2::splat(16.0),
    );
    match icon {
        Some(texture) => {
            ui.painter().image(
                texture.id(),
                icon_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        None => paint_fallback(ui.painter(), icon_rect, fallback, theme.text),
    }
    ui.painter().text(
        Pos2::new(rect.left() + 27.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        theme.text,
    );
    if !tooltip.is_empty() {
        response.clone().on_hover_text(tooltip);
    }
    response
}

/// Paint one of the built-in [`FallbackIcon`]s into `rect`.
pub fn paint_fallback(painter: &egui::Painter, rect: Rect, kind: FallbackIcon, color: Color32) {
    let r = rect.shrink(rect.width() * 0.12);
    let stroke = Stroke::new((rect.width() * 0.07).max(1.2), color);
    match kind {
        FallbackIcon::Folder => {
            let tab = Rect::from_min_size(
                Pos2::new(r.left(), r.top()),
                Vec2::new(r.width() * 0.45, r.height() * 0.18),
            );
            painter.rect_filled(tab, 1.5, color);
            painter.rect_stroke(
                Rect::from_min_size(
                    Pos2::new(r.left(), r.top() + r.height() * 0.10),
                    Vec2::new(r.width(), r.height() * 0.9),
                ),
                2.0,
                stroke,
            );
        }
        FallbackIcon::File => {
            painter.rect_stroke(r, 2.0, stroke);
            painter.line_segment(
                [
                    Pos2::new(r.left() + r.width() * 0.25, r.center().y),
                    Pos2::new(r.right() - r.width() * 0.25, r.center().y),
                ],
                stroke,
            );
        }
        FallbackIcon::Image => {
            painter.rect_stroke(r, 2.0, stroke);
            painter.circle_filled(
                Pos2::new(r.left() + r.width() * 0.3, r.top() + r.height() * 0.3),
                r.width() * 0.08,
                color,
            );
            painter.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(r.left() + r.width() * 0.1, r.bottom() - r.height() * 0.15),
                    Pos2::new(r.left() + r.width() * 0.45, r.top() + r.height() * 0.55),
                    Pos2::new(r.left() + r.width() * 0.62, r.bottom() - r.height() * 0.15),
                ],
                color,
                Stroke::NONE,
            ));
        }
        FallbackIcon::Search => {
            painter.circle_stroke(
                Pos2::new(
                    r.center().x - r.width() * 0.08,
                    r.center().y - r.height() * 0.08,
                ),
                r.width() * 0.28,
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(
                        r.center().x + r.width() * 0.13,
                        r.center().y + r.height() * 0.13,
                    ),
                    Pos2::new(r.right() - r.width() * 0.1, r.bottom() - r.height() * 0.1),
                ],
                stroke,
            );
        }
        FallbackIcon::Back | FallbackIcon::Forward => {
            let dir = if matches!(kind, FallbackIcon::Back) {
                -1.0
            } else {
                1.0
            };
            let c = r.center();
            painter.line_segment(
                [
                    Pos2::new(c.x + dir * r.width() * 0.25, r.top() + r.height() * 0.2),
                    Pos2::new(c.x - dir * r.width() * 0.2, c.y),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - dir * r.width() * 0.2, c.y),
                    Pos2::new(c.x + dir * r.width() * 0.25, r.bottom() - r.height() * 0.2),
                ],
                stroke,
            );
        }
        FallbackIcon::Up => {
            let c = r.center();
            painter.line_segment(
                [
                    Pos2::new(c.x, r.bottom() - r.height() * 0.15),
                    Pos2::new(c.x, r.top() + r.height() * 0.15),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - r.width() * 0.3, r.top() + r.height() * 0.45),
                    Pos2::new(c.x, r.top() + r.height() * 0.15),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + r.width() * 0.3, r.top() + r.height() * 0.45),
                    Pos2::new(c.x, r.top() + r.height() * 0.15),
                ],
                stroke,
            );
        }
        FallbackIcon::Home => {
            painter.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(r.left(), r.center().y),
                    Pos2::new(r.center().x, r.top()),
                    Pos2::new(r.right(), r.center().y),
                ],
                color,
                Stroke::NONE,
            ));
            painter.rect_stroke(
                Rect::from_min_max(
                    Pos2::new(r.left() + r.width() * 0.2, r.center().y),
                    Pos2::new(r.right() - r.width() * 0.2, r.bottom()),
                ),
                1.0,
                stroke,
            );
        }
        FallbackIcon::Trash => {
            painter.rect_stroke(
                Rect::from_min_max(
                    Pos2::new(r.left() + r.width() * 0.2, r.top() + r.height() * 0.25),
                    Pos2::new(r.right() - r.width() * 0.2, r.bottom()),
                ),
                1.5,
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(r.left() + r.width() * 0.1, r.top() + r.height() * 0.22),
                    Pos2::new(r.right() - r.width() * 0.1, r.top() + r.height() * 0.22),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(r.center().x - r.width() * 0.18, r.top() + r.height() * 0.1),
                    Pos2::new(r.center().x + r.width() * 0.18, r.top() + r.height() * 0.1),
                ],
                stroke,
            );
        }
        FallbackIcon::Menu => {
            for i in 0..3 {
                let y = r.top() + r.height() * (0.28 + i as f32 * 0.22);
                painter.line_segment(
                    [
                        Pos2::new(r.left() + r.width() * 0.12, y),
                        Pos2::new(r.right() - r.width() * 0.12, y),
                    ],
                    stroke,
                );
            }
        }
        FallbackIcon::Close => {
            painter.line_segment([r.left_top(), r.right_bottom()], stroke);
            painter.line_segment([r.right_top(), r.left_bottom()], stroke);
        }
        FallbackIcon::Plus => {
            painter.line_segment(
                [
                    Pos2::new(r.center().x, r.top() + r.height() * 0.2),
                    Pos2::new(r.center().x, r.bottom() - r.height() * 0.2),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(r.left() + r.width() * 0.2, r.center().y),
                    Pos2::new(r.right() - r.width() * 0.2, r.center().y),
                ],
                stroke,
            );
        }
        FallbackIcon::Info => {
            painter.circle_stroke(r.center(), r.width() * 0.4, stroke);
            painter.text(
                r.center(),
                Align2::CENTER_CENTER,
                "i",
                FontId::proportional(r.height() * 0.65),
                color,
            );
        }
        FallbackIcon::Grid => {
            let cell = r.width() * 0.34;
            for y in 0..2 {
                for x in 0..2 {
                    painter.rect_filled(
                        Rect::from_min_size(
                            Pos2::new(
                                r.left() + x as f32 * cell * 1.3,
                                r.top() + y as f32 * cell * 1.3,
                            ),
                            Vec2::splat(cell),
                        ),
                        1.5,
                        color,
                    );
                }
            }
        }
        FallbackIcon::List => {
            for i in 0..3 {
                let y = r.top() + r.height() * (0.22 + i as f32 * 0.28);
                painter.circle_filled(Pos2::new(r.left() + r.width() * 0.12, y), 1.5, color);
                painter.line_segment(
                    [
                        Pos2::new(r.left() + r.width() * 0.3, y),
                        Pos2::new(r.right() - r.width() * 0.1, y),
                    ],
                    stroke,
                );
            }
        }
        FallbackIcon::Split => {
            painter.rect_stroke(r, 1.5, stroke);
            painter.line_segment(
                [
                    Pos2::new(r.center().x, r.top() + 2.0),
                    Pos2::new(r.center().x, r.bottom() - 2.0),
                ],
                stroke,
            );
        }
        FallbackIcon::Refresh => {
            painter.circle_stroke(r.center(), r.width() * 0.32, stroke);
            painter.line_segment(
                [
                    Pos2::new(r.center().x + r.width() * 0.2, r.top() + r.height() * 0.15),
                    Pos2::new(r.center().x + r.width() * 0.32, r.center().y),
                ],
                stroke,
            );
        }
        FallbackIcon::Terminal => {
            painter.rect_stroke(r, 2.0, stroke);
            painter.line_segment(
                [
                    Pos2::new(r.left() + r.width() * 0.2, r.top() + r.height() * 0.3),
                    Pos2::new(r.left() + r.width() * 0.38, r.center().y),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(r.left() + r.width() * 0.38, r.center().y),
                    Pos2::new(r.left() + r.width() * 0.2, r.bottom() - r.height() * 0.3),
                ],
                stroke,
            );
        }
        FallbackIcon::Copy
        | FallbackIcon::Cut
        | FallbackIcon::Paste
        | FallbackIcon::Delete
        | FallbackIcon::Rename
        | FallbackIcon::Settings
        | FallbackIcon::Drive
        | FallbackIcon::Network
        | FallbackIcon::Bookmark
        | FallbackIcon::Warning
        | FallbackIcon::Check
        | FallbackIcon::Link
        | FallbackIcon::Clock
        | FallbackIcon::SortAsc
        | FallbackIcon::SortDesc => {
            painter.circle_stroke(r.center(), r.width() * 0.38, stroke);
            painter.circle_filled(r.center(), r.width() * 0.12, color);
        }
    }
}

/// A small uppercase section heading.
pub fn section_label(ui: &mut Ui, text: &str, color: Color32) {
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new(text.to_uppercase())
            .size(10.0)
            .color(color)
            .family(FontFamily::Name("bold".into())),
    );
    ui.add_space(1.0);
}

type ElideKey = (String, u32, u32);

fn elide_cache() -> &'static std::sync::Mutex<std::collections::HashMap<ElideKey, String>> {
    static CACHE: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<ElideKey, String>>,
    > = std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

/// Shorten `text` with an ellipsis so it fits `max_width`.
///
/// Results are cached (keyed by text, font size and width) because this is
/// called for every visible row each frame.
pub fn elide(ui: &Ui, text: &str, font: &FontId, max_width: f32) -> String {
    if max_width <= 0.0 {
        return String::new();
    }
    let key = (text.to_string(), font.size as u32, max_width.to_bits());
    if let Ok(cache) = elide_cache().lock() {
        if let Some(hit) = cache.get(&key) {
            return hit.clone();
        }
    }
    let width = |s: &str| {
        ui.fonts(|f| {
            f.layout_no_wrap(s.to_string(), font.clone(), Color32::WHITE)
                .size()
                .x
        })
    };
    if width(text) <= max_width {
        return text.to_string();
    }
    let ellipsis = "…";
    let ellipsis_width = width(ellipsis);
    if ellipsis_width > max_width {
        return String::new();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut low = 0usize;
    let mut high = chars.len();
    while low < high {
        let mid = (low + high + 1) / 2;
        let candidate: String = chars[..mid].iter().collect();
        if width(&candidate) + ellipsis_width <= max_width {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    let mut out: String = chars[..low].iter().collect();
    out.push_str(ellipsis);
    if let Ok(mut cache) = elide_cache().lock() {
        if cache.len() > 8192 {
            cache.clear();
        }
        cache.insert(key, out.clone());
    }
    out
}

/// Paint `text` elided to `rect` and return the string actually drawn.
pub fn paint_elided(
    painter: &egui::Painter,
    rect: Rect,
    text: &str,
    font: FontId,
    color: Color32,
    align: Align2,
) -> String {
    let rect = rect.intersect(painter.clip_rect());
    let ctx = painter.ctx();
    let width = |s: &str| {
        ctx.fonts(|f| {
            f.layout_no_wrap(s.to_string(), font.clone(), Color32::WHITE)
                .size()
                .x
        })
    };
    let mut shown = text.to_string();
    if width(&shown) > rect.width() {
        let ellipsis = "…";
        let ellipsis_width = width(ellipsis);
        let chars: Vec<char> = text.chars().collect();
        let mut low = 0usize;
        let mut high = chars.len();
        while low < high {
            let mid = (low + high + 1) / 2;
            let candidate: String = chars[..mid].iter().collect();
            if width(&candidate) + ellipsis_width <= rect.width() {
                low = mid;
            } else {
                high = mid - 1;
            }
        }
        shown = chars[..low].iter().collect();
        shown.push_str(ellipsis);
    }
    let anchor = Pos2::new(
        match align.x() {
            egui::Align::Min => rect.left(),
            egui::Align::Center => rect.center().x,
            egui::Align::Max => rect.right(),
        },
        match align.y() {
            egui::Align::Min => rect.top(),
            egui::Align::Center => rect.center().y,
            egui::Align::Max => rect.bottom(),
        },
    );
    painter.text(anchor, align, &shown, font, color);
    shown
}

#[allow(dead_code)]
/// Paint centred, wrapped text clipped to `max_lines`.
#[allow(dead_code)]
pub fn paint_wrapped_centered(
    painter: &egui::Painter,
    rect: Rect,
    text: &str,
    font: FontId,
    color: Color32,
    max_lines: usize,
) {
    let galley = painter.layout(text.to_string(), font.clone(), color, rect.width());
    let line_height = font.size * 1.18;
    let clip = Rect::from_min_size(
        rect.min,
        Vec2::new(rect.width(), line_height * max_lines as f32),
    );
    let pos = Pos2::new(rect.center().x - galley.size().x / 2.0, rect.top());
    painter.with_clip_rect(clip).galley(pos, galley, color);
}

/// Draw a small triangle indicating the sort direction.
pub fn draw_sort_arrow(painter: &egui::Painter, center: Pos2, ascending: bool, color: Color32) {
    let size = 3.5;
    let points = if ascending {
        vec![
            Pos2::new(center.x - size, center.y + size * 0.6),
            Pos2::new(center.x + size, center.y + size * 0.6),
            Pos2::new(center.x, center.y - size * 0.7),
        ]
    } else {
        vec![
            Pos2::new(center.x - size, center.y - size * 0.6),
            Pos2::new(center.x + size, center.y - size * 0.6),
            Pos2::new(center.x, center.y + size * 0.7),
        ]
    };
    painter.add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
}

#[allow(dead_code)]
pub fn rounded_fill(painter: &egui::Painter, rect: Rect, color: Color32, radius: f32) {
    painter.rect_filled(rect, egui::Rounding::same(radius), color);
}

/// Vertical rule for horizontal layouts (toolbars, headers).
#[allow(dead_code)]
/// Vertical rule for horizontal layouts (toolbars, headers).
#[allow(dead_code)]
pub fn separator_v(ui: &mut Ui, color: Color32, height: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(1.0, height), Sense::hover());
    ui.painter().line_segment(
        [rect.center_top(), rect.center_bottom()],
        Stroke::new(1.0, color),
    );
}

/// Horizontal rule spanning the available width.
pub fn separator(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().line_segment(
        [rect.left_center(), rect.right_center()],
        Stroke::new(1.0, color),
    );
}
