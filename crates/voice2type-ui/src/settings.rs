use egui::{
    Align, Align2, Color32, Context, CornerRadius, FontId, Pos2, Rect, RichText, ScrollArea, Sense,
    Shape, Stroke, UiBuilder, Vec2,
};
use voice2type_core::catalog;
use voice2type_core::config::{InsertionMode, MicSize, PasteChord, TalkBehavior, ThemeMode};
use voice2type_core::i18n::{self, t, tf};
use voice2type_core::shortcut::{Shortcut, ShortcutAction, ShortcutError, validate_candidate};

use crate::bidi::{bidi_galley, bidi_label, paint_bidi_text, visual_widget};
use crate::icons::brand_logo_texture;
use crate::overlay::paint_glyph;
use crate::shortcut_input::{ChordInput, capture_chord};
use crate::theme::{
    MicState, Palette, apply_palette, body_layout, muted, row_ui, trailing, trailing_label,
    with_alpha,
};
use crate::view::{
    DownloadRowStatus, IDLE_UNLOAD_OPTIONS_MIN, LanguageRowSnapshot, PHRASE_PAUSE_OPTIONS_MS,
    SILENCE_OPTIONS_MS, SettingsSnapshot, ShortcutConflict, ShortcutRowSnapshot,
};

const PAGE_PADDING: f32 = 24.0;
const SIDEBAR_WIDTH: f32 = 208.0;
const CONTENT_MAX_WIDTH: f32 = 860.0;
const LANGUAGE_ROW_HEIGHT: f32 = 56.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    Shortcuts,
    Languages,
    Appearance,
}

impl SettingsTab {
    pub const ALL: [SettingsTab; 4] = [
        SettingsTab::General,
        SettingsTab::Shortcuts,
        SettingsTab::Languages,
        SettingsTab::Appearance,
    ];

    pub fn label(self) -> &'static str {
        t(match self {
            Self::General => "General",
            Self::Shortcuts => "Shortcuts",
            Self::Languages => "Languages",
            Self::Appearance => "Appearance",
        })
    }
}

#[derive(Clone, Debug)]
pub struct SettingsUi {
    pub tab: SettingsTab,
    pub recording: Option<ShortcutAction>,
    pub recorder_hint: String,
    pub conflict: Option<ShortcutConflict>,
    pub selected_packs: Vec<String>,
    pub search: String,
    pub interface_search: String,
    pub testing_microphone: bool,
    pub advanced_open: bool,
    pub scroll_offset: f32,
}

impl Default for SettingsUi {
    fn default() -> Self {
        Self {
            tab: SettingsTab::General,
            recording: None,
            recorder_hint: t("Press the keys...").to_string(),
            conflict: None,
            selected_packs: Vec::new(),
            search: String::new(),
            interface_search: String::new(),
            testing_microphone: false,
            advanced_open: false,
            scroll_offset: 0.0,
        }
    }
}

impl SettingsUi {
    pub fn start_recording(&mut self, action: ShortcutAction) {
        self.recording = Some(action);
        self.recorder_hint = t("Press the keys...").to_string();
        self.conflict = None;
    }

    pub fn cancel_recording(&mut self) {
        self.recording = None;
        self.recorder_hint = t("Press the keys...").to_string();
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum SettingsAction {
    SetAutostart(bool),
    SetResumeContinuous(bool),
    SetContinuous(bool),
    SetMicrophone(String),
    TestMicrophone(bool),
    SetAutoStop(bool),
    SetSilenceMs(u32),
    SetPhrasePauseMs(u32),
    SetSpaceBetweenPhrases(bool),
    SetIdleUnloadMinutes(u32),
    SetInsertionMode(InsertionMode),
    SetPasteChord(PasteChord),
    RecordShortcut {
        action: ShortcutAction,
        shortcut: Shortcut,
    },
    DisableShortcut(ShortcutAction),
    SetTalkBehavior(TalkBehavior),
    ResetShortcuts,
    ClearShortcutConflict,
    InstallPacks(Vec<String>),
    CancelDownload(String),
    ResumeDownload(String),
    RemovePack(String),
    SetActiveLanguage(String),
    ImportPack,
    ClearPartials,
    SetMicVisible(bool),
    SetMicSize(MicSize),
    SetMicOpacity(f32),
    SetLiveText(bool),
    ResetMicPosition,
    SetInterfaceLanguage(String),
    SetTheme(ThemeMode),
}

pub fn settings_ui(
    root_ui: &mut egui::Ui,
    ui_state: &mut SettingsUi,
    snapshot: &SettingsSnapshot,
) -> Vec<SettingsAction> {
    let ctx = root_ui.ctx().clone();
    apply_palette(&ctx);
    let palette = Palette::for_mode(ctx.theme() == egui::Theme::Dark);
    let mut actions: Vec<SettingsAction> = Vec::new();
    if ui_state.testing_microphone
        && snapshot.system.mic_level_db.is_none()
        && snapshot.config.microphone.is_empty()
    {
        ui_state.testing_microphone = false;
    }
    if !snapshot.system.mic_devices.is_empty()
        && ui_state.testing_microphone
        && snapshot.system.mic_level_db.is_some()
    {
        ctx.request_repaint_after(std::time::Duration::from_millis(60));
    }
    handle_recorder(&ctx, ui_state, snapshot, &mut actions);

    root_ui
        .painter()
        .rect_filled(root_ui.max_rect(), CornerRadius::ZERO, palette.background);
    let sidebar_frame = egui::Frame::new()
        .fill(palette.sidebar_fill())
        .inner_margin(egui::Margin::same(14));
    egui::Panel::left("settings-sidebar")
        .exact_size(SIDEBAR_WIDTH)
        .resizable(false)
        .show_separator_line(false)
        .frame(sidebar_frame)
        .show(root_ui, |ui| {
            sidebar_content(ui, ui_state, &palette);
        });

    egui::CentralPanel::default()
        .frame(egui::Frame::new().inner_margin(egui::Margin::same(PAGE_PADDING as i8)))
        .show(root_ui, |ui| {
            let full = ui.available_rect_before_wrap();
            let width = full.width().clamp(240.0, CONTENT_MAX_WIDTH);
            let left = full.left() + (full.width() - width) * 0.5;
            let column =
                Rect::from_min_size(Pos2::new(left, full.top()), Vec2::new(width, full.height()));
            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(column)
                    .layout(egui::Layout::top_down(Align::Min)),
                |ui| {
                    body_layout(ui, |ui| {
                        bidi_label(
                            ui,
                            RichText::new(ui_state.tab.label())
                                .size(24.0)
                                .strong()
                                .color(palette.text),
                        );
                        ui.add_space(6.0);
                        if let Some(message) = &snapshot.message {
                            banner(ui, message, palette.accent, palette.text);
                            ui.add_space(8.0);
                        }
                        if let Some(conflict) = unmatched_conflict(ui_state, snapshot) {
                            conflict_banner(ui, ui_state, &palette, &conflict, &mut actions);
                            ui.add_space(8.0);
                        }
                        let tab = ui_state.tab;
                        let mut scroll = ScrollArea::vertical()
                            .id_salt(format!(
                                "settings-scroll-{tab:?}-{}",
                                ui_state.scroll_offset.to_bits()
                            ))
                            .auto_shrink([false, false]);
                        if ui_state.scroll_offset > 0.0 {
                            scroll = scroll.vertical_scroll_offset(ui_state.scroll_offset);
                        }
                        scroll.show(ui, |ui| {
                            ui.set_width(column.width());
                            match tab {
                                SettingsTab::General => {
                                    general_tab(ui, ui_state, snapshot, &palette, &mut actions)
                                }
                                SettingsTab::Shortcuts => {
                                    shortcuts_tab(ui, ui_state, snapshot, &palette, &mut actions)
                                }
                                SettingsTab::Languages => {
                                    languages_tab(ui, ui_state, snapshot, &palette, &mut actions)
                                }
                                SettingsTab::Appearance => {
                                    appearance_tab(ui, ui_state, snapshot, &palette, &mut actions)
                                }
                            }
                            ui.add_space(24.0);
                        });
                    });
                },
            );
        });
    actions
}

fn sidebar_content(ui: &mut egui::Ui, ui_state: &mut SettingsUi, palette: &Palette) {
    ui.add_space(6.0);
    let texture = brand_logo_texture(ui.ctx());
    ui.horizontal(|ui| {
        let image = egui::Image::new(&texture)
            .fit_to_exact_size(Vec2::splat(36.0))
            .corner_radius(CornerRadius::same(9));
        ui.add(image);
        bidi_label(
            ui,
            RichText::new("Voice2Type")
                .size(18.0)
                .strong()
                .color(palette.text),
        );
    });
    ui.add_space(22.0);
    for tab in SettingsTab::ALL {
        if nav_item(ui, tab, ui_state.tab == tab, palette).clicked() {
            ui_state.tab = tab;
        }
        ui.add_space(4.0);
    }
    let bounds = ui.max_rect();
    let version = ui.painter().layout_no_wrap(
        format!("v{}", env!("CARGO_PKG_VERSION")),
        FontId::proportional(12.0),
        palette.text_muted,
    );
    ui.painter().galley(
        Pos2::new(
            bounds.left(),
            (bounds.bottom() - version.size().y - 2.0).max(bounds.top()),
        ),
        version,
        palette.text_muted,
    );
}

fn nav_item(
    ui: &mut egui::Ui,
    tab: SettingsTab,
    selected: bool,
    palette: &Palette,
) -> egui::Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 40.0), Sense::click());
    if selected {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(10),
            with_alpha(palette.primary, if palette.dark { 0.24 } else { 0.12 }),
        );
    } else if response.hovered() {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(10),
            with_alpha(palette.text_muted, 0.10),
        );
    }
    let color = if selected {
        palette.primary
    } else {
        palette.text_muted
    };
    let icon_center = Pos2::new(rect.left() + 22.0, rect.center().y);
    paint_nav_icon(ui.painter(), tab, icon_center, color);
    let font = FontId::proportional(14.5);
    let text = tab.label();
    let galley = bidi_galley(ui.painter(), text, font, color);
    let text_pos = Pos2::new(rect.left() + 42.0, rect.center().y);
    let offset = Vec2::new(0.0, -galley.size().y * 0.5);
    ui.painter().galley(text_pos + offset, galley, color);
    response
}

fn paint_nav_icon(painter: &egui::Painter, tab: SettingsTab, center: Pos2, color: Color32) {
    let stroke = Stroke::new(1.6, color);
    let x = center.x;
    let y = center.y;
    match tab {
        SettingsTab::General => {
            for (offset, knob) in [(-7.0_f32, 4.0_f32), (0.0, -4.0), (7.0, 3.0)] {
                painter.line_segment(
                    [
                        Pos2::new(x - 9.0, y + offset),
                        Pos2::new(x + 9.0, y + offset),
                    ],
                    stroke,
                );
                painter.circle_filled(Pos2::new(x + knob, y + offset), 2.4, color);
            }
        }
        SettingsTab::Shortcuts => {
            let rect = Rect::from_center_size(center, Vec2::new(20.0, 14.0));
            painter.rect_stroke(
                rect,
                CornerRadius::same(3),
                stroke,
                egui::StrokeKind::Inside,
            );
            for row in [-2.5_f32, 2.5] {
                for col in [-6.0_f32, -2.0, 2.0, 6.0] {
                    painter.circle_filled(Pos2::new(x + col, y + row), 1.1, color);
                }
            }
        }
        SettingsTab::Languages => {
            painter.circle_stroke(center, 9.0, stroke);
            painter.line_segment([Pos2::new(x - 9.0, y), Pos2::new(x + 9.0, y)], stroke);
            let mut ellipse = Vec::new();
            for step in 0..=24 {
                let angle = std::f32::consts::TAU * step as f32 / 24.0;
                ellipse.push(Pos2::new(x + 4.2 * angle.sin(), y + 9.0 * angle.cos()));
            }
            painter.add(Shape::line(ellipse, stroke));
        }
        SettingsTab::Appearance => {
            painter.circle_stroke(center, 9.0, stroke);
            for (dx, dy) in [(-3.5_f32, -2.0_f32), (2.5, -3.5), (1.0, 3.0)] {
                painter.circle_filled(Pos2::new(x + dx, y + dy), 1.5, color);
            }
        }
    }
}

fn banner(ui: &mut egui::Ui, message: &str, tint: Color32, text_color: Color32) {
    let frame = egui::Frame::new()
        .fill(with_alpha(tint, 0.14))
        .stroke(Stroke::new(1.0, with_alpha(tint, 0.4)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(14, 10));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        bidi_label(ui, RichText::new(message).size(13.0).color(text_color));
    });
}

fn display_conflict(
    ui_state: &SettingsUi,
    snapshot: &SettingsSnapshot,
) -> Option<ShortcutConflict> {
    if let Some(conflict) = &ui_state.conflict {
        return Some(conflict.clone());
    }
    if ui_state.recording.is_some() {
        return None;
    }
    snapshot.conflict.clone()
}

fn unmatched_conflict(
    ui_state: &SettingsUi,
    snapshot: &SettingsSnapshot,
) -> Option<ShortcutConflict> {
    let conflict = display_conflict(ui_state, snapshot)?;
    if snapshot
        .shortcuts
        .iter()
        .any(|row| row.action_kind == conflict.action)
    {
        None
    } else {
        Some(conflict)
    }
}

fn conflict_banner(
    ui: &mut egui::Ui,
    ui_state: &mut SettingsUi,
    palette: &Palette,
    conflict: &ShortcutConflict,
    actions: &mut Vec<SettingsAction>,
) {
    let frame = egui::Frame::new()
        .fill(with_alpha(palette.danger, 0.12))
        .stroke(Stroke::new(1.0, with_alpha(palette.danger, 0.45)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(14, 10));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            bidi_label(
                ui,
                RichText::new(&conflict.message)
                    .size(13.0)
                    .color(palette.danger),
            );
            if conflict.retryable && ui.button(visual_widget(ui, t("Try again"))).clicked() {
                ui_state.start_recording(conflict.action);
            }
            if ui.button(visual_widget(ui, t("Cancel"))).clicked() {
                ui_state.conflict = None;
                actions.push(SettingsAction::ClearShortcutConflict);
            }
        });
    });
}

fn handle_recorder(
    ctx: &Context,
    ui_state: &mut SettingsUi,
    snapshot: &SettingsSnapshot,
    actions: &mut Vec<SettingsAction>,
) {
    let Some(action) = ui_state.recording else {
        return;
    };
    match capture_chord(ctx, snapshot.platform) {
        ChordInput::Cancel => {
            ui_state.cancel_recording();
        }
        ChordInput::Incomplete { display } => {
            ui_state.recorder_hint = display;
        }
        ChordInput::Complete(candidate) => {
            let mut error: Option<ShortcutError> = None;
            let mut others: Vec<Shortcut> = Vec::new();
            for row in &snapshot.shortcuts {
                if row.action_kind == action {
                    continue;
                }
                if let Some(existing) = row.action.active_shortcut() {
                    others.push(existing);
                }
            }
            for other in &others {
                if let Err(found) = validate_candidate(candidate, snapshot.platform, Some(*other)) {
                    error = Some(found);
                    break;
                }
            }
            if error.is_none()
                && let Err(found) = validate_candidate(candidate, snapshot.platform, None)
            {
                error = Some(found);
            }
            match error {
                Some(found) => {
                    let chord = candidate.display(snapshot.platform);
                    ui_state.conflict = Some(ShortcutConflict {
                        action,
                        chord: chord.clone(),
                        message: found.message(),
                        retryable: matches!(found, ShortcutError::Conflict(_)),
                    });
                    ui_state.cancel_recording();
                }
                None => {
                    ui_state.cancel_recording();
                    actions.push(SettingsAction::RecordShortcut {
                        action,
                        shortcut: candidate,
                    });
                }
            }
        }
    }
}

pub(crate) use crate::theme::elide_galley;

pub(crate) fn card(ui: &mut egui::Ui, palette: &Palette, content: impl FnOnce(&mut egui::Ui)) {
    palette.card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        content(ui);
    });
}

fn section_label(ui: &mut egui::Ui, palette: &Palette, text: &str) {
    bidi_label(
        ui,
        RichText::new(text)
            .size(13.0)
            .strong()
            .color(palette.text_muted),
    );
    ui.add_space(6.0);
}

fn section_gap(ui: &mut egui::Ui) {
    ui.add_space(14.0);
}

fn divider(ui: &mut egui::Ui, palette: &Palette) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().line_segment(
        [rect.left_center(), rect.right_center()],
        Stroke::new(1.0, palette.border),
    );
}

pub(crate) fn badge(ui: &mut egui::Ui, text: &str, fg: Color32, bg: Color32) -> egui::Response {
    let font = FontId::proportional(12.0);
    let galley = bidi_galley(ui.painter(), text, font, fg);
    let size = Vec2::new(galley.size().x + 18.0, 23.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(11), bg);
    ui.painter()
        .galley(rect.center() - galley.size() * 0.5, galley, fg);
    response
}

pub(crate) fn setting_row(
    ui: &mut egui::Ui,
    palette: &Palette,
    title: &str,
    help: Option<&str>,
    control_width: f32,
    control: impl FnOnce(&mut egui::Ui),
) {
    let available = ui.available_width();
    let text_width = (available - control_width - 18.0).max(120.0);
    row_ui(ui, |ui| {
        ui.allocate_ui_with_layout(
            Vec2::new(text_width, 0.0),
            egui::Layout::top_down(Align::Min),
            |ui| {
                ui.set_max_width(text_width);
                bidi_label(
                    ui,
                    RichText::new(title).size(14.0).strong().color(palette.text),
                );
                if let Some(help) = help {
                    ui.add_space(2.0);
                    bidi_label(ui, RichText::new(help).size(12.5).color(palette.text_muted));
                }
            },
        );
        trailing(ui, |ui| {
            ui.set_min_width(control_width);
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                control(ui);
            });
        });
    });
}

fn toggle_switch(ui: &mut egui::Ui, palette: &Palette, on: bool, enabled: bool) -> egui::Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(44.0, 24.0), sense);
    let alpha = if enabled { 1.0 } else { 0.45 };
    let track = if on {
        with_alpha(palette.primary, alpha)
    } else {
        with_alpha(palette.border_strong, 0.55 * alpha)
    };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(12), track);
    let radius = 9.0;
    let knob_x = if on {
        rect.right() - radius - 3.0
    } else {
        rect.left() + radius + 3.0
    };
    ui.painter().circle_filled(
        Pos2::new(knob_x, rect.center().y),
        radius,
        with_alpha(palette.surface, alpha),
    );
    if enabled && response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

fn toggle_row(
    ui: &mut egui::Ui,
    palette: &Palette,
    title: &str,
    help: Option<&str>,
    value: bool,
    enabled: bool,
) -> Option<bool> {
    let mut changed = None;
    let mut clicked = false;
    setting_row(ui, palette, title, help, 56.0, |ui| {
        if toggle_switch(ui, palette, value, enabled).clicked() && enabled {
            clicked = true;
        }
    });
    if clicked {
        changed = Some(!value);
    }
    changed
}

fn segmented(
    ui: &mut egui::Ui,
    palette: &Palette,
    options: &[(&str, bool)],
    enabled: bool,
) -> Option<usize> {
    let mut picked = None;
    ui.with_layout(egui::Layout::left_to_right(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (index, (label, selected)) in options.iter().enumerate() {
            let alpha = if enabled { 1.0 } else { 0.45 };
            let text_color = if *selected {
                palette.on_primary
            } else if enabled {
                palette.text
            } else {
                palette.text_muted
            };
            let fill = if *selected {
                with_alpha(palette.primary, alpha)
            } else {
                palette.surface_sunken
            };
            let button = egui::Button::new(visual_widget(
                ui,
                RichText::new(*label).size(13.0).color(text_color),
            ))
            .fill(fill)
            .stroke(Stroke::new(
                1.0,
                if *selected {
                    with_alpha(palette.primary, alpha)
                } else {
                    palette.border
                },
            ))
            .min_size(Vec2::new(0.0, 30.0));
            let response = ui.add_enabled(enabled, button);
            if response.clicked() && !*selected {
                picked = Some(index);
            }
        }
    });
    picked
}

fn combo_box<T: PartialEq + Clone>(
    ui: &mut egui::Ui,
    id_salt: &str,
    width: f32,
    selected_text: String,
    current: T,
    options: &[(T, String)],
) -> Option<T> {
    let mut changed = None;
    egui::ComboBox::from_id_salt(id_salt)
        .width(width)
        .selected_text(visual_widget(ui, RichText::new(selected_text).size(13.5)))
        .show_ui(ui, |ui| {
            for (value, label) in options {
                let widget = visual_widget(ui, label.clone());
                if ui
                    .selectable_value(&mut { current.clone() }, value.clone(), widget)
                    .changed()
                {
                    changed = Some(value.clone());
                }
            }
        });
    changed
}

fn general_tab(
    ui: &mut egui::Ui,
    ui_state: &mut SettingsUi,
    snapshot: &SettingsSnapshot,
    palette: &Palette,
    actions: &mut Vec<SettingsAction>,
) {
    let config = &snapshot.config;
    let system = &snapshot.system;

    section_label(ui, palette, t("Startup"));
    card(ui, palette, |ui| {
        if let Some(value) = toggle_row(
            ui,
            palette,
            t("Start when I sign in"),
            Some(t("Start Voice2Type quietly in the tray when you sign in.")),
            config.autostart,
            system.autostart_available,
        ) {
            actions.push(SettingsAction::SetAutostart(value));
        }
        if let Some(note) = &system.autostart_note {
            ui.add_space(4.0);
            bidi_label(ui, muted(note).color(palette.warning));
        }
        divider(ui, palette);
        let can_resume = system.continuous_on && config.autostart && system.autostart_available;
        let resume_help = if can_resume {
            t("Start continuous listening 2 s after launch if a model is ready.")
        } else {
            t("Turn on continuous listening and startup first.")
        };
        if let Some(value) = toggle_row(
            ui,
            palette,
            t("Resume listening after startup"),
            Some(resume_help),
            config.resume_continuous && can_resume,
            can_resume,
        ) {
            actions.push(SettingsAction::SetResumeContinuous(value));
        }
    });
    section_gap(ui);

    section_label(ui, palette, t("Listening"));
    card(ui, palette, |ui| {
        if let Some(value) = toggle_row(
            ui,
            palette,
            t("Continuous listening"),
            Some(t("Type each phrase automatically after a short pause.")),
            system.continuous_on,
            true,
        ) {
            actions.push(SettingsAction::SetContinuous(value));
        }
        divider(ui, palette);
        setting_row(
            ui,
            palette,
            t("Listening mode"),
            Some(&tf(
                "Pause or resume with {shortcut}.",
                &[(
                    "shortcut",
                    &snapshot.rendered_shortcut(ShortcutAction::PauseResume),
                )],
            )),
            140.0,
            |ui| {
                badge(
                    ui,
                    &system.continuous_label,
                    if system.continuous_on {
                        palette.primary
                    } else {
                        palette.text_muted
                    },
                    if system.continuous_on {
                        palette.active_badge_fill()
                    } else {
                        palette.surface_sunken
                    },
                );
            },
        );
        if !snapshot.active_language_installed {
            divider(ui, palette);
            setting_row(
                ui,
                palette,
                t("Requires a language pack"),
                Some(t("Install a speech pack in Languages to start listening.")),
                120.0,
                |ui| {
                    if ui.button(visual_widget(ui, t("Open Languages"))).clicked() {
                        ui_state.tab = SettingsTab::Languages;
                    }
                },
            );
        }
    });
    section_gap(ui);

    section_label(ui, palette, t("Microphone"));
    card(ui, palette, |ui| {
        let selected_label = system
            .mic_devices
            .iter()
            .find(|device| device.id == config.microphone)
            .map(|device| device.label.clone())
            .unwrap_or_else(|| t("System default").to_string());
        setting_row(
            ui,
            palette,
            t("Input device"),
            Some(t(
                "Microphone used for speech recognition and the level test.",
            )),
            250.0,
            |ui| {
                let mut chosen = config.microphone.clone();
                egui::ComboBox::from_id_salt("settings-microphone")
                    .width(240.0)
                    .selected_text(visual_widget(ui, RichText::new(selected_label).size(13.5)))
                    .show_ui(ui, |ui| {
                        for device in &system.mic_devices {
                            let widget = visual_widget(ui, device.label.clone());
                            if ui
                                .selectable_value(&mut chosen, device.id.clone(), widget)
                                .changed()
                            {
                                actions.push(SettingsAction::SetMicrophone(chosen.clone()));
                            }
                        }
                    });
            },
        );
        divider(ui, palette);
        let testing = ui_state.testing_microphone;
        setting_row(
            ui,
            palette,
            t("Test microphone"),
            Some(t("Speak and watch the meter to check the input level.")),
            250.0,
            |ui| {
                let button = if testing {
                    egui::Button::new(visual_widget(ui, RichText::new(t("Stop")).size(13.0)))
                } else {
                    egui::Button::new(visual_widget(ui, RichText::new(t("Test")).size(13.0)))
                };
                if ui.add(button).clicked() {
                    ui_state.testing_microphone = !testing;
                    actions.push(SettingsAction::TestMicrophone(ui_state.testing_microphone));
                }
                let db = if testing {
                    system.mic_level_db.unwrap_or(-60.0)
                } else {
                    -60.0
                };
                let fraction = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
                ui.add(
                    egui::ProgressBar::new(fraction)
                        .desired_width(130.0)
                        .animate(false)
                        .text(format!("{db:.0} dB")),
                );
            },
        );
    });
    section_gap(ui);

    section_label(ui, palette, t("Interface"));
    card(ui, palette, |ui| {
        setting_row(
            ui,
            palette,
            t("Interface language"),
            Some(t(
                "Language used by the Voice2Type interface. Changes apply immediately.",
            )),
            270.0,
            |ui| {
                interface_language_picker(ui, ui_state, snapshot, palette, actions);
            },
        );
        ui.add_space(4.0);
        bidi_label(
            ui,
            muted(t(
                "Machine translated. Changes apply immediately without restarting.",
            ))
            .color(palette.text_muted),
        );
    });
    section_gap(ui);

    let arrow = if ui_state.advanced_open { "▾" } else { "▸" };
    let header = format!("{arrow}  {}", t("Advanced"));
    let response = ui.add(
        egui::Button::new(visual_widget(
            ui,
            RichText::new(header)
                .size(13.0)
                .strong()
                .color(palette.text_muted),
        ))
        .frame(false),
    );
    if response.clicked() {
        ui_state.advanced_open = !ui_state.advanced_open;
    }
    if !ui_state.advanced_open {
        return;
    }
    ui.add_space(6.0);

    section_label(ui, palette, t("Timing"));
    card(ui, palette, |ui| {
        if let Some(value) = toggle_row(
            ui,
            palette,
            t("Auto-stop after silence"),
            Some(t("Finish listening automatically when you stop speaking.")),
            config.auto_stop,
            true,
        ) {
            actions.push(SettingsAction::SetAutoStop(value));
        }
        divider(ui, palette);
        let silence_label = format!("{:.1} s", config.silence_ms as f32 / 1000.0);
        let silence_options: Vec<(u32, String)> = SILENCE_OPTIONS_MS
            .iter()
            .map(|option| (*option, format!("{:.1} s", *option as f32 / 1000.0)))
            .collect();
        setting_row(
            ui,
            palette,
            t("Silence timeout"),
            Some(t("How long to wait before auto-stopping.")),
            150.0,
            |ui| {
                ui.add_enabled_ui(config.auto_stop, |ui| {
                    if let Some(value) = combo_box(
                        ui,
                        "settings-silence",
                        110.0,
                        silence_label.clone(),
                        config.silence_ms,
                        &silence_options,
                    ) {
                        actions.push(SettingsAction::SetSilenceMs(value));
                    }
                });
            },
        );
        if !SILENCE_OPTIONS_MS.contains(&config.silence_ms) {
            bidi_label(
                ui,
                muted(t(
                    "The configured silence timeout is outside the preset list.",
                ))
                .color(palette.text_muted),
            );
        }
        divider(ui, palette);
        let pause_label = format!("{:.1} s", config.phrase_pause_ms as f32 / 1000.0);
        let pause_options: Vec<(u32, String)> = PHRASE_PAUSE_OPTIONS_MS
            .iter()
            .map(|option| (*option, format!("{:.1} s", *option as f32 / 1000.0)))
            .collect();
        setting_row(
            ui,
            palette,
            t("Continuous phrase pause"),
            Some(t(
                "Silence needed to separate two phrases in continuous mode.",
            )),
            150.0,
            |ui| {
                ui.add_enabled_ui(system.continuous_on, |ui| {
                    if let Some(value) = combo_box(
                        ui,
                        "settings-phrase-pause",
                        110.0,
                        pause_label.clone(),
                        config.phrase_pause_ms,
                        &pause_options,
                    ) {
                        actions.push(SettingsAction::SetPhrasePauseMs(value));
                    }
                });
            },
        );
        divider(ui, palette);
        if let Some(value) = toggle_row(
            ui,
            palette,
            t("Space between phrases"),
            Some(t("Insert a space between phrases in continuous mode.")),
            snapshot.space_between_phrases,
            system.continuous_on,
        ) {
            actions.push(SettingsAction::SetSpaceBetweenPhrases(value));
        }
    });
    section_gap(ui);

    section_label(ui, palette, t("Model and insertion"));
    card(ui, palette, |ui| {
        let idle_label = idle_unload_label(config.idle_unload_minutes);
        let idle_options: Vec<(u32, String)> = IDLE_UNLOAD_OPTIONS_MIN
            .iter()
            .map(|option| (*option, idle_unload_label(*option)))
            .collect();
        setting_row(
            ui,
            palette,
            t("Idle unload"),
            Some(t("Unload the speech model from memory after inactivity.")),
            170.0,
            |ui| {
                if let Some(value) = combo_box(
                    ui,
                    "settings-idle-unload",
                    160.0,
                    idle_label.clone(),
                    config.idle_unload_minutes,
                    &idle_options,
                ) {
                    actions.push(SettingsAction::SetIdleUnloadMinutes(value));
                }
            },
        );
        divider(ui, palette);
        let mode_label = insertion_label(config.insertion_mode).to_string();
        let mode_options: Vec<(InsertionMode, String)> = [
            InsertionMode::Auto,
            InsertionMode::Direct,
            InsertionMode::Clipboard,
        ]
        .iter()
        .map(|mode| (*mode, insertion_label(*mode).to_string()))
        .collect();
        setting_row(
            ui,
            palette,
            t("Insertion"),
            Some(t("How recognized text is typed into the active app.")),
            170.0,
            |ui| {
                if let Some(value) = combo_box(
                    ui,
                    "settings-insertion-mode",
                    160.0,
                    mode_label.clone(),
                    config.insertion_mode,
                    &mode_options,
                ) {
                    actions.push(SettingsAction::SetInsertionMode(value));
                }
            },
        );
        divider(ui, palette);
        let chord_label = paste_chord_label(config.paste_chord).to_string();
        let chord_options: Vec<(PasteChord, String)> =
            [PasteChord::Auto, PasteChord::CtrlV, PasteChord::CtrlShiftV]
                .iter()
                .map(|chord| (*chord, paste_chord_label(*chord).to_string()))
                .collect();
        setting_row(
            ui,
            palette,
            t("Terminal paste"),
            Some(t(
                "Paste shortcut used in terminals that do not accept Ctrl+V.",
            )),
            170.0,
            |ui| {
                if let Some(value) = combo_box(
                    ui,
                    "settings-paste-chord",
                    160.0,
                    chord_label.clone(),
                    config.paste_chord,
                    &chord_options,
                ) {
                    actions.push(SettingsAction::SetPasteChord(value));
                }
            },
        );
    });
    section_gap(ui);

    section_label(ui, palette, t("System status"));
    card(ui, palette, |ui| {
        for (index, (label, value)) in [
            (t("Microphone"), system.microphone.clone()),
            (t("Accessibility"), system.accessibility.clone()),
            (t("Model"), system.model.clone()),
            (t("Password-field pause"), system.password_pause.clone()),
        ]
        .into_iter()
        .enumerate()
        {
            if index > 0 {
                divider(ui, palette);
            }
            row_ui(ui, |ui| {
                bidi_label(
                    ui,
                    RichText::new(label).size(13.5).color(palette.text_muted),
                );
                trailing(ui, |ui| {
                    trailing_label(ui, &value, 13.5, palette.text, Some(340.0));
                });
            });
        }
    });
}

fn interface_language_picker(
    ui: &mut egui::Ui,
    ui_state: &mut SettingsUi,
    snapshot: &SettingsSnapshot,
    palette: &Palette,
    actions: &mut Vec<SettingsAction>,
) {
    let current = i18n::language_by_code(&snapshot.config.interface_language)
        .or_else(|| i18n::language_by_code("en"));
    let selected_text = current
        .map(|language| format!("{}  ({})", language.native_name, language.english_name))
        .unwrap_or_else(|| "English (English)".to_string());
    egui::ComboBox::from_id_salt("settings-interface-language")
        .width(260.0)
        .selected_text(visual_widget(ui, RichText::new(selected_text).size(13.5)))
        .show_ui(ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut ui_state.interface_search)
                    .desired_width(320.0)
                    .hint_text(t("Search by name or code")),
            );
            ui.add_space(4.0);
            let matches = i18n::search_languages(&ui_state.interface_search);
            if matches.is_empty() {
                bidi_label(ui, muted(t("No languages match")).color(palette.text_muted));
                return;
            }
            ScrollArea::vertical()
                .id_salt("settings-interface-options")
                .max_height(280.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for language in matches {
                        let selected = snapshot.config.interface_language == language.code;
                        let label = format!(
                            "{}  -  {}  ({})",
                            language.native_name, language.english_name, language.code
                        );
                        let widget = visual_widget(ui, label);
                        if ui.selectable_label(selected, widget).clicked() && !selected {
                            actions.push(SettingsAction::SetInterfaceLanguage(
                                language.code.to_string(),
                            ));
                            ui_state.interface_search.clear();
                            ui.close();
                        }
                    }
                });
        });
}

fn idle_unload_label(minutes: u32) -> String {
    match minutes {
        0 => t("Immediately").to_string(),
        1 => t("1 minute").to_string(),
        other => tf("{count} minutes", &[("count", &other.to_string())]),
    }
}

fn insertion_label(mode: InsertionMode) -> &'static str {
    match mode {
        InsertionMode::Auto => t("Auto"),
        InsertionMode::Direct => t("Direct Unicode"),
        InsertionMode::Clipboard => t("Clipboard paste"),
    }
}

fn paste_chord_label(chord: PasteChord) -> &'static str {
    match chord {
        PasteChord::Auto => "Auto",
        PasteChord::CtrlV => "Ctrl+V",
        PasteChord::CtrlShiftV => "Ctrl+Shift+V",
    }
}

fn shortcuts_tab(
    ui: &mut egui::Ui,
    ui_state: &mut SettingsUi,
    snapshot: &SettingsSnapshot,
    palette: &Palette,
    actions: &mut Vec<SettingsAction>,
) {
    bidi_label(
        ui,
        muted(t(
            "Click a shortcut to record a new one, or clear it to disable the action.",
        ))
        .color(palette.text_muted),
    );
    ui.add_space(10.0);
    let active_conflict = display_conflict(ui_state, snapshot);
    card(ui, palette, |ui| {
        setting_row(
            ui,
            palette,
            t("Reset shortcuts"),
            Some(t("Restore the default key combination for every action.")),
            120.0,
            |ui| {
                let reset = ui.add_enabled(
                    !snapshot.default_shortcuts,
                    egui::Button::new(visual_widget(ui, RichText::new(t("Reset all")).size(13.0))),
                );
                if reset.clicked() {
                    actions.push(SettingsAction::ResetShortcuts);
                }
            },
        );
        let rows: Vec<ShortcutRowSnapshot> = snapshot.shortcuts.clone();
        for row in &rows {
            divider(ui, palette);
            let recording = ui_state.recording == Some(row.action_kind);
            let row_conflict = active_conflict
                .as_ref()
                .filter(|conflict| conflict.action == row.action_kind)
                .cloned();
            let suggested = row.action_kind.suggested_shortcut();
            let suggested_text = suggested.map(|value| value.display(snapshot.platform));
            let help_owned: String = if recording {
                t("Press the keys... Escape cancels.").to_string()
            } else if !row.active {
                match &suggested_text {
                    Some(value) => tf("Off - Suggested: {suggested}", &[("suggested", value)]),
                    None => t("Disabled").to_string(),
                }
            } else {
                t("Click the shortcut to record a different key combination.").to_string()
            };
            setting_row(
                ui,
                palette,
                row.action_kind.label(),
                Some(&help_owned),
                300.0,
                |ui| {
                    let clear = ui.add_enabled(
                        row.active,
                        egui::Button::new(visual_widget(ui, RichText::new(t("Clear")).size(12.5))),
                    );
                    let can_reset_row = suggested_text
                        .as_deref()
                        .is_some_and(|value| value != row.rendered || !row.active);
                    let reset_row = ui.add_enabled(
                        can_reset_row,
                        egui::Button::new(visual_widget(ui, RichText::new(t("Reset")).size(12.5))),
                    );
                    let button_text = if recording {
                        ui_state.recorder_hint.clone()
                    } else {
                        row.rendered.clone()
                    };
                    let button = egui::Button::new(visual_widget(
                        ui,
                        RichText::new(button_text)
                            .size(13.5)
                            .strong()
                            .color(if recording {
                                palette.accent
                            } else {
                                palette.text
                            }),
                    ))
                    .min_size(Vec2::new(148.0, 32.0));
                    if ui.add(button).clicked() {
                        ui_state.start_recording(row.action_kind);
                    }
                    if reset_row.clicked()
                        && let Some(shortcut) = suggested
                    {
                        ui_state.conflict = None;
                        actions.push(SettingsAction::RecordShortcut {
                            action: row.action_kind,
                            shortcut,
                        });
                    }
                    if clear.clicked() {
                        if ui_state.recording == Some(row.action_kind) {
                            ui_state.cancel_recording();
                        }
                        actions.push(SettingsAction::DisableShortcut(row.action_kind));
                    }
                },
            );
            if let Some(conflict) = &row_conflict {
                inline_conflict(ui, ui_state, palette, conflict, actions);
            }
            if row.action_kind == ShortcutAction::Talk {
                divider(ui, palette);
                let hold = snapshot.config.talk_behavior == TalkBehavior::PushToTalk;
                setting_row(
                    ui,
                    palette,
                    t("Talk key behavior"),
                    Some(t(
                        "Hold the shortcut while speaking, or tap it to start and stop.",
                    )),
                    260.0,
                    |ui| {
                        if let Some(index) = segmented(
                            ui,
                            palette,
                            &[(t("Hold to talk"), hold), (t("Tap to start/stop"), !hold)],
                            true,
                        ) {
                            let behavior = if index == 0 {
                                TalkBehavior::PushToTalk
                            } else {
                                TalkBehavior::Toggle
                            };
                            actions.push(SettingsAction::SetTalkBehavior(behavior));
                        }
                    },
                );
            }
        }
    });
    ui.add_space(12.0);
    bidi_label(ui,
        muted(t("Note: Windows reserves Windows-key combinations (including Win+H, voice typing) and F12. macOS and Linux desktops reserve some system shortcuts. A chord that cannot be registered is shown as a conflict."))
            .color(palette.text_muted),
    );
}

fn inline_conflict(
    ui: &mut egui::Ui,
    ui_state: &mut SettingsUi,
    palette: &Palette,
    conflict: &ShortcutConflict,
    actions: &mut Vec<SettingsAction>,
) {
    ui.add_space(4.0);
    let frame = egui::Frame::new()
        .fill(with_alpha(palette.danger, 0.10))
        .stroke(Stroke::new(1.0, with_alpha(palette.danger, 0.35)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(10, 6));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            bidi_label(
                ui,
                RichText::new(&conflict.message)
                    .size(12.5)
                    .color(palette.danger),
            );
            if conflict.retryable && ui.small_button(visual_widget(ui, t("Try again"))).clicked() {
                ui_state.start_recording(conflict.action);
            }
            if ui.small_button(visual_widget(ui, t("Dismiss"))).clicked() {
                ui_state.conflict = None;
                actions.push(SettingsAction::ClearShortcutConflict);
            }
        });
    });
}

pub(crate) fn language_title(row: &LanguageRowSnapshot) -> String {
    if row.languages.is_empty() {
        return row.coverage_label.clone();
    }
    let names: Vec<String> = row
        .languages
        .iter()
        .map(|code| catalog::language_label(code))
        .collect();
    names.join(", ")
}

pub(crate) fn row_matches(row: &LanguageRowSnapshot, query: &str) -> bool {
    query.is_empty() || row_rank(row, query) < u8::MAX
}

pub(crate) fn row_rank(row: &LanguageRowSnapshot, query: &str) -> u8 {
    if query.is_empty() {
        return 0;
    }
    let pack = row.pack_id.to_ascii_lowercase();
    let coverage = row.coverage_label.to_lowercase();
    if pack == query {
        return 0;
    }
    if coverage == query {
        return 1;
    }
    let mut best = u8::MAX;
    for code in &row.languages {
        let lower = code.to_ascii_lowercase();
        let label = catalog::language_label(code).to_lowercase();
        let rank = if lower == query {
            0
        } else if label == query {
            1
        } else if lower.starts_with(query) {
            2
        } else if label.starts_with(query) {
            3
        } else if lower.contains(query) || label.contains(query) {
            4
        } else {
            u8::MAX
        };
        best = best.min(rank);
    }
    if pack.starts_with(query) || coverage.starts_with(query) {
        best = best.min(2);
    } else if pack.contains(query) || coverage.contains(query) {
        best = best.min(5);
    }
    best
}

fn format_speed(bytes_per_second: u64) -> String {
    let value = bytes_per_second as f64;
    if value >= 1_048_576.0 {
        format!("{:.1} MB/s", value / 1_048_576.0)
    } else if value >= 1024.0 {
        format!("{:.0} KB/s", value / 1024.0)
    } else {
        format!("{:.0} B/s", value)
    }
}

fn format_remaining(seconds: u64) -> String {
    if seconds >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            (seconds / 60) % 60,
            seconds % 60
        )
    } else {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }
}

pub(crate) fn status_text(
    ui: &mut egui::Ui,
    palette: &Palette,
    status: &DownloadRowStatus,
    row: &LanguageRowSnapshot,
    actions: &mut Vec<SettingsAction>,
) {
    match status {
        DownloadRowStatus::NotInstalled => {
            if ui.button(visual_widget(ui, t("Download"))).clicked() {
                actions.push(SettingsAction::InstallPacks(vec![row.pack_id.clone()]));
            }
        }
        DownloadRowStatus::Queued => {
            if ui.button(visual_widget(ui, t("Cancel"))).clicked() {
                actions.push(SettingsAction::CancelDownload(row.pack_id.clone()));
            }
            trailing_label(ui, t("Queued"), 12.5, palette.text_muted, None);
        }
        DownloadRowStatus::Downloading {
            downloaded,
            total,
            speed_bps,
            eta_secs,
        } => {
            if ui.button(visual_widget(ui, t("Cancel"))).clicked() {
                actions.push(SettingsAction::CancelDownload(row.pack_id.clone()));
            }
            let speed = format_speed(*speed_bps);
            let remaining = match eta_secs {
                Some(seconds) => tf(
                    "{speed} - {time} left",
                    &[("speed", &speed), ("time", &format_remaining(*seconds))],
                ),
                None => speed,
            };
            trailing_label(ui, &remaining, 12.5, palette.text_muted, Some(150.0));
            let fraction = if *total > 0 {
                (*downloaded as f32 / *total as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let percent = format!("{}%", (fraction * 100.0).round());
            ui.add(
                egui::ProgressBar::new(fraction)
                    .desired_width(100.0)
                    .animate(false)
                    .text(percent),
            );
        }
        DownloadRowStatus::Paused { downloaded, total } => {
            if ui.button(visual_widget(ui, t("Cancel"))).clicked() {
                actions.push(SettingsAction::CancelDownload(row.pack_id.clone()));
            }
            if ui.button(visual_widget(ui, t("Resume"))).clicked() {
                actions.push(SettingsAction::ResumeDownload(row.pack_id.clone()));
            }
            let paused = tf(
                "Paused  {done} / {total} MB",
                &[
                    ("done", &format!("{:.1}", *downloaded as f64 / 1_048_576.0)),
                    ("total", &format!("{:.1}", *total as f64 / 1_048_576.0)),
                ],
            );
            trailing_label(ui, &paused, 12.5, palette.warning, Some(150.0));
        }
        DownloadRowStatus::Verifying => {
            trailing_label(
                ui,
                t("Verifying checksum..."),
                12.5,
                palette.text_muted,
                None,
            );
        }
        DownloadRowStatus::Installing => {
            trailing_label(ui, t("Installing..."), 12.5, palette.text_muted, None);
        }
        DownloadRowStatus::Installed { verified } => {
            let installed = badge(ui, t("Installed"), palette.success, palette.badge_fill());
            if !verified {
                installed.on_hover_text(t("Installed - Local - unverified"));
            }
        }
        DownloadRowStatus::Error { message } => {
            if !row.is_local && ui.button(visual_widget(ui, t("Remove"))).clicked() {
                actions.push(SettingsAction::RemovePack(row.pack_id.clone()));
            }
            if ui.button(visual_widget(ui, t("Retry"))).clicked() {
                actions.push(SettingsAction::InstallPacks(vec![row.pack_id.clone()]));
            }
            trailing_label(ui, message, 12.5, palette.danger, Some(170.0));
        }
    }
}

fn languages_tab(
    ui: &mut egui::Ui,
    ui_state: &mut SettingsUi,
    snapshot: &SettingsSnapshot,
    palette: &Palette,
    actions: &mut Vec<SettingsAction>,
) {
    row_ui(ui, |ui| {
        bidi_label(
            ui,
            RichText::new(t("Active language:"))
                .size(14.0)
                .color(palette.text_muted),
        );
        let active_label = snapshot
            .installed_languages
            .iter()
            .find(|language| language.active)
            .map(|language| language.label.clone());
        match active_label {
            Some(label) => {
                badge(ui, &label, palette.primary, palette.active_badge_fill());
            }
            None => {
                bidi_label(
                    ui,
                    RichText::new(t("None - install a pack"))
                        .size(14.0)
                        .color(palette.warning),
                );
            }
        }
        if !snapshot.active_language_installed {
            bidi_label(
                ui,
                RichText::new(t("The active language has no installed pack."))
                    .size(12.5)
                    .color(palette.warning),
            );
        }
    });
    ui.add_space(8.0);
    row_ui(ui, |ui| {
        let import_label = t("Import file...");
        let partial_label = snapshot
            .partials_exist
            .then(|| t("Remove incomplete downloads"));
        let button_width = |text: &str| {
            ui.painter()
                .layout_no_wrap(text.to_string(), FontId::proportional(13.0), palette.text)
                .size()
                .x
                + 28.0
        };
        let buttons = button_width(import_label)
            + partial_label.map(button_width).unwrap_or(0.0)
            + if partial_label.is_some() { 8.0 } else { 0.0 };
        let search_width = (ui.available_width() - buttons - 12.0).max(120.0);
        ui.add(
            egui::TextEdit::singleline(&mut ui_state.search)
                .desired_width(search_width)
                .hint_text(t("Search languages")),
        );
        if let Some(label) = partial_label
            && ui.button(visual_widget(ui, label)).clicked()
        {
            actions.push(SettingsAction::ClearPartials);
        }
        if ui.button(visual_widget(ui, import_label)).clicked() {
            actions.push(SettingsAction::ImportPack);
        }
    });
    ui.add_space(8.0);
    let query = ui_state.search.trim().to_lowercase();
    let active_language = snapshot.config.active_language.clone();
    let mut rows: Vec<&LanguageRowSnapshot> = snapshot
        .rows
        .iter()
        .filter(|row| row_matches(row, &query))
        .collect();
    rows.sort_by(|left, right| {
        let rank = row_rank(left, &query).cmp(&row_rank(right, &query));
        let group = |row: &LanguageRowSnapshot| {
            let installed = row.status.is_installed();
            let active = installed && row.languages.iter().any(|code| code == &active_language);
            if active {
                0
            } else if installed {
                1
            } else {
                2
            }
        };
        rank.then_with(|| group(left).cmp(&group(right)))
            .then_with(|| {
                language_title(left)
                    .to_lowercase()
                    .cmp(&language_title(right).to_lowercase())
            })
    });
    if rows.is_empty() {
        ui.add_space(16.0);
        bidi_label(ui, muted(t("No packs match")).color(palette.text_muted));
        return;
    }
    let frame = egui::Frame::new()
        .fill(palette.surface)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::symmetric(16, 4));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        for row in rows {
            language_row(ui, palette, row, snapshot, actions);
        }
    });
}

fn language_row(
    ui: &mut egui::Ui,
    palette: &Palette,
    row: &LanguageRowSnapshot,
    snapshot: &SettingsSnapshot,
    actions: &mut Vec<SettingsAction>,
) {
    let full_width = ui.available_width();
    ui.allocate_ui_with_layout(
        Vec2::new(full_width, LANGUAGE_ROW_HEIGHT),
        egui::Layout::top_down(Align::Min),
        |ui| {
            ui.set_width(full_width);
            let installed = row.status.is_installed();
            let active = installed
                && row
                    .languages
                    .iter()
                    .any(|code| code == &snapshot.config.active_language);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(full_width, 1.0), Sense::hover());
            ui.painter().line_segment(
                [rect.left_top(), rect.right_top()],
                Stroke::new(1.0, palette.border),
            );
            ui.add_space(6.0);
            let status_width = match &row.status {
                DownloadRowStatus::Installed { .. } => 230.0_f32,
                DownloadRowStatus::NotInstalled => 180.0,
                DownloadRowStatus::Paused { .. } => 285.0,
                DownloadRowStatus::Downloading { .. } => 325.0,
                DownloadRowStatus::Queued => 150.0,
                DownloadRowStatus::Error { .. } => 300.0,
                _ => 170.0,
            }
            .min((full_width - 120.0).max(140.0));
            let title_width = (full_width - status_width - 12.0).max(60.0);
            row_ui(ui, |ui| {
                let title = language_title(row);
                let title_galley = elide_galley(
                    ui.painter(),
                    &title,
                    FontId::proportional(14.5),
                    palette.text,
                    title_width,
                );
                let (title_rect, title_response) =
                    ui.allocate_exact_size(Vec2::new(title_width, 28.0), Sense::hover());
                ui.painter().galley(
                    Pos2::new(
                        title_rect.left(),
                        title_rect.center().y - title_galley.size().y * 0.5,
                    ),
                    title_galley,
                    palette.text,
                );
                title_response.on_hover_text(&title);
                trailing(ui, |ui| {
                    ui.set_width(status_width);
                    match &row.status {
                        DownloadRowStatus::Installed { verified } => {
                            if ui.button(visual_widget(ui, t("Remove"))).clicked() {
                                actions.push(SettingsAction::RemovePack(row.pack_id.clone()));
                            }
                            let installed =
                                badge(ui, t("Installed"), palette.success, palette.badge_fill());
                            if !verified {
                                installed.on_hover_text(t("Installed - Local - unverified"));
                            }
                            if active {
                                badge(
                                    ui,
                                    t("Active"),
                                    palette.primary,
                                    palette.active_badge_fill(),
                                );
                            }
                        }
                        DownloadRowStatus::NotInstalled => {
                            let size = catalog::format_size(row.compressed_size);
                            let label = format!("{}  {}", t("Download"), size);
                            let button = egui::Button::new(visual_widget(
                                ui,
                                RichText::new(label)
                                    .size(13.5)
                                    .strong()
                                    .color(palette.on_primary),
                            ))
                            .fill(palette.primary)
                            .stroke(Stroke::NONE);
                            if ui.add(button).clicked() {
                                actions
                                    .push(SettingsAction::InstallPacks(vec![row.pack_id.clone()]));
                            }
                        }
                        _ => {
                            let mut temp = Vec::new();
                            status_text(ui, palette, &row.status, row, &mut temp);
                            actions.extend(temp);
                        }
                    };
                });
            });
        },
    );
}

fn appearance_tab(
    ui: &mut egui::Ui,
    ui_state: &mut SettingsUi,
    snapshot: &SettingsSnapshot,
    palette: &Palette,
    actions: &mut Vec<SettingsAction>,
) {
    let config = &snapshot.config;
    let system = &snapshot.system;

    section_label(ui, palette, t("Theme"));
    let gap = 10.0;
    let card_width = ((ui.available_width() - gap * 2.0) / 3.0).max(120.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for (mode, label) in [
            (ThemeMode::System, t("System")),
            (ThemeMode::Light, t("Light")),
            (ThemeMode::Dark, t("Dark")),
        ] {
            let mode_label = if mode == ThemeMode::System {
                format!("{label} ({})", system.theme_label)
            } else {
                label.to_string()
            };
            if theme_preview_card(ui, mode, &mode_label, card_width, config.theme == mode) {
                actions.push(SettingsAction::SetTheme(mode));
            }
        }
    });
    if ui_state.recording.is_some() {
        ui_state.cancel_recording();
    }
    section_gap(ui);

    section_label(ui, palette, t("Microphone button"));
    card(ui, palette, |ui| {
        let preview_height = 104.0;
        let (preview_rect, _) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), preview_height),
            Sense::hover(),
        );
        ui.painter()
            .rect_filled(preview_rect, CornerRadius::same(10), palette.surface_sunken);
        let opacity = config.mic_opacity.clamp(0.3, 1.0);
        let diameter = config.mic_size.logical_px();
        let center = preview_rect.center();
        let radius = diameter * 0.5;
        let color = MicState::Listening.color(palette);
        if config.mic_visible {
            let painter = ui.painter().with_clip_rect(preview_rect);
            painter.circle_stroke(
                center,
                radius + 4.0,
                Stroke::new(2.0, with_alpha(color, 0.4 * opacity)),
            );
            painter.circle_filled(center, radius, with_alpha(color, opacity));
            let glyph_color = with_alpha(palette.glyph_on(MicState::Listening), opacity);
            paint_glyph(
                &painter,
                MicState::Listening,
                center,
                diameter,
                glyph_color,
                0.35,
            );
            paint_bidi_text(
                &painter,
                Pos2::new(preview_rect.left() + 12.0, preview_rect.top() + 12.0),
                Align2::LEFT_TOP,
                t("Live preview"),
                FontId::proportional(12.0),
                palette.text_muted,
            );
            if config.live_text {
                let bubble = Rect::from_min_size(
                    Pos2::new(center.x - 86.0, preview_rect.top() + 8.0),
                    Vec2::new(172.0, 24.0),
                );
                painter.rect_filled(
                    bubble,
                    CornerRadius::same(12),
                    with_alpha(palette.bubble_bg, 0.9 * opacity),
                );
                paint_bidi_text(
                    &painter,
                    bubble.center(),
                    Align2::CENTER_CENTER,
                    t("Listening..."),
                    FontId::proportional(12.0),
                    palette.bubble_text,
                );
            }
        } else {
            paint_bidi_text(
                ui.painter(),
                center,
                Align2::CENTER_CENTER,
                t("Floating microphone is hidden"),
                FontId::proportional(13.0),
                palette.text_muted,
            );
        }
        ui.add_space(10.0);
        let mut show = config.mic_visible;
        let can_hide = system.overlay_available && (system.tray_available || !system.continuous_on);
        let mut toggle_changed = false;
        setting_row(
            ui,
            palette,
            t("Show floating microphone"),
            Some(t("Keep the microphone button on screen.")),
            56.0,
            |ui| {
                if toggle_switch(ui, palette, show, can_hide).clicked() && can_hide {
                    toggle_changed = true;
                }
            },
        );
        if toggle_changed {
            show = !show;
            actions.push(SettingsAction::SetMicVisible(show));
        }
        if !system.overlay_available {
            bidi_label(
                ui,
                muted(t(
                    "This desktop cannot provide a non-focus floating microphone host.",
                ))
                .color(palette.text_muted),
            );
        } else if !system.tray_available && system.continuous_on {
            bidi_label(ui,
                muted(t("A tray icon or the floating microphone must stay visible while listening continuously."))
                    .color(palette.text_muted),
            );
        }
        divider(ui, palette);
        let sizes = [MicSize::Small, MicSize::Medium, MicSize::Large];
        let size_labels: Vec<String> = sizes
            .iter()
            .map(|option| {
                tf(
                    "{size} {px}",
                    &[
                        ("size", option.label()),
                        ("px", &format!("{}", option.logical_px() as u32)),
                    ],
                )
            })
            .collect();
        let selected_size = sizes
            .iter()
            .position(|option| *option == config.mic_size)
            .unwrap_or(1);
        let options: Vec<(&str, bool)> = size_labels
            .iter()
            .enumerate()
            .map(|(index, label)| (label.as_str(), index == selected_size))
            .collect();
        setting_row(
            ui,
            palette,
            t("Size"),
            Some(t("Diameter of the floating microphone button.")),
            270.0,
            |ui| {
                if let Some(index) = segmented(ui, palette, &options, true) {
                    actions.push(SettingsAction::SetMicSize(sizes[index]));
                }
            },
        );
        divider(ui, palette);
        setting_row(
            ui,
            palette,
            t("Opacity"),
            Some(t("Transparency of the floating microphone button.")),
            270.0,
            |ui| {
                let mut value = config.mic_opacity;
                let response = ui.add(
                    egui::Slider::new(&mut value, 0.3..=1.0)
                        .show_value(false)
                        .custom_formatter(|value, _| format!("{:.0}%", value * 100.0)),
                );
                if response.changed() {
                    actions.push(SettingsAction::SetMicOpacity(value));
                }
                bidi_label(
                    ui,
                    RichText::new(format!("{:.0}%", config.mic_opacity * 100.0))
                        .size(13.0)
                        .color(palette.text_muted),
                );
            },
        );
        divider(ui, palette);
        if let Some(value) = toggle_row(
            ui,
            palette,
            t("Show live text"),
            Some(t("Show a small bubble with text while you speak.")),
            config.live_text,
            true,
        ) {
            actions.push(SettingsAction::SetLiveText(value));
        }
        divider(ui, palette);
        let position = match &config.mic_position {
            Some(saved) => tf(
                "Custom position on {display}",
                &[("display", &saved.display)],
            ),
            None => t("Bottom-right of primary display").to_string(),
        };
        setting_row(ui, palette, t("Position"), Some(&position), 140.0, |ui| {
            if ui
                .add_enabled(
                    config.mic_position.is_some(),
                    egui::Button::new(visual_widget(
                        ui,
                        RichText::new(t("Reset position")).size(13.0),
                    )),
                )
                .clicked()
            {
                actions.push(SettingsAction::ResetMicPosition);
            }
        });
    });
}

fn theme_preview_card(
    ui: &mut egui::Ui,
    mode: ThemeMode,
    label: &str,
    width: f32,
    selected: bool,
) -> bool {
    let palette = Palette::for_mode(ui.ctx().theme() == egui::Theme::Dark);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 126.0), Sense::click());
    let border = if selected {
        Stroke::new(2.0, palette.primary)
    } else if response.hovered() {
        Stroke::new(1.0, palette.border_strong)
    } else {
        Stroke::new(1.0, palette.border)
    };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(10), palette.surface);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(10),
        border,
        egui::StrokeKind::Inside,
    );
    let preview = Rect::from_min_size(
        Pos2::new(rect.left() + 10.0, rect.top() + 10.0),
        Vec2::new(rect.width() - 20.0, 78.0),
    );
    let light = Palette::for_mode(false);
    let dark = Palette::for_mode(true);
    let painter = ui.painter().with_clip_rect(preview);
    match mode {
        ThemeMode::Light => paint_theme_mock(&painter, preview, &light),
        ThemeMode::Dark => paint_theme_mock(&painter, preview, &dark),
        ThemeMode::System => {
            let left =
                Rect::from_min_max(preview.min, Pos2::new(preview.center().x, preview.max.y));
            let right =
                Rect::from_min_max(Pos2::new(preview.center().x, preview.min.y), preview.max);
            paint_theme_mock(&painter.with_clip_rect(left), left, &light);
            paint_theme_mock(&painter.with_clip_rect(right), right, &dark);
        }
    }
    paint_bidi_text(
        ui.painter(),
        Pos2::new(rect.center().x, rect.bottom() - 18.0),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(13.0),
        if selected {
            palette.primary
        } else {
            palette.text
        },
    );
    if selected {
        let center = Pos2::new(rect.right() - 14.0, rect.top() + 14.0);
        ui.painter().circle_filled(center, 8.0, palette.primary);
        let tick = Stroke::new(1.8, palette.on_primary);
        ui.painter().line_segment(
            [center + Vec2::new(-3.5, 0.0), center + Vec2::new(-0.5, 3.0)],
            tick,
        );
        ui.painter().line_segment(
            [center + Vec2::new(-0.5, 3.0), center + Vec2::new(4.0, -3.0)],
            tick,
        );
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.clicked() && !selected
}

fn paint_theme_mock(painter: &egui::Painter, rect: Rect, palette: &Palette) {
    painter.rect_filled(rect, CornerRadius::same(6), palette.background);
    let card = Rect::from_min_size(
        Pos2::new(rect.left() + 10.0, rect.top() + 10.0),
        Vec2::new(rect.width() - 20.0, rect.height() - 26.0),
    );
    painter.rect_filled(card, CornerRadius::same(5), palette.surface);
    painter.rect_stroke(
        card,
        CornerRadius::same(5),
        Stroke::new(1.0, palette.border),
        egui::StrokeKind::Inside,
    );
    let line = Rect::from_min_size(
        Pos2::new(card.left() + 9.0, card.top() + 10.0),
        Vec2::new((card.width() * 0.55).max(14.0), 5.0),
    );
    painter.rect_filled(line, CornerRadius::same(2), palette.text);
    let sub = Rect::from_min_size(
        Pos2::new(card.left() + 9.0, card.top() + 21.0),
        Vec2::new((card.width() * 0.72).max(16.0), 4.0),
    );
    painter.rect_filled(sub, CornerRadius::same(2), palette.text_muted);
    let button = Rect::from_min_size(
        Pos2::new(card.left() + 9.0, card.bottom() - 17.0),
        Vec2::new(38.0, 10.0),
    );
    painter.rect_filled(button, CornerRadius::same(5), palette.primary);
    let side = Rect::from_min_size(
        Pos2::new(rect.left() + 6.0, rect.bottom() - 11.0),
        Vec2::new(rect.width() - 12.0, 3.0),
    );
    painter.rect_filled(side, CornerRadius::same(2), palette.border);
}
