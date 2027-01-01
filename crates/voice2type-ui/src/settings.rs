use egui::{
    Align, Align2, Color32, Context, CornerRadius, FontId, Pos2, Rect, RichText, ScrollArea, Sense,
    Shape, Stroke, Vec2,
};
use voice2type_core::catalog;
use voice2type_core::config::{InsertionMode, MicSize, PasteChord, TalkBehavior, ThemeMode};
use voice2type_core::i18n::{self, t, tf};
use voice2type_core::shortcut::{Shortcut, ShortcutAction, ShortcutError, validate_candidate};

use crate::icons::brand_logo_texture;
use crate::overlay::paint_glyph;
use crate::shortcut_input::{ChordInput, capture_chord};
use crate::theme::{
    MicState, Palette, apply_palette, body_layout, muted, page_title, row_ui, with_alpha,
};
use crate::view::{
    DownloadRowStatus, IDLE_UNLOAD_OPTIONS_MIN, LanguageRowSnapshot, PHRASE_PAUSE_OPTIONS_MS,
    SILENCE_OPTIONS_MS, SettingsSnapshot, ShortcutConflict, ShortcutRowSnapshot,
};

const PAGE_PADDING: f32 = 32.0;
const SIDEBAR_WIDTH: f32 = 240.0;
const LANGUAGE_ROW_HEIGHT: f32 = 56.0;
const INTERFACE_ROW_HEIGHT: f32 = 40.0;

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

    let sidebar_frame = egui::Frame::new()
        .fill(palette.sidebar_fill())
        .inner_margin(egui::Margin::same(16));
    let sidebar = if i18n::ui_is_rtl() {
        egui::Panel::right("settings-sidebar")
    } else {
        egui::Panel::left("settings-sidebar")
    };
    sidebar
        .exact_size(SIDEBAR_WIDTH)
        .resizable(false)
        .show_separator_line(false)
        .frame(sidebar_frame)
        .show(root_ui, |ui| {
            sidebar_content(ui, ui_state, &palette);
        });

    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(palette.background)
                .inner_margin(egui::Margin::same(PAGE_PADDING as i8)),
        )
        .show(root_ui, |ui| {
            let mut body = |ui: &mut egui::Ui| {
                ui.label(page_title(ui_state.tab.label()).color(palette.text));
                ui.add_space(8.0);
                if let Some(message) = &snapshot.message {
                    banner(ui, message, palette.accent, palette.text);
                    ui.add_space(8.0);
                }
                if let Some(conflict) = display_conflict(ui_state, snapshot) {
                    let frame = egui::Frame::new()
                        .fill(with_alpha(palette.danger, 0.12))
                        .stroke(Stroke::new(1.0, with_alpha(palette.danger, 0.45)))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(egui::Margin::symmetric(14, 10));
                    frame.show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(&conflict.message)
                                    .size(13.0)
                                    .color(palette.danger),
                            );
                            if conflict.retryable && ui.button(t("Try again")).clicked() {
                                ui_state.start_recording(conflict.action);
                            }
                            if ui.button(t("Cancel")).clicked() {
                                ui_state.conflict = None;
                                actions.push(SettingsAction::ClearShortcutConflict);
                            }
                        });
                    });
                    ui.add_space(8.0);
                }
                match ui_state.tab {
                    SettingsTab::Languages => {
                        languages_tab(ui, ui_state, snapshot, &palette, &mut actions)
                    }
                    other => {
                        ScrollArea::vertical()
                            .id_salt(format!("settings-scroll-{other:?}"))
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                match other {
                                    SettingsTab::General => {
                                        general_tab(ui, ui_state, snapshot, &palette, &mut actions)
                                    }
                                    SettingsTab::Shortcuts => shortcuts_tab(
                                        ui,
                                        ui_state,
                                        snapshot,
                                        &palette,
                                        &mut actions,
                                    ),
                                    SettingsTab::Appearance => {
                                        appearance_tab(ui, snapshot, &palette, &mut actions)
                                    }
                                    SettingsTab::Languages => {}
                                }
                                ui.add_space(24.0);
                            });
                    }
                }
            };
            body_layout(ui, &mut body);
        });
    actions
}

fn sidebar_content(ui: &mut egui::Ui, ui_state: &mut SettingsUi, palette: &Palette) {
    ui.add_space(8.0);
    let rtl = i18n::ui_is_rtl();
    let texture = brand_logo_texture(ui.ctx());
    ui.horizontal(|ui| {
        let image = egui::Image::new(&texture)
            .fit_to_exact_size(Vec2::splat(40.0))
            .corner_radius(CornerRadius::same(10));
        ui.add(image);
        ui.label(
            RichText::new("Voice2Type")
                .size(19.0)
                .strong()
                .color(palette.text),
        );
    });
    ui.add_space(24.0);
    let tabs: Vec<SettingsTab> = if rtl {
        SettingsTab::ALL.iter().rev().copied().collect()
    } else {
        SettingsTab::ALL.to_vec()
    };
    for tab in tabs {
        if nav_item(ui, tab, ui_state.tab == tab, palette).clicked() {
            ui_state.tab = tab;
        }
        ui.add_space(4.0);
    }
    ui.with_layout(
        egui::Layout::bottom_up(if rtl { Align::Min } else { Align::Max }),
        |ui| {
            ui.add_space(4.0);
            ui.label(
                RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                    .size(12.0)
                    .color(palette.text_muted),
            );
        },
    );
}

fn nav_item(
    ui: &mut egui::Ui,
    tab: SettingsTab,
    selected: bool,
    palette: &Palette,
) -> egui::Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 42.0), Sense::click());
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
    let rtl = i18n::ui_is_rtl();
    let icon_center = if rtl {
        Pos2::new(rect.right() - 24.0, rect.center().y)
    } else {
        Pos2::new(rect.left() + 24.0, rect.center().y)
    };
    paint_nav_icon(ui.painter(), tab, icon_center, color);
    let font = FontId::proportional(14.5);
    let text = tab.label();
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, color);
    let text_pos = if rtl {
        Pos2::new(rect.right() - 46.0, rect.center().y)
    } else {
        Pos2::new(rect.left() + 46.0, rect.center().y)
    };
    let offset = Vec2::new(
        if rtl { -galley.size().x } else { 0.0 },
        -galley.size().y * 0.5,
    );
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
        ui.label(RichText::new(message).size(13.0).color(text_color));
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

pub(crate) fn card(ui: &mut egui::Ui, palette: &Palette, content: impl FnOnce(&mut egui::Ui)) {
    palette.card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        content(ui);
    });
}

fn section_label(ui: &mut egui::Ui, palette: &Palette, text: &str) {
    ui.label(RichText::new(text).size(15.0).strong().color(palette.text));
    ui.add_space(8.0);
}

fn section_gap(ui: &mut egui::Ui) {
    ui.add_space(16.0);
}

pub(crate) fn badge(ui: &mut egui::Ui, text: &str, fg: Color32, bg: Color32) -> egui::Response {
    let font = FontId::proportional(12.0);
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, fg);
    let size = Vec2::new(galley.size().x + 18.0, 23.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(11), bg);
    ui.painter()
        .galley(rect.center() - galley.size() * 0.5, galley, fg);
    response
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
        let mut autostart = config.autostart;
        let response = ui.add_enabled(
            system.autostart_available,
            egui::Checkbox::new(&mut autostart, t("Start Voice2Type when I sign in")),
        );
        if response.changed() {
            actions.push(SettingsAction::SetAutostart(autostart));
        }
        if let Some(note) = &system.autostart_note {
            ui.label(muted(note).color(palette.text_muted));
        }
        ui.add_space(8.0);
        let can_resume = system.continuous_on && config.autostart && system.autostart_available;
        let mut resume = config.resume_continuous && can_resume;
        let resume_response = ui.add_enabled(
            can_resume,
            egui::Checkbox::new(&mut resume, t("Resume continuous listening after startup")),
        );
        if resume_response.changed() {
            actions.push(SettingsAction::SetResumeContinuous(resume));
        }
        if can_resume {
            ui.label(
                muted(t(
                    "Starts continuous listening 2 s after launch if a model is ready.",
                ))
                .color(palette.text_muted),
            );
        } else {
            ui.label(
                muted(t(
                    "Available while continuous listening is on and Voice2Type starts when you sign in.",
                ))
                .color(palette.text_muted),
            );
        }
    });
    section_gap(ui);

    section_label(ui, palette, t("Continuous listening"));
    card(ui, palette, |ui| {
        let mut enabled = system.continuous_on;
        if ui
            .checkbox(
                &mut enabled,
                t("Listen continuously and type each phrase after a pause"),
            )
            .changed()
        {
            actions.push(SettingsAction::SetContinuous(enabled));
        }
        ui.add_space(4.0);
        row_ui(ui, |ui| {
            let state_text = if system.continuous_on {
                palette.active_badge_fill()
            } else {
                palette.surface_sunken
            };
            let state_color = if system.continuous_on {
                palette.primary
            } else {
                palette.text_muted
            };
            badge(ui, &system.continuous_label, state_color, state_text);
            ui.label(
                muted(&tf(
                    "Pause/Resume shortcut: {shortcut}",
                    &[(
                        "shortcut",
                        &snapshot.rendered_shortcut(ShortcutAction::PauseResume),
                    )],
                ))
                .color(palette.text_muted),
            );
        });
        if !snapshot.active_language_installed {
            ui.add_space(8.0);
            row_ui(ui, |ui| {
                ui.label(
                    RichText::new(t("Requires a language pack."))
                        .size(13.0)
                        .color(palette.warning),
                );
                if ui.button(t("Open Languages")).clicked() {
                    ui_state.tab = SettingsTab::Languages;
                }
            });
        }
    });
    section_gap(ui);

    section_label(ui, palette, t("Microphone"));
    card(ui, palette, |ui| {
        egui::Grid::new("settings-microphone-grid")
            .num_columns(2)
            .spacing([16.0, 10.0])
            .show(ui, |ui| {
                ui.label(t("Microphone"));
                row_ui(ui, |ui| {
                    let selected_label = system
                        .mic_devices
                        .iter()
                        .find(|device| device.id == config.microphone)
                        .map(|device| device.label.clone())
                        .unwrap_or_else(|| t("System default").to_string());
                    let mut chosen = config.microphone.clone();
                    egui::ComboBox::from_id_salt("settings-microphone")
                        .width(220.0)
                        .selected_text(selected_label)
                        .show_ui(ui, |ui| {
                            for device in &system.mic_devices {
                                if ui
                                    .selectable_value(&mut chosen, device.id.clone(), &device.label)
                                    .changed()
                                {
                                    actions.push(SettingsAction::SetMicrophone(chosen.clone()));
                                }
                            }
                        });
                    let testing = ui_state.testing_microphone;
                    if ui
                        .button(if testing { t("Stop test") } else { t("Test") })
                        .clicked()
                    {
                        ui_state.testing_microphone = !testing;
                        actions.push(SettingsAction::TestMicrophone(ui_state.testing_microphone));
                    }
                });
                ui.end_row();
                if ui_state.testing_microphone {
                    ui.label(t("Level"));
                    let db = system.mic_level_db.unwrap_or(-60.0);
                    let fraction = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
                    ui.add(
                        egui::ProgressBar::new(fraction)
                            .desired_width(260.0)
                            .animate(false)
                            .text(format!("{db:.0} dB")),
                    );
                    ui.end_row();
                }
                ui.label("");
                let mut auto_stop = config.auto_stop;
                if ui
                    .checkbox(&mut auto_stop, t("Auto-stop after silence"))
                    .changed()
                {
                    actions.push(SettingsAction::SetAutoStop(auto_stop));
                }
                ui.end_row();
                ui.label("");
                row_ui(ui, |ui| {
                    let mut silence = config.silence_ms;
                    let label = format!("{:.1} s", config.silence_ms as f32 / 1000.0);
                    ui.add_enabled_ui(config.auto_stop, |ui| {
                        egui::ComboBox::from_id_salt("settings-silence")
                            .width(96.0)
                            .selected_text(label)
                            .show_ui(ui, |ui| {
                                for option in SILENCE_OPTIONS_MS {
                                    let text = format!("{:.1} s", option as f32 / 1000.0);
                                    if ui.selectable_value(&mut silence, option, text).changed() {
                                        actions.push(SettingsAction::SetSilenceMs(silence));
                                    }
                                }
                            });
                    });
                    if !SILENCE_OPTIONS_MS.contains(&config.silence_ms) {
                        ui.label(
                            muted(t(
                                "The configured silence timeout is outside the preset list.",
                            ))
                            .color(palette.text_muted),
                        );
                    }
                });
                ui.end_row();
                ui.label(t("Continuous phrase pause"));
                row_ui(ui, |ui| {
                    let mut pause = config.phrase_pause_ms;
                    let label = format!("{:.1} s", config.phrase_pause_ms as f32 / 1000.0);
                    ui.add_enabled_ui(system.continuous_on, |ui| {
                        egui::ComboBox::from_id_salt("settings-phrase-pause")
                            .width(96.0)
                            .selected_text(label)
                            .show_ui(ui, |ui| {
                                for option in PHRASE_PAUSE_OPTIONS_MS {
                                    let text = format!("{:.1} s", option as f32 / 1000.0);
                                    if ui.selectable_value(&mut pause, option, text).changed() {
                                        actions.push(SettingsAction::SetPhrasePauseMs(pause));
                                    }
                                }
                            });
                    });
                });
                ui.end_row();
                ui.label("");
                let mut space = snapshot.space_between_phrases;
                if ui
                    .add_enabled(
                        system.continuous_on,
                        egui::Checkbox::new(
                            &mut space,
                            t("Space between phrases in continuous mode"),
                        ),
                    )
                    .changed()
                {
                    actions.push(SettingsAction::SetSpaceBetweenPhrases(space));
                }
                ui.end_row();
            });
    });
    section_gap(ui);

    section_label(ui, palette, t("Model and insertion"));
    card(ui, palette, |ui| {
        egui::Grid::new("settings-model-grid")
            .num_columns(2)
            .spacing([16.0, 10.0])
            .show(ui, |ui| {
                ui.label(t("Idle unload"));
                let mut idle = config.idle_unload_minutes;
                let label = idle_unload_label(config.idle_unload_minutes);
                egui::ComboBox::from_id_salt("settings-idle-unload")
                    .width(160.0)
                    .selected_text(label)
                    .show_ui(ui, |ui| {
                        for option in IDLE_UNLOAD_OPTIONS_MIN {
                            let text = idle_unload_label(option);
                            if ui.selectable_value(&mut idle, option, text).changed() {
                                actions.push(SettingsAction::SetIdleUnloadMinutes(idle));
                            }
                        }
                    });
                ui.end_row();
                ui.label(t("Insertion"));
                let mut mode = config.insertion_mode;
                let mode_label = insertion_label(mode);
                egui::ComboBox::from_id_salt("settings-insertion-mode")
                    .width(160.0)
                    .selected_text(mode_label)
                    .show_ui(ui, |ui| {
                        for option in [
                            InsertionMode::Auto,
                            InsertionMode::Direct,
                            InsertionMode::Clipboard,
                        ] {
                            if ui
                                .selectable_value(&mut mode, option, insertion_label(option))
                                .changed()
                            {
                                actions.push(SettingsAction::SetInsertionMode(mode));
                            }
                        }
                    });
                ui.end_row();
                ui.label(t("Terminal paste"));
                let mut chord = config.paste_chord;
                egui::ComboBox::from_id_salt("settings-paste-chord")
                    .width(160.0)
                    .selected_text(paste_chord_label(chord))
                    .show_ui(ui, |ui| {
                        for option in [PasteChord::Auto, PasteChord::CtrlV, PasteChord::CtrlShiftV]
                        {
                            if ui
                                .selectable_value(&mut chord, option, paste_chord_label(option))
                                .changed()
                            {
                                actions.push(SettingsAction::SetPasteChord(chord));
                            }
                        }
                    });
                ui.end_row();
            });
    });
    section_gap(ui);

    section_label(ui, palette, t("System"));
    card(ui, palette, |ui| {
        egui::Grid::new("settings-system-grid")
            .num_columns(2)
            .spacing([16.0, 8.0])
            .show(ui, |ui| {
                ui.label(RichText::new(t("Microphone")).color(palette.text_muted));
                ui.label(&system.microphone);
                ui.end_row();
                ui.label(RichText::new(t("Accessibility")).color(palette.text_muted));
                ui.label(&system.accessibility);
                ui.end_row();
                ui.label(RichText::new(t("Model")).color(palette.text_muted));
                ui.label(&system.model);
                ui.end_row();
                ui.label(RichText::new(t("Password-field pause")).color(palette.text_muted));
                ui.label(&system.password_pause);
                ui.end_row();
            });
    });
    section_gap(ui);

    interface_language_section(ui, ui_state, snapshot, palette, actions);
}

fn interface_language_section(
    ui: &mut egui::Ui,
    ui_state: &mut SettingsUi,
    snapshot: &SettingsSnapshot,
    palette: &Palette,
    actions: &mut Vec<SettingsAction>,
) {
    section_label(ui, palette, t("Interface language"));
    card(ui, palette, |ui| {
        ui.label(
            muted(t(
                "Choose the language used by the Voice2Type interface. Speech recognition languages are selected separately in the Languages tab.",
            ))
            .color(palette.text_muted),
        );
        ui.add_space(8.0);
        let current = i18n::language_by_code(&snapshot.config.interface_language)
            .or_else(|| i18n::language_by_code("en"));
        if let Some(language) = current {
            badge(
                ui,
                &format!("{} - {}", language.native_name, language.english_name),
                palette.primary,
                palette.active_badge_fill(),
            );
        }
        ui.add_space(8.0);
        ui.add(
            egui::TextEdit::singleline(&mut ui_state.interface_search)
                .desired_width(f32::INFINITY)
                .hint_text(t("Search by name or code")),
        );
        ui.add_space(4.0);
        ui.label(
            muted(t(
                "Interface translations are machine translated. Interface language changes immediately without restarting the app.",
            ))
            .color(palette.text_muted),
        );
        ui.add_space(8.0);
        let matches = i18n::search_languages(&ui_state.interface_search);
        if matches.is_empty() {
            ui.label(muted(t("No languages match")).color(palette.text_muted));
            return;
        }
        let total = matches.len();
        let list_height = (total as f32 * INTERFACE_ROW_HEIGHT).min(280.0);
        ScrollArea::vertical()
            .id_salt("settings-interface-scroll")
            .max_height(list_height)
            .auto_shrink([false, false])
            .show_rows(ui, INTERFACE_ROW_HEIGHT, total, |ui, range| {
                for index in range {
                    let language = matches[index];
                    let selected = snapshot.config.interface_language == language.code;
                    let (rect, response) = ui.allocate_exact_size(
                        Vec2::new(ui.available_width(), INTERFACE_ROW_HEIGHT),
                        Sense::click(),
                    );
                    if selected {
                        ui.painter().rect_filled(
                            rect,
                            CornerRadius::same(8),
                            with_alpha(palette.primary, if palette.dark { 0.22 } else { 0.10 }),
                        );
                    } else if response.hovered() {
                        ui.painter().rect_filled(
                            rect,
                            CornerRadius::same(8),
                            with_alpha(palette.text_muted, 0.08),
                        );
                    }
                    let rtl = i18n::ui_is_rtl();
                    let label = format!("{}  ({})", language.native_name, language.english_name);
                    let color = if selected {
                        palette.primary
                    } else {
                        palette.text
                    };
                    let galley =
                        ui.painter()
                            .layout_no_wrap(label, FontId::proportional(14.0), color);
                    let pos = if rtl {
                        Pos2::new(rect.right() - 12.0, rect.center().y)
                    } else {
                        Pos2::new(rect.left() + 12.0, rect.center().y)
                    };
                    let top_left = pos
                        + Vec2::new(
                            if rtl { -galley.size().x } else { 0.0 },
                            -galley.size().y * 0.5,
                        );
                    ui.painter().with_clip_rect(rect).galley(
                        Pos2::new(top_left.x, top_left.y),
                        galley,
                        color,
                    );
                    if response.clicked() && !selected {
                        actions.push(SettingsAction::SetInterfaceLanguage(
                            language.code.to_string(),
                        ));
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
    card(ui, palette, |ui| {
        let rows: Vec<ShortcutRowSnapshot> = snapshot.shortcuts.clone();
        for (index, row) in rows.iter().enumerate() {
            if index > 0 {
                ui.add_space(4.0);
                ui.separator();
                ui.add_space(4.0);
            }
            let recording = ui_state.recording == Some(row.action_kind);
            row_ui(ui, |ui| {
                ui.add_sized(
                    [220.0, 28.0],
                    egui::Label::new(
                        RichText::new(row.action_kind.label())
                            .size(14.0)
                            .strong()
                            .color(palette.text),
                    )
                    .halign(Align::LEFT),
                );
                let button_text = if recording {
                    ui_state.recorder_hint.clone()
                } else {
                    row.rendered.clone()
                };
                let button =
                    egui::Button::new(RichText::new(button_text).size(13.5).color(if recording {
                        palette.accent
                    } else {
                        palette.text
                    }))
                    .min_size(Vec2::new(190.0, 32.0));
                if ui.add(button).clicked() {
                    ui_state.start_recording(row.action_kind);
                }
                let mut on = row.active;
                if ui.checkbox(&mut on, "").changed() {
                    if on {
                        ui_state.start_recording(row.action_kind);
                    } else {
                        actions.push(SettingsAction::DisableShortcut(row.action_kind));
                    }
                }
            });
            if recording {
                ui.label(
                    muted(t(
                        "Press the keys... Escape cancels. Modifier-only input is ignored.",
                    ))
                    .color(palette.text_muted),
                );
            }
            if !row.active
                && let Some(suggested) = suggestion_text(row, snapshot.platform)
            {
                ui.label(
                    muted(&tf("Suggested: {suggested}", &[("suggested", &suggested)]))
                        .color(palette.text_muted),
                );
            }
            if row.action_kind == ShortcutAction::Talk {
                ui.add_space(4.0);
                row_ui(ui, |ui| {
                    let mut behavior = snapshot.config.talk_behavior;
                    if ui
                        .radio_value(&mut behavior, TalkBehavior::PushToTalk, t("Hold to talk"))
                        .changed()
                    {
                        actions.push(SettingsAction::SetTalkBehavior(behavior));
                    }
                    if ui
                        .radio_value(&mut behavior, TalkBehavior::Toggle, t("Tap to start/stop"))
                        .changed()
                    {
                        actions.push(SettingsAction::SetTalkBehavior(behavior));
                    }
                });
            }
        }
    });
    ui.add_space(16.0);
    row_ui(ui, |ui| {
        let reset = ui.add_enabled(
            !snapshot.default_shortcuts,
            egui::Button::new(t("Reset all to defaults")),
        );
        if reset.clicked() {
            actions.push(SettingsAction::ResetShortcuts);
        }
    });
    ui.add_space(8.0);
    ui.label(
        muted(
            t("Note: Windows reserves Windows-key combinations (including Win+H, voice typing) and F12. macOS and Linux desktops reserve some system shortcuts. A chord that cannot be registered is shown as a conflict."),
        )
        .color(palette.text_muted),
    );
}

fn suggestion_text(
    row: &ShortcutRowSnapshot,
    platform: voice2type_core::shortcut::Platform,
) -> Option<String> {
    if row.rendered != i18n::tr_owned("Disabled - Record") {
        return None;
    }
    let suggested = row.action_kind.suggested_shortcut()?;
    Some(suggested.display(platform))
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
    if query.is_empty() {
        return true;
    }
    row.pack_id.to_ascii_lowercase().contains(query)
        || row.coverage_label.to_ascii_lowercase().contains(query)
        || row.languages.iter().any(|code| {
            code.to_ascii_lowercase().contains(query)
                || catalog::language_label(code).to_lowercase().contains(query)
        })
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
            if ui.button(t("Download")).clicked() {
                actions.push(SettingsAction::InstallPacks(vec![row.pack_id.clone()]));
            }
        }
        DownloadRowStatus::Queued => {
            ui.label(muted(t("Queued")).color(palette.text_muted));
            if ui.button(t("Cancel")).clicked() {
                actions.push(SettingsAction::CancelDownload(row.pack_id.clone()));
            }
        }
        DownloadRowStatus::Downloading { downloaded, total } => {
            let fraction = if *total > 0 {
                (*downloaded as f32 / *total as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let percent = format!("{}%", (fraction * 100.0).round());
            ui.label(muted(&percent).color(palette.text_muted));
            ui.add(
                egui::ProgressBar::new(fraction)
                    .desired_width(110.0)
                    .animate(false),
            );
            if ui.button(t("Cancel")).clicked() {
                actions.push(SettingsAction::CancelDownload(row.pack_id.clone()));
            }
        }
        DownloadRowStatus::Paused { downloaded, total } => {
            ui.label(
                RichText::new(tf(
                    "Paused  {done} / {total} MB",
                    &[
                        ("done", &format!("{:.1}", *downloaded as f64 / 1_048_576.0)),
                        ("total", &format!("{:.1}", *total as f64 / 1_048_576.0)),
                    ],
                ))
                .size(12.5)
                .color(palette.warning),
            );
            if ui.button(t("Resume")).clicked() {
                actions.push(SettingsAction::ResumeDownload(row.pack_id.clone()));
            }
            if ui.button(t("Cancel")).clicked() {
                actions.push(SettingsAction::CancelDownload(row.pack_id.clone()));
            }
        }
        DownloadRowStatus::Verifying => {
            ui.label(muted(t("Verifying checksum...")).color(palette.text_muted));
        }
        DownloadRowStatus::Installing => {
            ui.label(muted(t("Installing...")).color(palette.text_muted));
        }
        DownloadRowStatus::Installed { verified } => {
            let installed = badge(ui, t("Installed"), palette.success, palette.badge_fill());
            if !verified {
                installed.on_hover_text(t("Installed - Local - unverified"));
            }
        }
        DownloadRowStatus::Error { message } => {
            ui.label(RichText::new(message).size(12.5).color(palette.danger));
            if ui.button(t("Retry")).clicked() {
                actions.push(SettingsAction::InstallPacks(vec![row.pack_id.clone()]));
            }
            if !row.is_local && ui.button(t("Remove")).clicked() {
                actions.push(SettingsAction::RemovePack(row.pack_id.clone()));
            }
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
        ui.label(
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
                ui.label(
                    RichText::new(t("None - install a pack"))
                        .size(14.0)
                        .color(palette.warning),
                );
            }
        }
        if !snapshot.active_language_installed {
            ui.label(
                RichText::new(t("The active language has no installed pack."))
                    .size(12.5)
                    .color(palette.warning),
            );
        }
    });
    ui.add_space(8.0);
    row_ui(ui, |ui| {
        let menu_width = 34.0;
        let search_width = (ui.available_width() - menu_width - 8.0).max(160.0);
        ui.add(
            egui::TextEdit::singleline(&mut ui_state.search)
                .desired_width(search_width)
                .hint_text(t("Search languages")),
        );
        ui.menu_button("...", |ui| {
            if ui.button(t("Import file...")).clicked() {
                actions.push(SettingsAction::ImportPack);
                ui.close();
            }
            if ui
                .add_enabled(
                    snapshot.partials_exist,
                    egui::Button::new(t("Remove incomplete downloads")),
                )
                .clicked()
            {
                actions.push(SettingsAction::ClearPartials);
                ui.close();
            }
        });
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
        let rank = |row: &LanguageRowSnapshot| {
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
        rank(left).cmp(&rank(right)).then_with(|| {
            language_title(left)
                .to_lowercase()
                .cmp(&language_title(right).to_lowercase())
        })
    });
    if rows.is_empty() {
        ui.add_space(16.0);
        ui.label(muted(t("No packs match")).color(palette.text_muted));
        return;
    }
    let frame = egui::Frame::new()
        .fill(palette.surface)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::symmetric(16, 4));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        let total = rows.len();
        let visible_height = (total as f32 * LANGUAGE_ROW_HEIGHT)
            .min((ui.available_height() - 8.0).max(LANGUAGE_ROW_HEIGHT));
        ScrollArea::vertical()
            .id_salt("settings-languages-scroll")
            .max_height(visible_height)
            .auto_shrink([false, false])
            .show_rows(ui, LANGUAGE_ROW_HEIGHT, total, |ui, range| {
                for index in range {
                    let row = rows[index];
                    language_row(ui, palette, row, snapshot, actions);
                }
            });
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
            ui.horizontal(|ui| {
                let title = language_title(row);
                let title_width = (full_width - 280.0).max(160.0);
                let title_response = ui.add_sized(
                    [title_width, 28.0],
                    egui::Label::new(
                        RichText::new(&title)
                            .size(14.5)
                            .strong()
                            .color(palette.text),
                    )
                    .truncate(),
                );
                title_response.on_hover_text(&title);
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    match &row.status {
                        DownloadRowStatus::Installed { verified } => {
                            if ui.button(t("Remove")).clicked() {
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
                            let button = egui::Button::new(
                                RichText::new(label)
                                    .size(13.5)
                                    .strong()
                                    .color(palette.on_primary),
                            )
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
    snapshot: &SettingsSnapshot,
    palette: &Palette,
    actions: &mut Vec<SettingsAction>,
) {
    let config = &snapshot.config;
    let system = &snapshot.system;

    section_label(ui, palette, t("Theme"));
    card(ui, palette, |ui| {
        let current = config.theme;
        let options = [
            (ThemeMode::System, t("System default")),
            (ThemeMode::Light, t("Light")),
            (ThemeMode::Dark, t("Dark")),
        ];
        for (mode, label) in options {
            let selected = current == mode;
            let width = ui.available_width();
            let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 44.0), Sense::click());
            if selected {
                ui.painter().rect_filled(
                    rect,
                    CornerRadius::same(10),
                    with_alpha(palette.primary, if palette.dark { 0.24 } else { 0.10 }),
                );
            } else if response.hovered() {
                ui.painter().rect_filled(
                    rect,
                    CornerRadius::same(10),
                    with_alpha(palette.text_muted, 0.08),
                );
            }
            let center_y = rect.center().y;
            let radio_center = Pos2::new(rect.left() + 20.0, center_y);
            ui.painter().circle_stroke(
                radio_center,
                8.0,
                Stroke::new(
                    1.6,
                    if selected {
                        palette.primary
                    } else {
                        palette.border_strong
                    },
                ),
            );
            if selected {
                ui.painter()
                    .circle_filled(radio_center, 4.2, palette.primary);
            }
            let suffix = if mode == ThemeMode::System {
                format!("  ({})", system.theme_label)
            } else {
                String::new()
            };
            ui.painter().text(
                Pos2::new(rect.left() + 40.0, center_y),
                Align2::LEFT_CENTER,
                format!("{label}{suffix}"),
                FontId::proportional(14.5),
                if selected {
                    palette.primary
                } else {
                    palette.text
                },
            );
            if response.clicked() && !selected {
                actions.push(SettingsAction::SetTheme(mode));
            }
            ui.add_space(4.0);
        }
    });
    section_gap(ui);

    section_label(ui, palette, t("Microphone button"));
    card(ui, palette, |ui| {
        let mut show = config.mic_visible;
        let can_hide = system.overlay_available && (system.tray_available || !system.continuous_on);
        let checkbox = ui.add_enabled(
            can_hide,
            egui::Checkbox::new(&mut show, t("Show floating microphone")),
        );
        if checkbox.changed() {
            actions.push(SettingsAction::SetMicVisible(show));
        }
        if !system.overlay_available {
            ui.label(
                muted(t(
                    "This desktop cannot provide a non-focus floating microphone host.",
                ))
                .color(palette.text_muted),
            );
        } else if !system.tray_available && system.continuous_on {
            ui.label(
                muted(t("A tray icon or the floating microphone must stay visible while listening continuously."))
                    .color(palette.text_muted),
            );
        }
        ui.add_space(8.0);
        row_ui(ui, |ui| {
            ui.label(t("Size"));
            let mut size = config.mic_size;
            for option in [MicSize::Small, MicSize::Medium, MicSize::Large] {
                let label = tf(
                    "{size}  {px}",
                    &[
                        ("size", option.label()),
                        ("px", &format!("{}", option.logical_px() as u32)),
                    ],
                );
                if ui.radio_value(&mut size, option, label).changed() {
                    actions.push(SettingsAction::SetMicSize(size));
                }
            }
        });
        ui.add_space(4.0);
        row_ui(ui, |ui| {
            let mut opacity = config.mic_opacity;
            let response = ui.add(
                egui::Slider::new(&mut opacity, 0.3..=1.0)
                    .show_value(false)
                    .custom_formatter(|value, _| format!("{:.0}%", value * 100.0)),
            );
            if response.changed() {
                actions.push(SettingsAction::SetMicOpacity(opacity));
            }
            ui.label(tf(
                "Opacity  {percent}%",
                &[("percent", &format!("{:.0}", config.mic_opacity * 100.0))],
            ));
        });
        ui.add_space(4.0);
        let mut live_text = config.live_text;
        if ui
            .checkbox(&mut live_text, t("Show live text bubble"))
            .changed()
        {
            actions.push(SettingsAction::SetLiveText(live_text));
        }
        ui.add_space(4.0);
        row_ui(ui, |ui| {
            let position = match &config.mic_position {
                Some(saved) => tf(
                    "Custom position on {display}",
                    &[("display", &saved.display)],
                ),
                None => t("Bottom-right of primary display").to_string(),
            };
            ui.label(tf("Position: {position}", &[("position", &position)]));
            if ui
                .add_enabled(
                    config.mic_position.is_some(),
                    egui::Button::new(t("Reset position")),
                )
                .clicked()
            {
                actions.push(SettingsAction::ResetMicPosition);
            }
        });
    });
    section_gap(ui);

    section_label(ui, palette, t("Preview"));
    card(ui, palette, |ui| {
        row_ui(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 24.0;
            for state in MicState::ALL {
                if state == MicState::Processing {
                    continue;
                }
                ui.vertical(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(64.0, 68.0), Sense::hover());
                    let center = Pos2::new(rect.center().x, rect.top() + 28.0);
                    let painter = ui.painter();
                    let color = state.color(palette);
                    if state == MicState::Listening {
                        painter.circle_stroke(
                            center,
                            22.0,
                            Stroke::new(2.0, with_alpha(color, 0.4)),
                        );
                    }
                    if state == MicState::Idle {
                        painter.circle_filled(center, 20.0, palette.surface_raised);
                        painter.circle_stroke(center, 20.0, Stroke::new(2.0, color));
                    } else {
                        painter.circle_filled(center, 20.0, color);
                    }
                    paint_glyph(painter, state, center, 40.0, palette.glyph_on(state), 0.35);
                    painter.text(
                        Pos2::new(rect.center().x, rect.top() + 60.0),
                        Align2::CENTER_CENTER,
                        state.label(),
                        FontId::proportional(12.0),
                        palette.text_muted,
                    );
                });
            }
        });
    });
}
