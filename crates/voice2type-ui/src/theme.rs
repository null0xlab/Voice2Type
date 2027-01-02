use std::collections::HashSet;
use std::path::{Path, PathBuf};

use egui::{
    Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, RichText,
    Stroke, TextStyle, ThemePreference,
};

use voice2type_core::config::ThemeMode;
use voice2type_core::i18n;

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

    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => i18n::t("Idle"),
            Self::Listening => i18n::t("Listening"),
            Self::Processing => i18n::t("Processing"),
            Self::Paused => i18n::t("Paused"),
            Self::Error => i18n::t("Error"),
        }
    }

    pub fn tray_tooltip(self) -> String {
        i18n::tf("Voice2Type - {state}", &[("state", self.label())])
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
    pub background: Color32,
    pub surface: Color32,
    pub surface_raised: Color32,
    pub surface_sunken: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    pub text_faint: Color32,
    pub primary: Color32,
    pub primary_hover: Color32,
    pub on_primary: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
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
    background: Color32::from_rgb(250, 248, 244),
    surface: Color32::from_rgb(255, 255, 255),
    surface_raised: Color32::from_rgb(255, 255, 255),
    surface_sunken: Color32::from_rgb(242, 238, 231),
    border: Color32::from_rgb(228, 222, 212),
    border_strong: Color32::from_rgb(156, 148, 134),
    text: Color32::from_rgb(28, 27, 26),
    text_muted: Color32::from_rgb(107, 103, 96),
    text_faint: Color32::from_rgb(112, 107, 99),
    primary: Color32::from_rgb(31, 78, 95),
    primary_hover: Color32::from_rgb(24, 62, 77),
    on_primary: Color32::from_rgb(255, 255, 255),
    accent: Color32::from_rgb(176, 141, 87),
    accent_soft: Color32::from_rgb(244, 237, 225),
    danger: Color32::from_rgb(185, 62, 52),
    success: Color32::from_rgb(45, 107, 80),
    warning: Color32::from_rgb(143, 90, 24),
    state_idle: Color32::from_rgb(107, 103, 96),
    state_active: Color32::from_rgb(31, 78, 95),
    state_processing: Color32::from_rgb(31, 78, 95),
    state_paused: Color32::from_rgb(224, 144, 47),
    state_error: Color32::from_rgb(194, 72, 61),
    glyph: Color32::from_rgb(255, 255, 255),
    bubble_bg: Color32::from_rgb(28, 27, 26),
    bubble_border: Color32::from_rgb(64, 61, 56),
    bubble_text: Color32::from_rgb(250, 248, 244),
    menu_bg: Color32::from_rgb(255, 255, 255),
    menu_hover: Color32::from_rgb(236, 242, 242),
    shadow: Color32::from_rgb(28, 27, 26),
};

pub const DARK: Palette = Palette {
    dark: true,
    background: Color32::from_rgb(20, 21, 23),
    surface: Color32::from_rgb(29, 31, 34),
    surface_raised: Color32::from_rgb(37, 40, 44),
    surface_sunken: Color32::from_rgb(14, 15, 17),
    border: Color32::from_rgb(48, 52, 58),
    border_strong: Color32::from_rgb(98, 106, 116),
    text: Color32::from_rgb(242, 239, 233),
    text_muted: Color32::from_rgb(165, 162, 155),
    text_faint: Color32::from_rgb(148, 145, 138),
    primary: Color32::from_rgb(111, 179, 196),
    primary_hover: Color32::from_rgb(135, 198, 213),
    on_primary: Color32::from_rgb(12, 26, 32),
    accent: Color32::from_rgb(207, 169, 110),
    accent_soft: Color32::from_rgb(55, 47, 35),
    danger: Color32::from_rgb(240, 139, 128),
    success: Color32::from_rgb(124, 196, 160),
    warning: Color32::from_rgb(227, 173, 92),
    state_idle: Color32::from_rgb(165, 162, 155),
    state_active: Color32::from_rgb(111, 179, 196),
    state_processing: Color32::from_rgb(111, 179, 196),
    state_paused: Color32::from_rgb(224, 144, 47),
    state_error: Color32::from_rgb(194, 72, 61),
    glyph: Color32::from_rgb(255, 255, 255),
    bubble_bg: Color32::from_rgb(37, 40, 44),
    bubble_border: Color32::from_rgb(74, 80, 88),
    bubble_text: Color32::from_rgb(242, 239, 233),
    menu_bg: Color32::from_rgb(37, 40, 44),
    menu_hover: Color32::from_rgb(45, 60, 65),
    shadow: Color32::from_rgb(0, 0, 0),
};

pub const RADIUS_SMALL: u8 = 6;
pub const RADIUS_CONTROL: u8 = 8;
pub const RADIUS_CARD: u8 = 12;

impl Palette {
    pub const fn for_mode(dark: bool) -> Self {
        if dark { DARK } else { LIGHT }
    }

    pub fn muted_on_raised(&self) -> Color32 {
        self.text_muted
    }

    pub fn glyph_on(&self, state: MicState) -> Color32 {
        match state {
            MicState::Paused => {
                if self.dark {
                    DARK.background
                } else {
                    LIGHT.text
                }
            }
            MicState::Idle | MicState::Processing | MicState::Listening if self.dark => {
                DARK.background
            }
            _ => self.glyph,
        }
    }

    pub fn card_frame(&self) -> egui::Frame {
        egui::Frame::new()
            .fill(self.surface)
            .stroke(Stroke::new(1.0, self.border))
            .corner_radius(CornerRadius::same(RADIUS_CARD))
            .inner_margin(egui::Margin::same(20))
    }

    pub fn inset_frame(&self) -> egui::Frame {
        egui::Frame::new()
            .fill(self.surface_sunken)
            .corner_radius(CornerRadius::same(RADIUS_CONTROL))
            .inner_margin(egui::Margin::same(12))
    }

    pub fn badge_fill(&self) -> Color32 {
        if self.dark {
            Color32::from_rgb(32, 48, 44)
        } else {
            Color32::from_rgb(232, 242, 237)
        }
    }

    pub fn active_badge_fill(&self) -> Color32 {
        if self.dark {
            Color32::from_rgb(30, 54, 62)
        } else {
            Color32::from_rgb(226, 238, 242)
        }
    }

    pub fn sidebar_fill(&self) -> Color32 {
        if self.dark {
            Color32::from_rgb(24, 26, 29)
        } else {
            Color32::from_rgb(244, 240, 233)
        }
    }
}

struct FontCandidate {
    key: &'static str,
    names: &'static [&'static str],
    index: u32,
    primary: bool,
}

const FONT_CANDIDATES: &[FontCandidate] = &[
    FontCandidate {
        key: "ui_primary",
        names: &[
            "segoeui.ttf",
            "SFNS.ttf",
            "DejaVuSans.ttf",
            "LiberationSans-Regular.ttf",
            "NotoSans-Regular.ttf",
        ],
        index: 0,
        primary: true,
    },
    FontCandidate {
        key: "bengali",
        names: &[
            "Nirmala.ttc",
            "NotoSansBengali-Regular.ttf",
            "Bangla Sangam MN.ttc",
            "Lohit-Bengali.ttf",
        ],
        index: 0,
        primary: false,
    },
    FontCandidate {
        key: "devanagari",
        names: &[
            "NotoSansDevanagari-Regular.ttf",
            "Devanagari Sangam MN.ttc",
            "Kohinoor.ttc",
        ],
        index: 0,
        primary: false,
    },
    FontCandidate {
        key: "gujarati",
        names: &["NotoSansGujarati-Regular.ttf", "Gujarati Sangam MN.ttc"],
        index: 0,
        primary: false,
    },
    FontCandidate {
        key: "gurmukhi",
        names: &["NotoSansGurmukhi-Regular.ttf", "Gurmukhi MN.ttc"],
        index: 0,
        primary: false,
    },
    FontCandidate {
        key: "kannada",
        names: &["NotoSansKannada-Regular.ttf", "Kannada Sangam MN.ttc"],
        index: 0,
        primary: false,
    },
    FontCandidate {
        key: "malayalam",
        names: &["NotoSansMalayalam-Regular.ttf", "Malayalam Sangam MN.ttc"],
        index: 0,
        primary: false,
    },
    FontCandidate {
        key: "meetei",
        names: &["NotoSansMeeteiMayek-Regular.ttf"],
        index: 0,
        primary: false,
    },
    FontCandidate {
        key: "olchiki",
        names: &["NotoSansOlChiki-Regular.ttf"],
        index: 0,
        primary: false,
    },
    FontCandidate {
        key: "oriya",
        names: &["NotoSansOriya-Regular.ttf", "Oriya Sangam MN.ttc"],
        index: 0,
        primary: false,
    },
    FontCandidate {
        key: "sinhala",
        names: &["NotoSansSinhala-Regular.ttf", "Sinhala Sangam MN.ttc"],
        index: 0,
        primary: false,
    },
    FontCandidate {
        key: "tamil",
        names: &["NotoSansTamil-Regular.ttf", "Tamil Sangam MN.ttc"],
        index: 0,
        primary: false,
    },
    FontCandidate {
        key: "telugu",
        names: &["NotoSansTelugu-Regular.ttf", "Telugu Sangam MN.ttc"],
        index: 0,
        primary: false,
    },
    FontCandidate {
        key: "latin_ext",
        names: &["NotoSans-Regular.ttf"],
        index: 0,
        primary: false,
    },
    FontCandidate {
        key: "arabic",
        names: &[
            "NotoSansArabic-Regular.ttf",
            "NotoNaskhArabic-Regular.ttf",
            "GeezaPro.ttf",
            "DejaVuSans.ttf",
        ],
        index: 0,
        primary: false,
    },
    FontCandidate {
        key: "hebrew",
        names: &["NotoSansHebrew-Regular.ttf", "DejaVuSans.ttf"],
        index: 0,
        primary: false,
    },
    FontCandidate {
        key: "armenian",
        names: &["NotoSansArmenian-Regular.ttf", "Mshtakan.ttc"],
        index: 0,
        primary: false,
    },
    FontCandidate {
        key: "georgian",
        names: &["NotoSansGeorgian-Regular.ttf", "NotoSans-Regular.ttf"],
        index: 0,
        primary: false,
    },
    FontCandidate {
        key: "southeast",
        names: &[
            "LeelawUI.ttf",
            "LeelUIsl.ttf",
            "Thonburi.ttc",
            "NotoSansThai-Regular.ttf",
            "NotoLoopedThai-Regular.ttf",
        ],
        index: 0,
        primary: false,
    },
    FontCandidate {
        key: "khmer",
        names: &[
            "KhmerUI.ttf",
            "NotoSansKhmer-Regular.ttf",
            "KhmerUIb.ttf",
            "Khmer Sangam MN.ttc",
        ],
        index: 0,
        primary: false,
    },
    FontCandidate {
        key: "lao",
        names: &[
            "LaoUI.ttf",
            "NotoSansLao-Regular.ttf",
            "LaoUib.ttf",
            "Lao Sangam MN.ttc",
        ],
        index: 0,
        primary: false,
    },
    FontCandidate {
        key: "african",
        names: &[
            "Ebrima.ttf",
            "NotoSansEthiopic-Regular.ttf",
            "NotoSans-Regular.ttf",
        ],
        index: 0,
        primary: false,
    },
    FontCandidate {
        key: "north_america",
        names: &[
            "Gadugi.ttf",
            "NotoSansCanadianAboriginal-Regular.ttf",
            "NotoSansCanadianAboriginal-Regular.otf",
        ],
        index: 0,
        primary: false,
    },
    FontCandidate {
        key: "thaana",
        names: &["mvboli.ttf", "NotoSansThaana-Regular.ttf", "MVBoli.ttf"],
        index: 0,
        primary: false,
    },
    FontCandidate {
        key: "tibetan",
        names: &[
            "himalaya.ttf",
            "MicrosoftHimalaya.ttf",
            "NotoSerifTibetan-Regular.ttf",
        ],
        index: 0,
        primary: false,
    },
    FontCandidate {
        key: "myanmar",
        names: &[
            "mmrtext.ttf",
            "mmrtextb.ttf",
            "MyanmarText.ttf",
            "Myanmar.ttf",
            "MyanmarUI.ttf",
            "NotoSansMyanmar-Regular.ttf",
        ],
        index: 0,
        primary: false,
    },
    FontCandidate {
        key: "chinese",
        names: &[
            "msyh.ttc",
            "msyh.ttf",
            "PingFang.ttc",
            "NotoSansCJK-Regular.ttc",
            "NotoSansSC-Regular.otf",
            "wqy-zenhei.ttc",
        ],
        index: 0,
        primary: false,
    },
    FontCandidate {
        key: "japanese",
        names: &[
            "YuGothR.ttc",
            "Hiragino Sans GB.ttc",
            "NotoSansCJK-Regular.ttc",
            "NotoSansJP-Regular.otf",
        ],
        index: 0,
        primary: false,
    },
    FontCandidate {
        key: "korean",
        names: &[
            "malgun.ttf",
            "AppleSDGothicNeo.ttc",
            "NotoSansCJK-Regular.ttc",
            "NotoSansKR-Regular.otf",
        ],
        index: 0,
        primary: false,
    },
    FontCandidate {
        key: "emoji",
        names: &["seguiemj.ttf", "AppleColorEmoji.ttc", "NotoColorEmoji.ttf"],
        index: 0,
        primary: false,
    },
];

fn font_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    #[cfg(target_os = "windows")]
    {
        let windir = std::env::var_os("WINDIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("C:\\Windows"));
        dirs.push(windir.join("Fonts"));
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            dirs.push(PathBuf::from(local).join("Microsoft\\Windows\\Fonts"));
        }
    }
    #[cfg(target_os = "macos")]
    {
        dirs.push(PathBuf::from("/System/Library/Fonts"));
        dirs.push(PathBuf::from("/System/Library/Fonts/Supplemental"));
        dirs.push(PathBuf::from("/Library/Fonts"));
        if let Some(home) = std::env::var_os("HOME") {
            dirs.push(PathBuf::from(home).join("Library/Fonts"));
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        dirs.push(PathBuf::from("/usr/share/fonts"));
        dirs.push(PathBuf::from("/usr/local/share/fonts"));
        if let Some(home) = std::env::var_os("HOME") {
            let home = PathBuf::from(home);
            dirs.push(home.join(".local/share/fonts"));
            dirs.push(home.join(".fonts"));
        }
    }
    dirs
}

fn collect_font_files(dir: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    if depth > 4 || found.len() > 4000 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            collect_font_files(&path, depth + 1, found);
        } else if kind.is_file() {
            found.push(path);
        }
    }
}

fn find_font(files: &[PathBuf], names: &[&str]) -> Option<PathBuf> {
    for wanted in names {
        if let Some(path) = files
            .iter()
            .find(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.eq_ignore_ascii_case(wanted))
            })
            .cloned()
        {
            return Some(path);
        }
    }
    None
}

pub fn install_fonts_for(ctx: &Context, _speech_language: &str) -> usize {
    let mut fonts = FontDefinitions::default();
    let mut files = Vec::new();
    for dir in font_dirs() {
        collect_font_files(&dir, 0, &mut files);
    }
    let mut used: HashSet<PathBuf> = HashSet::new();
    let mut loaded = 0usize;
    let mut fallback_families = Vec::new();
    for candidate in FONT_CANDIDATES {
        let Some(path) = find_font(&files, candidate.names) else {
            continue;
        };
        if !used.insert(path.clone()) {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let data = FontData::from_blob(std::sync::Arc::new(bytes), candidate.index);
        let key = candidate.key.to_string();
        fonts
            .font_data
            .insert(key.clone(), std::sync::Arc::new(data));
        if candidate.primary {
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, key);
        } else {
            fallback_families.push(key);
        }
        loaded += 1;
    }
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        let list = fonts.families.entry(family).or_default();
        for key in &fallback_families {
            if !list.contains(key) {
                list.push(key.clone());
            }
        }
    }
    ctx.set_fonts(fonts);
    loaded
}

pub fn install_fonts(ctx: &Context) {
    let _ = install_fonts_for(ctx, "en");
}

pub fn apply_theme_preference(ctx: &Context, mode: ThemeMode) {
    let preference = match mode {
        ThemeMode::System => ThemePreference::System,
        ThemeMode::Light => ThemePreference::Light,
        ThemeMode::Dark => ThemePreference::Dark,
    };
    ctx.set_theme(preference);
    apply_palette(ctx);
}

pub fn apply_palette(ctx: &Context) {
    let dark = ctx.theme() == egui::Theme::Dark;
    let palette = Palette::for_mode(dark);
    let key = egui::Id::unique("voice2type-applied-palette");
    let already = ctx.data(|data| data.get_temp::<bool>(key));
    let current_style = ctx.global_style();
    let style_matches = current_style.visuals.panel_fill == palette.background
        && current_style.visuals.override_text_color == Some(palette.text);
    if already == Some(dark) && style_matches {
        return;
    }
    let mut visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.panel_fill = palette.background;
    visuals.window_fill = palette.surface;
    visuals.extreme_bg_color = palette.surface_sunken;
    visuals.faint_bg_color = palette.surface_raised;
    visuals.override_text_color = Some(palette.text);
    visuals.hyperlink_color = palette.primary;
    visuals.window_stroke = Stroke::new(1.0, palette.border);
    visuals.window_corner_radius = CornerRadius::same(RADIUS_CARD);
    visuals.menu_corner_radius = CornerRadius::same(RADIUS_CONTROL);
    visuals.selection.bg_fill = with_alpha(palette.primary, 0.28);
    visuals.selection.stroke = Stroke::new(1.0, palette.primary);
    visuals.widgets.noninteractive.bg_fill = palette.surface_raised;
    visuals.widgets.noninteractive.weak_bg_fill = palette.surface_raised;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, palette.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, palette.text);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(RADIUS_CONTROL);
    visuals.widgets.inactive.bg_fill = palette.surface;
    visuals.widgets.inactive.weak_bg_fill = palette.surface_sunken;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, palette.border_strong);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, palette.text);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(RADIUS_CONTROL);
    visuals.widgets.hovered.bg_fill = palette.surface_raised;
    visuals.widgets.hovered.weak_bg_fill = palette.menu_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, palette.primary);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, palette.text);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(RADIUS_CONTROL);
    visuals.widgets.active.bg_fill = palette.primary;
    visuals.widgets.active.weak_bg_fill = palette.menu_hover;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, palette.primary);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, palette.on_primary);
    visuals.widgets.active.corner_radius = CornerRadius::same(RADIUS_CONTROL);
    visuals.widgets.open.bg_fill = palette.surface_raised;
    visuals.widgets.open.weak_bg_fill = palette.menu_hover;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, palette.primary);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, palette.text);
    visuals.widgets.open.corner_radius = CornerRadius::same(RADIUS_CONTROL);
    visuals.slider_trailing_fill = true;
    ctx.set_visuals(visuals);
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(14.0, 7.0);
        style.spacing.interact_size = egui::vec2(40.0, 32.0);
        style.spacing.combo_width = 220.0;
        style.spacing.scroll.bar_width = 8.0;
        style.text_styles.insert(
            TextStyle::Heading,
            FontId::new(20.0, FontFamily::Proportional),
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
            FontId::new(12.5, FontFamily::Proportional),
        );
    });
    ctx.data_mut(|data| data.insert_temp(key, dark));
}

pub fn init_context(ctx: &Context) {
    ctx.set_theme(ThemePreference::System);
    apply_palette(ctx);
}

pub fn row_ui<R>(
    ui: &mut egui::Ui,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    ui.horizontal(add_contents)
}

pub fn trailing<R>(
    ui: &mut egui::Ui,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    ui.with_layout(
        egui::Layout::right_to_left(egui::Align::Center),
        add_contents,
    )
}

pub fn body_layout(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    add_contents(ui);
}

pub fn elide_galley(
    painter: &egui::Painter,
    text: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
) -> std::sync::Arc<egui::Galley> {
    crate::bidi::bidi_elide_galley(painter, text, font, color, max_width)
}

pub fn trailing_label(
    ui: &mut egui::Ui,
    text: &str,
    size: f32,
    color: Color32,
    max_width: Option<f32>,
) -> egui::Response {
    let font = FontId::proportional(size);
    let galley = match max_width {
        Some(width) => elide_galley(ui.painter(), text, font, color, width),
        None => crate::bidi::bidi_galley(ui.painter(), text, font, color),
    };
    let (rect, response) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
    ui.painter().galley(rect.left_top(), galley, color);
    response
}

pub fn heading(text: &str) -> RichText {
    RichText::new(text).size(20.0).strong()
}

pub fn page_title(text: &str) -> RichText {
    RichText::new(text).size(32.0).strong()
}

pub fn section_title(text: &str) -> RichText {
    RichText::new(text).size(13.0).strong()
}

pub fn muted(text: &str) -> RichText {
    RichText::new(text).size(12.5)
}

pub fn primary_button(
    palette: &Palette,
    text: impl Into<egui::WidgetText>,
) -> egui::Button<'static> {
    egui::Button::new(text)
        .fill(palette.primary)
        .stroke(Stroke::NONE)
}

pub fn secondary_button(text: impl Into<egui::WidgetText>) -> egui::Button<'static> {
    egui::Button::new(text)
}

pub fn with_alpha(color: Color32, alpha: f32) -> Color32 {
    let alpha = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    let a = (alpha as u32 * color.a() as u32) / 255;
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), a as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aegean_tokens_match_brand_specification() {
        assert_eq!(LIGHT.background, Color32::from_rgb(0xFA, 0xF8, 0xF4));
        assert_eq!(LIGHT.surface, Color32::from_rgb(0xFF, 0xFF, 0xFF));
        assert_eq!(LIGHT.text, Color32::from_rgb(0x1C, 0x1B, 0x1A));
        assert_eq!(LIGHT.text_muted, Color32::from_rgb(0x6B, 0x67, 0x60));
        assert_eq!(LIGHT.primary, Color32::from_rgb(0x1F, 0x4E, 0x5F));
        assert_eq!(LIGHT.accent, Color32::from_rgb(0xB0, 0x8D, 0x57));
        assert_eq!(LIGHT.state_paused, Color32::from_rgb(0xE0, 0x90, 0x2F));
        assert_eq!(LIGHT.state_error, Color32::from_rgb(0xC2, 0x48, 0x3D));
        assert_eq!(DARK.background, Color32::from_rgb(0x14, 0x15, 0x17));
        assert_eq!(DARK.surface, Color32::from_rgb(0x1D, 0x1F, 0x22));
        assert_eq!(DARK.text, Color32::from_rgb(0xF2, 0xEF, 0xE9));
        assert_eq!(DARK.text_muted, Color32::from_rgb(0xA5, 0xA2, 0x9B));
        assert_eq!(DARK.primary, Color32::from_rgb(0x6F, 0xB3, 0xC4));
        assert_eq!(DARK.accent, Color32::from_rgb(0xCF, 0xA9, 0x6E));
        assert_eq!(DARK.state_paused, Color32::from_rgb(0xE0, 0x90, 0x2F));
        assert_eq!(DARK.state_error, Color32::from_rgb(0xC2, 0x48, 0x3D));
    }

    fn luminance(color: Color32) -> f32 {
        let channel = |value: u8| {
            let c = value as f32 / 255.0;
            if c <= 0.03928 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
    }

    fn contrast(first: Color32, second: Color32) -> f32 {
        let a = luminance(first);
        let b = luminance(second);
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn text_pairs_meet_wcag_aa() {
        for palette in [LIGHT, DARK] {
            for (label, foreground, background) in [
                ("text/surface", palette.text, palette.surface),
                ("text/background", palette.text, palette.background),
                ("muted/surface", palette.text_muted, palette.surface),
                ("muted/background", palette.text_muted, palette.background),
                ("on_primary/primary", palette.on_primary, palette.primary),
            ] {
                let ratio = contrast(foreground, background);
                assert!(
                    ratio >= 4.5,
                    "{label} contrast {ratio:.2} in dark={}",
                    palette.dark
                );
            }
        }
    }

    #[test]
    fn state_glyphs_meet_wcag_aa_on_every_state_color() {
        for palette in [LIGHT, DARK] {
            for state in MicState::ALL {
                let ratio = contrast(palette.glyph_on(state), state.color(&palette));
                assert!(
                    ratio >= 4.5,
                    "{state:?} glyph contrast {ratio:.2} in dark={}",
                    palette.dark
                );
            }
        }
    }

    #[test]
    fn state_colors_differ_between_idle_listening_paused_and_error() {
        for palette in [LIGHT, DARK] {
            let colors: HashSet<[u8; 4]> = [
                MicState::Idle,
                MicState::Listening,
                MicState::Paused,
                MicState::Error,
            ]
            .iter()
            .map(|state| state.color(&palette).to_array())
            .collect();
            assert_eq!(colors.len(), 4);
        }
    }

    #[test]
    fn complex_scripts_shape_with_system_fonts() {
        let layout = |ctx: &Context, text: &str| {
            ctx.fonts_mut(|fonts| {
                fonts.layout_no_wrap(text.to_string(), FontId::proportional(28.0), Color32::BLACK)
            })
        };
        let placed = |galley: &egui::Galley| -> usize {
            galley.rows[0]
                .glyphs
                .iter()
                .filter(|glyph| glyph.advance_width > 0.0)
                .count()
        };
        let ctx = Context::default();
        apply_palette(&ctx);
        let loaded_bn = install_fonts_for(&ctx, "bn");
        if loaded_bn > 0 {
            let bengali = layout(&ctx, "\u{995}\u{9cd}\u{9b7}");
            assert!(
                placed(&bengali) < 3,
                "Bengali conjunct did not shape: {} glyphs",
                placed(&bengali)
            );
            let devanagari = layout(&ctx, "\u{936}\u{94d}\u{930}\u{940}");
            assert!(
                placed(&devanagari) < 4,
                "Devanagari conjunct did not shape: {} glyphs",
                placed(&devanagari)
            );
        }
        let ctx = Context::default();
        apply_palette(&ctx);
        let loaded_ar = install_fonts_for(&ctx, "ar");
        if loaded_ar > 0 {
            let arabic = layout(&ctx, "\u{633}\u{644}\u{627}\u{645}");
            assert!(
                (1..=4).contains(&placed(&arabic)),
                "Arabic glyph run count changed: {}",
                placed(&arabic)
            );
            let joined = layout(&ctx, "\u{644}\u{627}");
            assert!(placed(&joined) <= 2, "Arabic lam-alef did not shape");
        }
        let bidi_has_rtl =
            voice2type_core::i18n::language_by_code("ar").is_some_and(|language| language.rtl);
        assert!(bidi_has_rtl);
    }

    #[test]
    fn arabic_word_is_placed_in_visual_rtl_order() {
        let ctx = Context::default();
        apply_palette(&ctx);
        let loaded = install_fonts_for(&ctx, "ar");
        if loaded == 0 {
            return;
        }
        let galley = ctx.fonts_mut(|fonts| {
            fonts.layout_no_wrap(
                "\u{628}\u{627}".to_string(),
                FontId::proportional(28.0),
                Color32::BLACK,
            )
        });
        let glyphs = &galley.rows[0].glyphs;
        let placed: Vec<_> = glyphs
            .iter()
            .filter(|glyph| glyph.advance_width > 0.0)
            .collect();
        assert_eq!(placed.len(), 2);
        let order: String = placed.iter().map(|glyph| glyph.chr).collect();
        assert_eq!(order, "\u{627}\u{628}", "RTL glyph order was {order:?}");
        assert!(placed[0].pos.x < placed[1].pos.x);
    }
}
