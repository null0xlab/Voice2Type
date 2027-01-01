use egui::{
    Color32, Context, CornerRadius, FontFamily, FontId, Stroke, TextStyle, ThemePreference,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MicState {
    Idle,
    Listening,
    Processing,
    Paused,
    Error,
}

impl MicState {
    pub const ALL: [MicState; 5] = [
        MicState::Idle,
        MicState::Listening,
        MicState::Processing,
        MicState::Paused,
        MicState::Error,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Idle => "Idle",
            Self::Listening => "Listening",
            Self::Processing => "Processing",
            Self::Paused => "Paused",
            Self::Error => "Error",
        }
    }

    pub const fn tray_tooltip(self) -> &'static str {
        match self {
            Self::Idle => "Voice2Type - Idle",
            Self::Listening => "Voice2Type - Listening",
            Self::Processing => "Voice2Type - Processing",
            Self::Paused => "Voice2Type - Paused",
            Self::Error => "Voice2Type - Error",
        }
    }

    pub fn color(self, palette: &Palette) -> Color32 {
        match self {
            Self::Idle => palette.state_idle,
            Self::Listening => palette.state_active,
            Self::Processing => palette.state_processing,
            Self::Paused => palette.state_paused,
            Self::Error => palette.state_error,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub dark: bool,
    pub surface: Color32,
    pub surface_raised: Color32,
    pub surface_sunken: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    pub text_faint: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub on_accent: Color32,
    pub danger: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub state_idle: Color32,
    pub state_active: Color32,
    pub state_processing: Color32,
    pub state_paused: Color32,
    pub state_error: Color32,
    pub glyph: Color32,
    pub bubble_bg: Color32,
    pub bubble_border: Color32,
    pub bubble_text: Color32,
    pub menu_bg: Color32,
    pub menu_hover: Color32,
    pub shadow: Color32,
}

pub const LIGHT: Palette = Palette {
    dark: false,
    surface: Color32::from_rgb(247, 248, 250),
    surface_raised: Color32::from_rgb(255, 255, 255),
    surface_sunken: Color32::from_rgb(238, 240, 244),
    border: Color32::from_rgb(216, 220, 227),
    border_strong: Color32::from_rgb(180, 187, 198),
    text: Color32::from_rgb(22, 24, 29),
    text_muted: Color32::from_rgb(84, 94, 108),
    text_faint: Color32::from_rgb(125, 135, 150),
    accent: Color32::from_rgb(37, 99, 235),
    accent_hover: Color32::from_rgb(29, 78, 216),
    on_accent: Color32::from_rgb(255, 255, 255),
    danger: Color32::from_rgb(185, 28, 28),
    success: Color32::from_rgb(21, 128, 61),
    warning: Color32::from_rgb(146, 64, 14),
    state_idle: Color32::from_rgb(96, 106, 120),
    state_active: Color32::from_rgb(37, 99, 235),
    state_processing: Color32::from_rgb(71, 85, 105),
    state_paused: Color32::from_rgb(180, 83, 9),
    state_error: Color32::from_rgb(220, 38, 38),
    glyph: Color32::from_rgb(255, 255, 255),
    bubble_bg: Color32::from_rgb(28, 32, 40),
    bubble_border: Color32::from_rgb(52, 58, 70),
    bubble_text: Color32::from_rgb(245, 247, 250),
    menu_bg: Color32::from_rgb(255, 255, 255),
    menu_hover: Color32::from_rgb(233, 239, 252),
    shadow: Color32::from_rgb(15, 20, 30),
};

pub const DARK: Palette = Palette {
    dark: true,
    surface: Color32::from_rgb(22, 24, 29),
    surface_raised: Color32::from_rgb(32, 35, 42),
    surface_sunken: Color32::from_rgb(16, 18, 22),
    border: Color32::from_rgb(52, 58, 70),
    border_strong: Color32::from_rgb(82, 90, 106),
    text: Color32::from_rgb(241, 243, 245),
    text_muted: Color32::from_rgb(168, 177, 190),
    text_faint: Color32::from_rgb(128, 138, 152),
    accent: Color32::from_rgb(96, 165, 250),
    accent_hover: Color32::from_rgb(59, 130, 246),
    on_accent: Color32::from_rgb(12, 20, 36),
    danger: Color32::from_rgb(248, 113, 113),
    success: Color32::from_rgb(74, 222, 128),
    warning: Color32::from_rgb(251, 191, 36),
    state_idle: Color32::from_rgb(110, 120, 136),
    state_active: Color32::from_rgb(59, 130, 246),
    state_processing: Color32::from_rgb(100, 112, 130),
    state_paused: Color32::from_rgb(217, 119, 6),
    state_error: Color32::from_rgb(239, 68, 68),
    glyph: Color32::from_rgb(255, 255, 255),
    bubble_bg: Color32::from_rgb(36, 40, 49),
    bubble_border: Color32::from_rgb(64, 71, 86),
    bubble_text: Color32::from_rgb(245, 247, 250),
    menu_bg: Color32::from_rgb(32, 35, 42),
    menu_hover: Color32::from_rgb(47, 58, 82),
    shadow: Color32::from_rgb(0, 0, 0),
};

impl Palette {
    pub const fn for_mode(dark: bool) -> Self {
        if dark { DARK } else { LIGHT }
    }

    pub fn muted_on_raised(&self) -> Color32 {
        self.text_muted
    }
}

pub const BENGALI_FONT_NAME: &str = "NotoSansBengali";
pub const BENGALI_FONT_BYTES: &[u8] =
    include_bytes!("../../../assets/fonts/NotoSansBengali-Regular.ttf");

pub fn install_fonts(ctx: &Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        BENGALI_FONT_NAME.to_string(),
        std::sync::Arc::new(egui::FontData::from_static(BENGALI_FONT_BYTES)),
    );
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts
            .families
            .entry(family)
            .or_default()
            .push(BENGALI_FONT_NAME.to_string());
    }
    ctx.set_fonts(fonts);
}

pub fn apply_palette(ctx: &Context) {
    let dark = ctx.theme() == egui::Theme::Dark;
    let palette = Palette::for_mode(dark);
    let mut visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.panel_fill = palette.surface;
    visuals.window_fill = palette.surface;
    visuals.extreme_bg_color = palette.surface_sunken;
    visuals.faint_bg_color = palette.surface_raised;
    visuals.override_text_color = Some(palette.text);
    visuals.hyperlink_color = palette.accent;
    visuals.window_stroke = Stroke::new(1.0, palette.border);
    visuals.window_corner_radius = CornerRadius::same(8);
    visuals.menu_corner_radius = CornerRadius::same(8);
    visuals.selection.bg_fill = palette.accent.linear_multiply(0.35);
    visuals.selection.stroke = Stroke::new(1.0, palette.accent);
    visuals.widgets.noninteractive.bg_fill = palette.surface_raised;
    visuals.widgets.noninteractive.weak_bg_fill = palette.surface_raised;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, palette.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, palette.text);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(6);
    visuals.widgets.inactive.bg_fill = palette.surface_raised;
    visuals.widgets.inactive.weak_bg_fill = palette.surface_sunken;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, palette.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, palette.text);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);
    visuals.widgets.hovered.bg_fill = palette.surface_raised;
    visuals.widgets.hovered.weak_bg_fill = palette.menu_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, palette.accent);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, palette.text);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);
    visuals.widgets.active.bg_fill = palette.accent;
    visuals.widgets.active.weak_bg_fill = palette.menu_hover;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, palette.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, palette.on_accent);
    visuals.widgets.active.corner_radius = CornerRadius::same(6);
    visuals.widgets.open.bg_fill = palette.surface_raised;
    visuals.widgets.open.weak_bg_fill = palette.menu_hover;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, palette.accent);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, palette.text);
    visuals.widgets.open.corner_radius = CornerRadius::same(6);
    visuals.slider_trailing_fill = true;
    ctx.set_visuals(visuals);
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(12.0, 6.0);
        style.spacing.interact_size = egui::vec2(40.0, 28.0);
        style.spacing.combo_width = 220.0;
        style.spacing.scroll.bar_width = 10.0;
        style.text_styles.insert(
            TextStyle::Heading,
            FontId::new(21.0, FontFamily::Proportional),
        );
        style
            .text_styles
            .insert(TextStyle::Body, FontId::new(14.0, FontFamily::Proportional));
        style.text_styles.insert(
            TextStyle::Button,
            FontId::new(14.0, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Small,
            FontId::new(12.0, FontFamily::Proportional),
        );
    });
}

pub fn init_context(ctx: &Context) {
    ctx.set_theme(ThemePreference::System);
    install_fonts(ctx);
    apply_palette(ctx);
}

pub fn heading(text: &str) -> egui::RichText {
    egui::RichText::new(text).size(19.0).strong()
}

pub fn section_title(text: &str) -> egui::RichText {
    egui::RichText::new(text).size(13.0).strong()
}

pub fn muted(text: &str) -> egui::RichText {
    egui::RichText::new(text).size(12.5)
}

pub fn with_alpha(color: Color32, alpha: f32) -> Color32 {
    let alpha = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    let a = (alpha as u32 * color.a() as u32) / 255;
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), a as u8)
}
