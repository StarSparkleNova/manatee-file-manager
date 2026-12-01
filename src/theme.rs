//! Manatee's visual language: a dark and light palette.

use eframe::egui::{
    self, Color32, FontData, FontDefinitions, FontFamily, FontId, Margin, Rounding, Shadow, Stroke,
    TextStyle, Vec2,
};

// ---------------------------------------------------------------------------
// Palette
// ---------------------------------------------------------------------------

/// The full colour palette plus derived egui styling.
#[derive(Clone, Debug)]
pub struct Theme {
    pub dark: bool,
    pub bg: Color32,
    pub panel: Color32,
    pub toolbar: Color32,
    pub view: Color32,
    pub view_alt: Color32,
    pub sidebar: Color32,
    pub border: Color32,
    pub border_soft: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub faint: Color32,
    pub accent: Color32,
    #[allow(dead_code)]
    pub accent_hover: Color32,
    /// Deep brand colour used for the app mark and active chrome.
    pub brand: Color32,
    /// Tinted surface derived from the brand colour (active tabs, badges).
    pub brand_soft: Color32,
    pub selection: Color32,
    pub selection_strong: Color32,
    pub hover: Color32,
    pub red: Color32,
    pub green: Color32,
    pub yellow: Color32,
    pub tab_active: Color32,
    pub tab_inactive: Color32,
    pub shadow: Color32,
    pub on_accent: Color32,
}

// ---------------------------------------------------------------------------
// System colour scheme
// ---------------------------------------------------------------------------

/// Colours read from the desktop's active colour scheme.
#[derive(Clone, Copy, Debug)]
pub struct SystemColors {
    pub window_bg: Color32,
    pub view_bg: Color32,
    pub text: Color32,
    #[allow(dead_code)]
    pub accent: Color32,
    pub border: Color32,
    pub dark: bool,
}

/// Parse a `R,G,B` triple as used in `kdeglobals`.
/// Parse a `R,G,B` triple as used in `kdeglobals`.
fn parse_rgb(value: &str) -> Option<Color32> {
    let mut parts = value.split(',').map(|p| p.trim().parse::<u8>());
    let r = parts.next()?.ok()?;
    let g = parts.next()?.ok()?;
    let b = parts.next()?.ok()?;
    Some(Color32::from_rgb(r, g, b))
}

/// Relative luminance (WCAG formula) used for contrast checks.
fn luminance(c: Color32) -> f64 {
    let linear = |v: u8| {
        let v = v as f64 / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(c.r()) + 0.7152 * linear(c.g()) + 0.0722 * linear(c.b())
}

/// Contrast ratio between two colours (1.0–21.0).
fn contrast(a: Color32, b: Color32) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Read the desktop's active colour scheme, if one can be found.
///
/// KDE writes the colours to `kdeglobals`; other desktops are checked through
/// `~/.config` fallbacks. Anything unreadable simply yields `None` and the
/// built-in palette is used instead.
/// Read the desktop's active colour scheme, if one can be found.
///
/// KDE writes it to `kdeglobals`; anything unreadable yields `None` and the
/// built-in palette is used instead.
pub fn system_colors() -> Option<SystemColors> {
    let mut candidates = Vec::new();
    if let Some(config) = dirs::config_dir() {
        candidates.push(config.join("kdeglobals"));
        candidates.push(config.join("kdeglobals.bak"));
    }
    if let Some(home) = dirs::home_dir() {
        candidates.push(home.join(".config/kdeglobals"));
    }

    for path in candidates {
        let Ok(contents) = std::fs::read_to_string(&path) else {
            continue;
        };
        let mut section = String::new();
        let mut window_bg = None;
        let mut view_bg = None;
        let mut text = None;
        let mut accent = None;
        for line in contents.lines() {
            let line = line.trim();
            if line.starts_with('[') && line.ends_with(']') {
                section = line[1..line.len() - 1].to_string();
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim();
            let value = value.trim();
            match (section.as_str(), key) {
                ("Colors:Window", "BackgroundNormal") => window_bg = parse_rgb(value),
                ("Colors:View", "BackgroundNormal") => view_bg = parse_rgb(value),
                ("Colors:View", "ForegroundNormal") | ("Colors:Window", "ForegroundNormal") => {
                    text = parse_rgb(value)
                }
                ("Colors:View", "DecorationFocus")
                | ("Colors:Window", "DecorationFocus")
                | ("Colors:Selection", "BackgroundNormal") => accent = parse_rgb(value),
                _ => {}
            }
        }
        let (Some(window_bg), Some(view_bg), Some(text), Some(accent)) =
            (window_bg, view_bg, text, accent)
        else {
            continue;
        };
        let dark = luminance(window_bg) < 0.35;
        // Only trust the scheme if it is actually readable.
        if contrast(text, window_bg) < 2.0 {
            continue;
        }
        let border = if dark {
            mix(window_bg, Color32::WHITE, 0.14)
        } else {
            mix(window_bg, Color32::BLACK, 0.16)
        };
        return Some(SystemColors {
            window_bg,
            view_bg,
            text,
            accent,
            border,
            dark,
        });
    }
    None
}

/// Linear blend between two colours (`t = 0` → `a`, `t = 1` → `b`).
fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let blend = |x: u8, y: u8| (x as f32 * (1.0 - t) + y as f32 * t).round() as u8;
    Color32::from_rgb(
        blend(a.r(), b.r()),
        blend(a.g(), b.g()),
        blend(a.b(), b.b()),
    )
}

// ---------------------------------------------------------------------------
// Theme construction and application
// ---------------------------------------------------------------------------

impl Theme {
    /// Build a theme, optionally aligned with the desktop's colour scheme.
    pub fn for_system(dark_preference: bool) -> Self {
        match system_colors() {
            Some(colors) => Self::from_system(&colors),
            None => Self::new(dark_preference),
        }
    }

    fn from_system(colors: &SystemColors) -> Self {
        let mut theme = Self::new(colors.dark);
        theme.dark = colors.dark;
        theme.bg = colors.window_bg;
        theme.panel = colors.window_bg;
        theme.sidebar = mix(
            colors.window_bg,
            if colors.dark {
                Color32::BLACK
            } else {
                Color32::WHITE
            },
            0.05,
        );
        theme.toolbar = mix(
            colors.window_bg,
            if colors.dark {
                Color32::WHITE
            } else {
                Color32::BLACK
            },
            0.06,
        );
        theme.view = colors.view_bg;
        theme.view_alt = mix(
            colors.view_bg,
            if colors.dark {
                Color32::WHITE
            } else {
                Color32::BLACK
            },
            0.04,
        );
        theme.border = colors.border;
        theme.border_soft = mix(
            colors.window_bg,
            if colors.dark {
                Color32::WHITE
            } else {
                Color32::BLACK
            },
            0.08,
        );
        theme.text = colors.text;
        theme.dim = mix(colors.text, colors.window_bg, 0.38);
        theme.faint = mix(colors.text, colors.window_bg, 0.58);
        // Keep the desktop's neutrals but always wear the Manatee accent so the
        // app keeps its own identity on any colour scheme.
        let accent = if colors.dark {
            Color32::from_rgb(0x2c, 0xc2, 0xbe)
        } else {
            Color32::from_rgb(0x0e, 0x8c, 0x8c)
        };
        theme.accent = accent;
        theme.accent_hover = mix(accent, Color32::WHITE, 0.22);
        theme.brand = if colors.dark {
            Color32::from_rgb(0x1f, 0x6f, 0x72)
        } else {
            accent
        };
        theme.brand_soft = mix(
            colors.window_bg,
            accent,
            if colors.dark { 0.22 } else { 0.14 },
        );
        theme.selection = Color32::from_rgba_unmultiplied(
            accent.r(),
            accent.g(),
            accent.b(),
            if colors.dark { 46 } else { 38 },
        );
        theme.selection_strong = Color32::from_rgba_unmultiplied(
            accent.r(),
            accent.g(),
            accent.b(),
            if colors.dark { 88 } else { 76 },
        );
        theme.hover = mix(
            colors.window_bg,
            accent,
            if colors.dark { 0.14 } else { 0.09 },
        );
        theme.tab_active = theme.brand_soft;
        theme.tab_inactive = colors.window_bg;
        theme.on_accent = if luminance(accent) > 0.45 {
            Color32::from_rgb(0x08, 0x1a, 0x1c)
        } else {
            Color32::WHITE
        };
        theme
    }

    pub fn new(dark: bool) -> Self {
        if dark {
            Self {
                dark,
                bg: Color32::from_rgb(0x0d, 0x16, 0x19),
                panel: Color32::from_rgb(0x13, 0x1f, 0x23),
                toolbar: Color32::from_rgb(0x17, 0x27, 0x2b),
                view: Color32::from_rgb(0x10, 0x1b, 0x1f),
                view_alt: Color32::from_rgb(0x14, 0x21, 0x25),
                sidebar: Color32::from_rgb(0x0c, 0x14, 0x17),
                border: Color32::from_rgb(0x24, 0x36, 0x3a),
                border_soft: Color32::from_rgb(0x1c, 0x2b, 0x2f),
                text: Color32::from_rgb(0xe4, 0xf1, 0xf1),
                dim: Color32::from_rgb(0x93, 0xaa, 0xad),
                faint: Color32::from_rgb(0x69, 0x81, 0x85),
                accent: Color32::from_rgb(0x2c, 0xc2, 0xbe),
                accent_hover: Color32::from_rgb(0x55, 0xd6, 0xd1),
                brand: Color32::from_rgb(0x1f, 0x6f, 0x72),
                brand_soft: Color32::from_rgb(0x16, 0x33, 0x36),
                selection: Color32::from_rgba_unmultiplied(0x2c, 0xc2, 0xbe, 46),
                selection_strong: Color32::from_rgba_unmultiplied(0x2c, 0xc2, 0xbe, 88),
                hover: Color32::from_rgb(0x1b, 0x2c, 0x30),
                red: Color32::from_rgb(0xe0, 0x5a, 0x6b),
                green: Color32::from_rgb(0x3f, 0xc0, 0x7a),
                yellow: Color32::from_rgb(0xf2, 0xb4, 0x5c),
                tab_active: Color32::from_rgb(0x16, 0x33, 0x36),
                tab_inactive: Color32::from_rgb(0x0d, 0x16, 0x19),
                shadow: Color32::from_black_alpha(110),
                on_accent: Color32::from_rgb(0x08, 0x1a, 0x1c),
            }
        } else {
            Self {
                dark,
                bg: Color32::from_rgb(0xe6, 0xf0, 0xf0),
                panel: Color32::from_rgb(0xf7, 0xfb, 0xfb),
                toolbar: Color32::from_rgb(0xed, 0xf5, 0xf5),
                view: Color32::from_rgb(0xff, 0xff, 0xff),
                view_alt: Color32::from_rgb(0xf2, 0xf8, 0xf8),
                sidebar: Color32::from_rgb(0xe2, 0xee, 0xee),
                border: Color32::from_rgb(0xc4, 0xd8, 0xd8),
                border_soft: Color32::from_rgb(0xd9, 0xe7, 0xe7),
                text: Color32::from_rgb(0x0f, 0x25, 0x28),
                dim: Color32::from_rgb(0x4c, 0x69, 0x6d),
                faint: Color32::from_rgb(0x77, 0x93, 0x97),
                accent: Color32::from_rgb(0x0e, 0x8c, 0x8c),
                accent_hover: Color32::from_rgb(0x0a, 0x74, 0x74),
                brand: Color32::from_rgb(0x0e, 0x8c, 0x8c),
                brand_soft: Color32::from_rgb(0xd5, 0xed, 0xed),
                selection: Color32::from_rgba_unmultiplied(0x0e, 0x8c, 0x8c, 38),
                selection_strong: Color32::from_rgba_unmultiplied(0x0e, 0x8c, 0x8c, 76),
                hover: Color32::from_rgb(0xdf, 0xf1, 0xf1),
                red: Color32::from_rgb(0xc2, 0x3c, 0x4e),
                green: Color32::from_rgb(0x1d, 0x8a, 0x55),
                yellow: Color32::from_rgb(0xc2, 0x7a, 0x12),
                tab_active: Color32::from_rgb(0xd5, 0xed, 0xed),
                tab_inactive: Color32::from_rgb(0xe6, 0xf0, 0xf0),
                shadow: Color32::from_black_alpha(40),
                on_accent: Color32::from_rgb(0xff, 0xff, 0xff),
            }
        }
    }

    /// Install fonts and push the palette into egui's style.
    pub fn apply(&self, ctx: &egui::Context) {
        install_fonts(ctx);

        let mut style = (*ctx.style()).clone();
        let mut visuals = if self.dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };

        visuals.dark_mode = self.dark;
        visuals.override_text_color = None;
        visuals.panel_fill = self.panel;
        visuals.window_fill = self.panel;
        visuals.window_stroke = Stroke::new(1.0, self.border);
        visuals.window_rounding = Rounding::same(8.0);
        visuals.menu_rounding = Rounding::same(6.0);
        visuals.extreme_bg_color = self.view;
        visuals.faint_bg_color = self.view_alt;
        visuals.code_bg_color = self.view_alt;
        visuals.hyperlink_color = self.accent;
        visuals.warn_fg_color = self.yellow;
        visuals.error_fg_color = self.red;
        visuals.selection.bg_fill = self.selection_strong;
        visuals.selection.stroke = Stroke::new(1.0, self.accent);
        visuals.window_shadow = Shadow {
            offset: Vec2::new(0.0, 6.0),
            blur: 24.0,
            spread: 0.0,
            color: self.shadow,
        };
        visuals.popup_shadow = Shadow {
            offset: Vec2::new(0.0, 4.0),
            blur: 16.0,
            spread: 0.0,
            color: self.shadow,
        };
        visuals.window_highlight_topmost = false;

        let rounding = Rounding::same(5.0);
        visuals.widgets.noninteractive.bg_fill = self.panel;
        visuals.widgets.noninteractive.weak_bg_fill = self.panel;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, self.border);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, self.text);
        visuals.widgets.noninteractive.rounding = rounding;

        visuals.widgets.inactive.bg_fill = self.view_alt;
        visuals.widgets.inactive.weak_bg_fill = self.view_alt;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, self.border_soft);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, self.text);
        visuals.widgets.inactive.rounding = rounding;

        visuals.widgets.hovered.bg_fill = self.hover;
        visuals.widgets.hovered.weak_bg_fill = self.hover;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, self.border);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, self.text);
        visuals.widgets.hovered.rounding = rounding;

        visuals.widgets.active.bg_fill = self.accent;
        visuals.widgets.active.weak_bg_fill = self.accent;
        visuals.widgets.active.bg_stroke = Stroke::new(1.0, self.accent);
        visuals.widgets.active.fg_stroke = Stroke::new(1.0, self.on_accent);
        visuals.widgets.active.rounding = rounding;

        visuals.widgets.open.bg_fill = self.hover;
        visuals.widgets.open.weak_bg_fill = self.hover;
        visuals.widgets.open.bg_stroke = Stroke::new(1.0, self.border);
        visuals.widgets.open.fg_stroke = Stroke::new(1.0, self.text);
        visuals.widgets.open.rounding = rounding;

        style.visuals = visuals;
        style.spacing.item_spacing = Vec2::new(6.0, 4.0);
        style.spacing.button_padding = Vec2::new(9.0, 5.0);
        style.spacing.menu_margin = Margin::same(6.0);
        style.spacing.window_margin = Margin::same(10.0);
        style.spacing.interact_size = Vec2::new(30.0, 24.0);
        style.spacing.indent = 16.0;
        style.spacing.slider_width = 110.0;
        style.spacing.scroll.floating = true;
        style.spacing.scroll.bar_width = 10.0;
        style.spacing.scroll.floating_width = 5.0;
        style.spacing.scroll.handle_min_length = 28.0;
        style.spacing.scroll.bar_inner_margin = 4.0;
        style.animation_time = 0.10;
        style.interaction.tooltip_delay = 0.35;
        style.interaction.show_tooltips_only_when_still = true;

        style.text_styles.insert(
            TextStyle::Heading,
            FontId::new(16.0, FontFamily::Name("bold".into())),
        );
        style
            .text_styles
            .insert(TextStyle::Body, FontId::new(13.5, FontFamily::Proportional));
        style.text_styles.insert(
            TextStyle::Button,
            FontId::new(13.0, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Small,
            FontId::new(11.5, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Monospace,
            FontId::new(12.5, FontFamily::Monospace),
        );

        ctx.set_style(style);
    }

    pub fn row_height(&self) -> f32 {
        27.0
    }

    pub fn toast_bg(&self) -> Color32 {
        if self.dark {
            Color32::from_rgb(0x2f, 0x35, 0x3a)
        } else {
            Color32::from_rgb(0x2f, 0x35, 0x3a)
        }
    }
}

/// Register the system Noto fonts (with fallbacks) with egui.
fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let regular = "/usr/share/fonts/google-noto/NotoSans-Regular.ttf";
    if let Ok(bytes) = std::fs::read(regular) {
        fonts
            .font_data
            .insert("manatee-sans".into(), FontData::from_owned(bytes).into());
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "manatee-sans".into());
    }

    let bold = "/usr/share/fonts/google-noto/NotoSans-Bold.ttf";
    let mut bold_family = Vec::new();
    if let Ok(bytes) = std::fs::read(bold) {
        fonts
            .font_data
            .insert("manatee-bold".into(), FontData::from_owned(bytes).into());
        bold_family.push("manatee-bold".into());
    }
    if bold_family.is_empty() {
        bold_family = fonts
            .families
            .get(&FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();
    }
    fonts
        .families
        .insert(FontFamily::Name("bold".into()), bold_family);

    let mono = "/usr/share/fonts/google-noto/NotoSansMono-Regular.ttf";
    if let Ok(bytes) = std::fs::read(mono) {
        fonts
            .font_data
            .insert("manatee-mono".into(), FontData::from_owned(bytes).into());
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, "manatee-mono".into());
    }

    ctx.set_fonts(fonts);
}
