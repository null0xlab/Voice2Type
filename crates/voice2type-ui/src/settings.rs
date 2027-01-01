use egui::{
    Align, Color32, Context, CornerRadius, FontId, Pos2, RichText, ScrollArea, Sense, Stroke, Vec2,
};
use voice2type_core::catalog;
use voice2type_core::config::{InsertionMode, MicSize, PasteChord, TalkBehavior};
use voice2type_core::i18n::{self, t, tf};
use voice2type_core::shortcut::{Shortcut, ShortcutAction, ShortcutError, validate_candidate};

use crate::overlay::paint_glyph;
use crate::shortcut_input::{ChordInput, capture_chord};
use crate::theme::{
    MicState, Palette, apply_palette, body_layout, muted, row_ui, section_title, trailing,
    with_alpha,
};
use crate::view::{
    DownloadRowStatus, IDLE_UNLOAD_OPTIONS_MIN, LanguageRowSnapshot, PHRASE_PAUSE_OPTIONS_MS,
    SILENCE_OPTIONS_MS, SettingsSnapshot, ShortcutConflict, ShortcutRowSnapshot,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    Shortcuts,
    Languages,
    Interface,
    Appearance,
}

impl SettingsTab {
    pub const ALL: [SettingsTab; 5] = [
        SettingsTab::General,
        SettingsTab::Shortcuts,
        SettingsTab::Languages,
        SettingsTab::Interface,
        SettingsTab::Appearance,
    ];

    pub fn label(self) -> &'static str {
        t(match self {
            Self::General => "General",
            Self::Shortcuts => "Shortcuts",
            Self::Languages => "Languages",
            Self::Interface => "Interface",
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

    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(palette.surface))
        .show(root_ui, |ui| {
            let mut body = |ui: &mut egui::Ui| {
                ui.add_space(4.0);
                let rtl = i18n::ui_is_rtl();
                let tabs: Vec<SettingsTab> = if rtl {
                    SettingsTab::ALL.iter().rev().copied().collect()
                } else {
                    SettingsTab::ALL.to_vec()
                };
                ui.horizontal_wrapped(|ui| {
                    for tab in tabs {
                        let selected = ui_state.tab == tab;
                        let button = egui::Button::new(
                            RichText::new(tab.label())
                                .size(14.5)
                                .strong()
                                .color(if selected {
                                    palette.accent
                                } else {
                                    palette.text_muted
                                }),
                        )
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::NONE);
                        let response = ui.add(button);
                        if response.clicked() {
                            ui_state.tab = tab;
                        }
                        if selected {
                            let rect = response.rect;
                            let y = rect.bottom() + 4.0;
                            ui.painter().line_segment(
                                [
                                    Pos2::new(rect.left() + 8.0, y),
                                    Pos2::new(rect.right() - 8.0, y),
                                ],
                                Stroke::new(2.0, palette.accent),
                            );
                        }
                    }
                });
                ui.add_space(8.0);
                ui.separator();
                if let Some(message) = &snapshot.message {
                    ui.add_space(6.0);
                    let frame = egui::Frame::new()
                        .fill(with_alpha(palette.accent, 0.12))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(egui::Margin::same(10));
                    frame.show(ui, |ui| {
                        ui.label(RichText::new(message).size(13.0).color(palette.text));
                    });
                }
                if let Some(conflict) = display_conflict(ui_state, snapshot) {
                    ui.add_space(6.0);
                    let frame = egui::Frame::new()
                        .fill(with_alpha(palette.danger, 0.12))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(egui::Margin::same(10));
                    frame.show(ui, |ui| {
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
                }
                ui.add_space(4.0);
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| match ui_state.tab {
                        SettingsTab::General => {
                            general_tab(ui, ui_state, snapshot, &palette, &mut actions)
                        }
                        SettingsTab::Shortcuts => {
                            shortcuts_tab(ui, ui_state, snapshot, &palette, &mut actions)
                        }
                        SettingsTab::Languages => {
                            languages_tab(ui, ui_state, snapshot, &palette, &mut actions)
                        }
                        SettingsTab::Interface => {
                            interface_tab(ui, ui_state, snapshot, &palette, &mut actions)
                        }
                        SettingsTab::Appearance => {
                            appearance_tab(ui, snapshot, &palette, &mut actions)
                        }
                    });
                ui.add_space(8.0);
            };
            body_layout(ui, &mut body);
        });
    actions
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

fn section_frame(
    ui: &mut egui::Ui,
    palette: &Palette,
    title: &str,
    content: impl FnOnce(&mut egui::Ui),
) {
    ui.add_space(8.0);
    ui.label(section_title(title).color(palette.text));
    ui.add_space(4.0);
    let frame = egui::Frame::new()
        .fill(palette.surface_raised)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::same(14));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        content(ui);
    });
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

    section_frame(ui, palette, t("Startup"), |ui| {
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
        ui.add_space(4.0);
        let mut resume = config.resume_continuous;
        if ui
            .checkbox(&mut resume, t("Resume continuous listening after startup"))
            .changed()
        {
            actions.push(SettingsAction::SetResumeContinuous(resume));
        }
        ui.label(
            muted(t(
                "Starts continuous listening 2 s after launch if a model is ready.",
            ))
            .color(palette.text_muted),
        );
    });

    section_frame(ui, palette, t("Continuous listening"), |ui| {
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
        row_ui(ui, |ui| {
            ui.label(tf("State: {state}", &[("state", &system.continuous_label)]));
            ui.separator();
            ui.label(tf(
                "Pause/Resume shortcut: {shortcut}",
                &[(
                    "shortcut",
                    &snapshot.rendered_shortcut(ShortcutAction::PauseResume),
                )],
            ));
        });
        if !snapshot.active_language_installed {
            ui.add_space(4.0);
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

    section_frame(ui, palette, t("Microphone"), |ui| {
        row_ui(ui, |ui| {
            ui.label(t("Microphone"));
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
        if ui_state.testing_microphone {
            let db = system.mic_level_db.unwrap_or(-60.0);
            let fraction = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
            row_ui(ui, |ui| {
                ui.label(t("Level"));
                ui.add(
                    egui::ProgressBar::new(fraction)
                        .desired_width(260.0)
                        .text(format!("{db:.0} dB")),
                );
            });
        }
        ui.add_space(4.0);
        row_ui(ui, |ui| {
            let mut auto_stop = config.auto_stop;
            if ui
                .checkbox(&mut auto_stop, t("Auto-stop after silence"))
                .changed()
            {
                actions.push(SettingsAction::SetAutoStop(auto_stop));
            }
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
        });
        if !SILENCE_OPTIONS_MS.contains(&config.silence_ms) {
            ui.label(
                muted(t(
                    "The configured silence timeout is outside the preset list.",
                ))
                .color(palette.text_muted),
            );
        }
        row_ui(ui, |ui| {
            ui.label(t("Continuous phrase pause"));
            let mut pause = config.phrase_pause_ms;
            let label = format!("{:.1} s", config.phrase_pause_ms as f32 / 1000.0);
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
        let mut space = snapshot.space_between_phrases;
        if ui
            .checkbox(&mut space, t("Space between phrases in continuous mode"))
            .changed()
        {
            actions.push(SettingsAction::SetSpaceBetweenPhrases(space));
        }
    });

    section_frame(ui, palette, t("Model and insertion"), |ui| {
        row_ui(ui, |ui| {
            ui.label(t("Idle unload"));
            let mut idle = config.idle_unload_minutes;
            let label = idle_unload_label(config.idle_unload_minutes);
            egui::ComboBox::from_id_salt("settings-idle-unload")
                .width(140.0)
                .selected_text(label)
                .show_ui(ui, |ui| {
                    for option in IDLE_UNLOAD_OPTIONS_MIN {
                        let text = idle_unload_label(option);
                        if ui.selectable_value(&mut idle, option, text).changed() {
                            actions.push(SettingsAction::SetIdleUnloadMinutes(idle));
                        }
                    }
                });
            ui.add_space(12.0);
            ui.label(t("Insertion"));
            let mut mode = config.insertion_mode;
            let mode_label = insertion_label(mode);
            egui::ComboBox::from_id_salt("settings-insertion-mode")
                .width(110.0)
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
            ui.add_space(12.0);
            ui.label(t("Terminal paste"));
            let mut chord = config.paste_chord;
            egui::ComboBox::from_id_salt("settings-paste-chord")
                .width(120.0)
                .selected_text(paste_chord_label(chord))
                .show_ui(ui, |ui| {
                    for option in [PasteChord::Auto, PasteChord::CtrlV, PasteChord::CtrlShiftV] {
                        if ui
                            .selectable_value(&mut chord, option, paste_chord_label(option))
                            .changed()
                        {
                            actions.push(SettingsAction::SetPasteChord(chord));
                        }
                    }
                });
        });
    });

    section_frame(ui, palette, t("System"), |ui| {
        egui::Grid::new("settings-system-grid")
            .num_columns(2)
            .spacing([18.0, 6.0])
            .show(ui, |ui| {
                ui.label(t("Microphone"));
                ui.label(&system.microphone).on_hover_text(t(
                    "Whether an input device could be opened when last checked. Changes are detected when a stream opens.",
                ));
                ui.end_row();
                ui.label(t("Accessibility"));
                ui.label(&system.accessibility).on_hover_text(t(
                    "Used to detect editable fields and password fields. Unknown targets are allowed; password fields are never typed into.",
                ));
                ui.end_row();
                ui.label(t("Model"));
                ui.label(&system.model).on_hover_text(t(
                    "Whether the active language has an installed, verified model pack.",
                ));
                ui.end_row();
                ui.label(t("Password-field pause"));
                ui.label(&system.password_pause).on_hover_text(t(
                    "Positive password-field detection auto-pauses continuous listening. Timeouts and unsupported apps are not a positive signal.",
                ));
                ui.end_row();
            });
    });
    ui.add_space(12.0);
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
    ui.add_space(8.0);
    let header = [t("Action"), t("Shortcut"), t("On"), t("Mode")];
    row_ui(ui, |ui| {
        ui.add_sized(
            [250.0, 20.0],
            egui::Label::new(RichText::new(header[0]).strong().size(12.5)).halign(Align::LEFT),
        );
        ui.add_sized(
            [220.0, 20.0],
            egui::Label::new(RichText::new(header[1]).strong().size(12.5)).halign(Align::LEFT),
        );
        ui.add_sized(
            [40.0, 20.0],
            egui::Label::new(RichText::new(header[2]).strong().size(12.5)).halign(Align::LEFT),
        );
        ui.label(RichText::new(header[3]).strong().size(12.5));
    });
    ui.separator();
    let rows: Vec<ShortcutRowSnapshot> = snapshot.shortcuts.clone();
    for row in &rows {
        let recording = ui_state.recording == Some(row.action_kind);
        ui.add_space(4.0);
        row_ui(ui, |ui| {
            ui.add_sized(
                [250.0, 28.0],
                egui::Label::new(RichText::new(row.action_kind.label()).size(13.5))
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
                .min_size(Vec2::new(200.0, 28.0));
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
            if row.action_kind == ShortcutAction::Talk {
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
            }
        });
        if recording {
            row_ui(ui, |ui| {
                ui.label(
                    muted(t(
                        "Press the keys... Escape cancels. Modifier-only input is ignored.",
                    ))
                    .color(palette.text_muted),
                );
            });
        }
        if !row.active
            && let Some(suggested) = suggestion_text(row, snapshot.platform)
        {
            ui.label(
                muted(&tf("Suggested: {suggested}", &[("suggested", &suggested)]))
                    .color(palette.text_muted),
            );
        }
        ui.add_space(4.0);
        ui.separator();
    }
    ui.add_space(6.0);
    row_ui(ui, |ui| {
        let reset = ui.add_enabled(
            !snapshot.default_shortcuts,
            egui::Button::new(t("Reset all to defaults")),
        );
        if reset.clicked() {
            actions.push(SettingsAction::ResetShortcuts);
        }
    });
    ui.add_space(6.0);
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

pub(crate) fn status_text(
    ui: &mut egui::Ui,
    palette: &Palette,
    status: &DownloadRowStatus,
    row: &LanguageRowSnapshot,
    actions: &mut Vec<SettingsAction>,
) {
    match status {
        DownloadRowStatus::NotInstalled => {
            ui.label(muted(t("Not installed")).color(palette.text_muted));
            if ui.button(t("Install")).clicked() {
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
            let percent = format!("{}", (fraction * 100.0).round());
            let done = format!("{:.1}", *downloaded as f64 / 1_048_576.0);
            let total_text = format!("{:.1}", *total as f64 / 1_048_576.0);
            ui.label(tf(
                "{percent}%  {done} / {total} MB",
                &[
                    ("percent", &percent),
                    ("done", &done),
                    ("total", &total_text),
                ],
            ));
            ui.add(egui::ProgressBar::new(fraction).desired_width(160.0));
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
        }
        DownloadRowStatus::Verifying => {
            ui.label(muted(t("Verifying checksum...")).color(palette.text_muted));
        }
        DownloadRowStatus::Installing => {
            ui.label(muted(t("Installing...")).color(palette.text_muted));
        }
        DownloadRowStatus::Installed { verified } => {
            let label = if *verified {
                t("Installed").to_string()
            } else {
                t("Installed - Local - unverified").to_string()
            };
            ui.label(RichText::new(label).size(12.5).color(palette.success));
            if ui.button(t("Remove")).clicked() {
                actions.push(SettingsAction::RemovePack(row.pack_id.clone()));
            }
        }
        DownloadRowStatus::Error { message } => {
            ui.label(RichText::new(message).size(12.5).color(palette.danger));
            row_ui(ui, |ui| {
                if ui.button(t("Retry")).clicked() {
                    actions.push(SettingsAction::InstallPacks(vec![row.pack_id.clone()]));
                }
                if !row.is_local && ui.button(t("Remove")).clicked() {
                    actions.push(SettingsAction::RemovePack(row.pack_id.clone()));
                }
            });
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
    ui.add_space(8.0);
    row_ui(ui, |ui| {
        ui.label(RichText::new(t("Active language:")).strong());
        let selected_label = snapshot
            .installed_languages
            .iter()
            .find(|language| language.active)
            .map(|language| language.label.clone())
            .unwrap_or_else(|| t("None - install a pack").to_string());
        let mut chosen = snapshot.config.active_language.clone();
        egui::ComboBox::from_id_salt("settings-active-language")
            .width(240.0)
            .selected_text(selected_label)
            .show_ui(ui, |ui| {
                if snapshot.installed_languages.is_empty() {
                    ui.label(muted(t("No languages installed yet.")).color(palette.text_muted));
                }
                for language in &snapshot.installed_languages {
                    let text = format!("{}  ({})", language.label, language.provider);
                    if ui
                        .selectable_value(&mut chosen, language.code.clone(), text)
                        .changed()
                    {
                        actions.push(SettingsAction::SetActiveLanguage(chosen.clone()));
                    }
                }
            });
        if !snapshot.active_language_installed {
            ui.label(
                RichText::new(t("The active language has no installed pack."))
                    .size(12.5)
                    .color(palette.warning),
            );
        } else if let Some(provider) = &snapshot.active_language_provider {
            ui.label(
                muted(&tf("provided by {provider}", &[("provider", provider)]))
                    .color(palette.text_muted),
            );
        }
    });
    ui.add_space(4.0);
    row_ui(ui, |ui| {
        ui.label(t("Search packs"));
        ui.add(
            egui::TextEdit::singleline(&mut ui_state.search)
                .desired_width(300.0)
                .hint_text(t("Language or file name")),
        );
        if ui.button(t("Import file...")).clicked() {
            actions.push(SettingsAction::ImportPack);
        }
    });
    ui.add_space(6.0);
    let query = ui_state.search.trim().to_ascii_lowercase();
    let rows: Vec<LanguageRowSnapshot> = snapshot
        .rows
        .iter()
        .filter(|row| {
            query.is_empty()
                || row.file_name.to_ascii_lowercase().contains(&query)
                || row.coverage_label.to_ascii_lowercase().contains(&query)
                || row.pack_id.to_ascii_lowercase().contains(&query)
                || row
                    .languages
                    .iter()
                    .any(|code| code.to_ascii_lowercase().contains(&query))
        })
        .cloned()
        .collect();
    if rows.is_empty() {
        ui.add_space(10.0);
        ui.label(muted(t("No packs match")).color(palette.text_muted));
    }
    ScrollArea::vertical()
        .id_salt("settings-languages-scroll")
        .max_height(380.0)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for row in &rows {
                let selectable = matches!(
                    row.status,
                    DownloadRowStatus::NotInstalled | DownloadRowStatus::Error { .. }
                ) && !row.is_local;
                let mut checked = ui_state.selected_packs.contains(&row.pack_id);
                let frame = egui::Frame::new()
                    .fill(palette.surface_raised)
                    .stroke(Stroke::new(1.0, palette.border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(10));
                frame.show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    row_ui(ui, |ui| {
                        ui.add_enabled_ui(selectable, |ui| {
                            if ui.checkbox(&mut checked, "").changed() {
                                if checked {
                                    ui_state.selected_packs.push(row.pack_id.clone());
                                } else {
                                    ui_state.selected_packs.retain(|id| id != &row.pack_id);
                                }
                            }
                        });
                        ui.vertical(|ui| {
                            ui.set_min_width(360.0);
                            row_ui(ui, |ui| {
                                ui.label(RichText::new(&row.file_name).strong().size(13.5));
                                ui.label(
                                    muted(&catalog::format_size(row.compressed_size))
                                        .color(palette.text_muted),
                                );
                            });
                            ui.label(RichText::new(&row.coverage_label).size(13.0));
                            ui.label(muted(&row.coverage_note).color(palette.text_muted));
                        });
                        trailing(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.set_min_width(210.0);
                                status_text(ui, palette, &row.status, row, actions);
                            });
                        });
                    });
                });
                ui.add_space(6.0);
            }
        });
    ui.separator();
    let selected_ids: Vec<String> = ui_state
        .selected_packs
        .iter()
        .filter(|id| {
            snapshot.rows.iter().any(|row| {
                &row.pack_id == *id
                    && matches!(
                        row.status,
                        DownloadRowStatus::NotInstalled | DownloadRowStatus::Error { .. }
                    )
            })
        })
        .cloned()
        .collect();
    let selected_bytes: u64 = snapshot
        .rows
        .iter()
        .filter(|row| selected_ids.contains(&row.pack_id))
        .map(|row| row.compressed_size)
        .sum();
    row_ui(ui, |ui| {
        let count = selected_ids.len().to_string();
        let plural = if selected_ids.len() == 1 { "" } else { "s" };
        let size = catalog::format_size(selected_bytes);
        ui.label(tf(
            "{count} pack{plural} selected - {size}",
            &[("count", &count), ("plural", plural), ("size", &size)],
        ));
        let install_label = tf("Install selected ({count})", &[("count", &count)]);
        if ui
            .add_enabled(!selected_ids.is_empty(), egui::Button::new(install_label))
            .clicked()
        {
            actions.push(SettingsAction::InstallPacks(selected_ids.clone()));
            ui_state.selected_packs.clear();
        }
        if ui
            .add_enabled(
                snapshot.partials_exist,
                egui::Button::new(t("Clear partials")),
            )
            .clicked()
        {
            actions.push(SettingsAction::ClearPartials);
        }
    });
    ui.add_space(10.0);
}

fn appearance_tab(
    ui: &mut egui::Ui,
    snapshot: &SettingsSnapshot,
    palette: &Palette,
    actions: &mut Vec<SettingsAction>,
) {
    let config = &snapshot.config;
    let system = &snapshot.system;
    section_frame(ui, palette, t("Microphone button"), |ui| {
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
        ui.add_space(4.0);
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
        let mut live_text = config.live_text;
        if ui
            .checkbox(&mut live_text, t("Show live text bubble"))
            .changed()
        {
            actions.push(SettingsAction::SetLiveText(live_text));
        }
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

    section_frame(ui, palette, t("Theme"), |ui| {
        ui.label(tf(
            "Follow system (currently {mode}) - changes automatically with the OS",
            &[("mode", &system.theme_label)],
        ));
    });

    section_frame(ui, palette, t("Preview"), |ui| {
        row_ui(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 22.0;
            for state in MicState::ALL {
                ui.vertical(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(64.0, 68.0), Sense::hover());
                    let center = Pos2::new(rect.center().x, rect.top() + 30.0);
                    let painter = ui.painter();
                    let color = state.color(palette);
                    if state == MicState::Listening {
                        painter.circle_stroke(
                            center,
                            23.5,
                            Stroke::new(2.0, with_alpha(color, 0.4)),
                        );
                    }
                    painter.circle_filled(center, 20.0, color);
                    paint_glyph(painter, state, center, 40.0, palette.glyph, 0.35);
                    painter.text(
                        Pos2::new(rect.center().x, rect.top() + 60.0),
                        egui::Align2::CENTER_CENTER,
                        state.label(),
                        FontId::proportional(12.0),
                        palette.text_muted,
                    );
                });
            }
        });
    });
}

fn interface_tab(
    ui: &mut egui::Ui,
    ui_state: &mut SettingsUi,
    snapshot: &SettingsSnapshot,
    palette: &Palette,
    actions: &mut Vec<SettingsAction>,
) {
    ui.add_space(10.0);
    ui.label(
        RichText::new(t("Interface language"))
            .size(16.0)
            .strong()
            .color(palette.text),
    );
    ui.add_space(2.0);
    ui.label(
        muted(t("Choose the language used by the Voice2Type interface. Speech recognition languages are selected separately in the Languages tab."))
            .color(palette.text_muted),
    );
    ui.add_space(8.0);
    let current = i18n::language_by_code(&snapshot.config.interface_language)
        .or_else(|| i18n::language_by_code("en"));
    if let Some(language) = current {
        ui.label(
            RichText::new(format!(
                "{} - {}",
                language.native_name, language.english_name
            ))
            .size(14.0)
            .strong()
            .color(palette.primary),
        );
    }
    ui.add_space(6.0);
    ui.add(
        egui::TextEdit::singleline(&mut ui_state.interface_search)
            .desired_width(f32::INFINITY)
            .hint_text(t("Search by name or code")),
    );
    ui.add_space(4.0);
    ui.label(
        muted(t("Interface translations are machine translated. Interface language changes immediately without restarting the app."))
            .color(palette.text_muted),
    );
    ui.add_space(6.0);
    let matches = i18n::search_languages(&ui_state.interface_search);
    if matches.is_empty() {
        ui.label(muted(t("No languages match")).color(palette.text_muted));
        return;
    }
    ScrollArea::vertical()
        .id_salt("settings-interface-scroll")
        .max_height(370.0)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for language in matches {
                let selected = snapshot.config.interface_language == language.code;
                let label = format!("{}  ({})", language.native_name, language.english_name);
                let response = ui.selectable_label(selected, RichText::new(label).size(14.0));
                if response.clicked() && !selected {
                    actions.push(SettingsAction::SetInterfaceLanguage(
                        language.code.to_string(),
                    ));
                }
            }
        });
}
