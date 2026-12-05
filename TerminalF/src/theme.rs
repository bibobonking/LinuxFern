use eframe::egui::{
    self, Color32, FontId, Painter, Pos2, Rect, Rounding, Shape, Stroke, TextStyle, Vec2,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeName {
    Fern,
    Paper,
    Midnight,
    Ember,
}

impl ThemeName {
    pub const ALL: [Self; 4] = [Self::Fern, Self::Paper, Self::Midnight, Self::Ember];

    pub fn label(self) -> &'static str {
        match self {
            Self::Fern => "Fern",
            Self::Paper => "Paper",
            Self::Midnight => "Midnight",
            Self::Ember => "Ember",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Fern => "fern",
            Self::Paper => "paper",
            Self::Midnight => "midnight",
            Self::Ember => "ember",
        }
    }

    pub fn parse(key: &str) -> Self {
        match key.trim().to_lowercase().as_str() {
            "paper" | "light" => Self::Paper,
            "midnight" | "ocean" => Self::Midnight,
            "ember" | "warm" => Self::Ember,
            _ => Self::Fern,
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Fern => Self::Paper,
            Self::Paper => Self::Midnight,
            Self::Midnight => Self::Ember,
            Self::Ember => Self::Fern,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub name: ThemeName,
    pub is_light: bool,
    pub bg: Color32,
    pub panel: Color32,
    pub panel_hi: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub amber: Color32,
    pub red: Color32,
    pub selection: Color32,
    pub ansi: [Color32; 16],
}

impl Theme {
    pub fn from_key(key: &str) -> Self {
        Self::from_name(ThemeName::parse(key))
    }

    pub fn from_name(name: ThemeName) -> Self {
        match name {
            ThemeName::Fern => Self {
                name,
                is_light: false,
                bg: Color32::from_rgb(12, 18, 16),
                panel: Color32::from_rgb(18, 26, 22),
                panel_hi: Color32::from_rgb(27, 38, 32),
                border: Color32::from_rgb(38, 50, 41),
                text: Color32::from_rgb(220, 232, 223),
                muted: Color32::from_rgb(138, 156, 144),
                faint: Color32::from_rgb(78, 95, 83),
                accent: Color32::from_rgb(127, 224, 160),
                accent_soft: Color32::from_rgb(46, 91, 63),
                amber: Color32::from_rgb(230, 185, 128),
                red: Color32::from_rgb(229, 139, 139),
                selection: Color32::from_rgba_unmultiplied(127, 224, 160, 58),
                ansi: [
                    Color32::from_rgb(22, 29, 24),
                    Color32::from_rgb(229, 139, 139),
                    Color32::from_rgb(143, 227, 168),
                    Color32::from_rgb(229, 207, 139),
                    Color32::from_rgb(143, 184, 229),
                    Color32::from_rgb(211, 163, 224),
                    Color32::from_rgb(143, 217, 211),
                    Color32::from_rgb(220, 232, 223),
                    Color32::from_rgb(78, 95, 83),
                    Color32::from_rgb(242, 160, 160),
                    Color32::from_rgb(168, 240, 188),
                    Color32::from_rgb(242, 223, 160),
                    Color32::from_rgb(168, 204, 242),
                    Color32::from_rgb(227, 189, 240),
                    Color32::from_rgb(168, 237, 232),
                    Color32::from_rgb(255, 255, 255),
                ],
            },
            ThemeName::Paper => Self {
                name,
                is_light: true,
                bg: Color32::from_rgb(246, 242, 232),
                panel: Color32::from_rgb(235, 228, 214),
                panel_hi: Color32::from_rgb(222, 213, 196),
                border: Color32::from_rgb(201, 190, 169),
                text: Color32::from_rgb(35, 42, 37),
                muted: Color32::from_rgb(104, 115, 107),
                faint: Color32::from_rgb(154, 162, 152),
                accent: Color32::from_rgb(46, 125, 79),
                accent_soft: Color32::from_rgb(205, 228, 210),
                amber: Color32::from_rgb(158, 103, 42),
                red: Color32::from_rgb(168, 66, 66),
                selection: Color32::from_rgba_unmultiplied(46, 125, 79, 52),
                ansi: [
                    Color32::from_rgb(32, 38, 34),
                    Color32::from_rgb(168, 58, 58),
                    Color32::from_rgb(42, 122, 72),
                    Color32::from_rgb(154, 105, 32),
                    Color32::from_rgb(45, 92, 150),
                    Color32::from_rgb(126, 70, 136),
                    Color32::from_rgb(31, 116, 118),
                    Color32::from_rgb(196, 190, 178),
                    Color32::from_rgb(104, 115, 107),
                    Color32::from_rgb(196, 76, 76),
                    Color32::from_rgb(58, 146, 90),
                    Color32::from_rgb(180, 130, 45),
                    Color32::from_rgb(66, 116, 178),
                    Color32::from_rgb(148, 90, 158),
                    Color32::from_rgb(48, 140, 140),
                    Color32::from_rgb(35, 42, 37),
                ],
            },
            ThemeName::Midnight => Self {
                name,
                is_light: false,
                bg: Color32::from_rgb(9, 16, 22),
                panel: Color32::from_rgb(16, 26, 35),
                panel_hi: Color32::from_rgb(24, 38, 50),
                border: Color32::from_rgb(34, 52, 66),
                text: Color32::from_rgb(220, 231, 238),
                muted: Color32::from_rgb(124, 145, 158),
                faint: Color32::from_rgb(70, 88, 100),
                accent: Color32::from_rgb(127, 216, 207),
                accent_soft: Color32::from_rgb(34, 88, 86),
                amber: Color32::from_rgb(232, 186, 116),
                red: Color32::from_rgb(232, 128, 128),
                selection: Color32::from_rgba_unmultiplied(127, 216, 207, 56),
                ansi: [
                    Color32::from_rgb(18, 28, 36),
                    Color32::from_rgb(226, 128, 128),
                    Color32::from_rgb(132, 215, 160),
                    Color32::from_rgb(226, 196, 132),
                    Color32::from_rgb(128, 174, 226),
                    Color32::from_rgb(198, 156, 226),
                    Color32::from_rgb(127, 216, 207),
                    Color32::from_rgb(220, 231, 238),
                    Color32::from_rgb(70, 88, 100),
                    Color32::from_rgb(238, 150, 150),
                    Color32::from_rgb(154, 234, 180),
                    Color32::from_rgb(240, 214, 154),
                    Color32::from_rgb(154, 198, 240),
                    Color32::from_rgb(218, 178, 240),
                    Color32::from_rgb(154, 238, 230),
                    Color32::from_rgb(255, 255, 255),
                ],
            },
            ThemeName::Ember => Self {
                name,
                is_light: false,
                bg: Color32::from_rgb(23, 16, 15),
                panel: Color32::from_rgb(33, 22, 20),
                panel_hi: Color32::from_rgb(46, 31, 28),
                border: Color32::from_rgb(61, 42, 37),
                text: Color32::from_rgb(240, 229, 216),
                muted: Color32::from_rgb(167, 145, 128),
                faint: Color32::from_rgb(104, 84, 74),
                accent: Color32::from_rgb(224, 164, 88),
                accent_soft: Color32::from_rgb(93, 60, 32),
                amber: Color32::from_rgb(232, 186, 116),
                red: Color32::from_rgb(224, 120, 106),
                selection: Color32::from_rgba_unmultiplied(224, 164, 88, 58),
                ansi: [
                    Color32::from_rgb(31, 22, 20),
                    Color32::from_rgb(218, 116, 104),
                    Color32::from_rgb(166, 196, 126),
                    Color32::from_rgb(224, 180, 104),
                    Color32::from_rgb(142, 166, 196),
                    Color32::from_rgb(198, 142, 166),
                    Color32::from_rgb(132, 196, 184),
                    Color32::from_rgb(240, 229, 216),
                    Color32::from_rgb(104, 84, 74),
                    Color32::from_rgb(236, 142, 128),
                    Color32::from_rgb(186, 216, 146),
                    Color32::from_rgb(240, 200, 126),
                    Color32::from_rgb(162, 186, 216),
                    Color32::from_rgb(218, 162, 186),
                    Color32::from_rgb(152, 216, 204),
                    Color32::from_rgb(255, 255, 255),
                ],
            },
        }
    }
}

pub fn apply_style(ctx: &egui::Context, theme: &Theme, font_size: f32) {
    let mut style = (*ctx.style()).clone();

    let mut visuals = if theme.is_light {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    visuals.override_text_color = Some(theme.text);
    visuals.panel_fill = theme.bg;
    visuals.window_fill = theme.panel;
    visuals.extreme_bg_color = theme.panel;
    visuals.faint_bg_color = theme.panel_hi;
    visuals.code_bg_color = theme.panel_hi;
    visuals.window_stroke = Stroke::new(1.0_f32, theme.border);
    visuals.window_rounding = Rounding::same(10.0);
    visuals.menu_rounding = Rounding::same(8.0);
    visuals.selection.bg_fill = theme.selection;
    visuals.selection.stroke = Stroke::new(1.0_f32, theme.accent);
    visuals.hyperlink_color = theme.accent;
    visuals.warn_fg_color = theme.amber;
    visuals.error_fg_color = theme.red;

    visuals.widgets.noninteractive.bg_fill = theme.panel;
    visuals.widgets.noninteractive.weak_bg_fill = theme.panel;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, theme.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, theme.text);
    visuals.widgets.noninteractive.rounding = Rounding::same(6.0);

    visuals.widgets.inactive.bg_fill = theme.panel_hi;
    visuals.widgets.inactive.weak_bg_fill = theme.panel_hi;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, theme.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, theme.text);
    visuals.widgets.inactive.rounding = Rounding::same(6.0);

    visuals.widgets.hovered.bg_fill = theme.panel_hi;
    visuals.widgets.hovered.weak_bg_fill = theme.panel_hi;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, theme.accent);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, theme.text);
    visuals.widgets.hovered.rounding = Rounding::same(6.0);

    visuals.widgets.active.bg_fill = theme.accent_soft;
    visuals.widgets.active.weak_bg_fill = theme.accent_soft;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, theme.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, theme.text);
    visuals.widgets.active.rounding = Rounding::same(6.0);

    visuals.widgets.open.bg_fill = theme.panel_hi;
    visuals.widgets.open.weak_bg_fill = theme.panel_hi;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, theme.border);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, theme.text);
    visuals.widgets.open.rounding = Rounding::same(6.0);

    visuals.button_frame = true;
    visuals.striped = false;
    style.visuals = visuals;

    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.button_padding = Vec2::new(10.0, 4.0);
    style.spacing.interact_size = Vec2::new(24.0, 22.0);

    style
        .text_styles
        .insert(TextStyle::Body, FontId::proportional(13.0));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::proportional(12.5));
    style
        .text_styles
        .insert(TextStyle::Small, FontId::proportional(11.0));
    style
        .text_styles
        .insert(TextStyle::Heading, FontId::proportional(18.0));
    style
        .text_styles
        .insert(TextStyle::Monospace, FontId::monospace(font_size));

    ctx.set_style(style);
}

/// A small fern mark: one stem and three alternating frond pairs.
pub fn paint_fern(painter: &Painter, rect: Rect, color: Color32, width: f32) {
    let stroke = Stroke::new(width, color);
    let bottom = rect.bottom() - rect.height() * 0.06;
    let top = rect.top() + rect.height() * 0.08;
    let cx = rect.center().x;
    let stem = vec![
        Pos2::new(cx, bottom),
        Pos2::new(cx - rect.width() * 0.035, rect.center().y),
        Pos2::new(cx, top),
    ];
    painter.add(Shape::line(stem, stroke));

    for i in 0..4 {
        let t = 0.18 + i as f32 * 0.17;
        let y = rect.bottom() - rect.height() * t;
        let len = rect.height() * (0.28 - i as f32 * 0.045);
        let rise = len * 0.52;
        let left = Pos2::new(cx - len, y - rise);
        let right = Pos2::new(cx + len, y - rise);
        painter.line_segment([Pos2::new(cx, y), left], stroke);
        painter.line_segment([Pos2::new(cx, y), right], stroke);

        let leaf = rect.height() * 0.045;
        painter.line_segment(
            [left, Pos2::new(left.x - leaf * 0.4, left.y + leaf)],
            stroke,
        );
        painter.line_segment(
            [right, Pos2::new(right.x + leaf * 0.4, right.y + leaf)],
            stroke,
        );
    }
}

pub fn xterm_color(index: u8) -> Color32 {
    if index < 16 {
        return Color32::from_rgb(128, 128, 128);
    }
    if index < 232 {
        let i = index - 16;
        let r = i / 36;
        let g = (i % 36) / 6;
        let b = i % 6;
        let component = |v: u8| -> u8 {
            if v == 0 {
                0
            } else {
                55 + v * 40
            }
        };
        return Color32::from_rgb(component(r), component(g), component(b));
    }
    let level = 8 + (index - 232) * 10;
    Color32::from_rgb(level, level, level)
}
