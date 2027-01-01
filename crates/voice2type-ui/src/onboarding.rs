use egui::{Align, Context, CornerRadius, Layout, RichText, ScrollArea, Stroke, Vec2};
use voice2type_core::catalog;
use voice2type_core::config::TalkBehavior;
use voice2type_core::shortcut::Shortcut;

use crate::settings::status_text;
use crate::shortcut_input::{ChordInput, capture_chord};
use crate::theme::{Palette, apply_palette, heading, muted, section_title};
use crate::view::{DownloadRowStatus, LanguageRowSnapshot, OnboardingSnapshot};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnboardingStep {
    Language,
    ShortcutAndMicrophone,
    Startup,
}

impl OnboardingStep {
    pub const fn number(self) -> u8 {
        match self {
            Self::Language => 1,
            Self::ShortcutAndMicrophone => 2,
            Self::Startup => 3,
        }
    }
}

#[derive(Clone, Debug)]
pub struct OnboardingUi {
    pub step: OnboardingStep,
    pub selecting_languages: bool,
    pub selected_packs: Vec<String>,
    pub search: String,
    pub recording_talk: bool,
    pub recorder_hint: String,
    pub testing_microphone: bool,
}

impl Default for OnboardingUi {
    fn default() -> Self {
        Self {
            step: OnboardingStep::Language,
            selecting_languages: true,
            selected_packs: Vec::new(),
            search: String::new(),
            recording_talk: false,
            recorder_hint: "Press the keys...".to_string(),
            testing_microphone: false,
        }
    }
}

impl OnboardingUi {
    pub fn start_recording_talk(&mut self) {
        self.recording_talk = true;
        self.recorder_hint = "Press the keys...".to_string();
    }

    pub fn cancel_recording_talk(&mut self) {
        self.recording_talk = false;
        self.recorder_hint = "Press the keys...".to_string();
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum OnboardingAction {
    InstallPacks(Vec<String>),
    CancelDownload(String),
    ResumeDownload(String),
    SkipLanguages,
    ContinueAfterInstall,
    RecordTalkShortcut(Shortcut),
    SetTalkBehavior(TalkBehavior),
    SetMicrophone(String),
    TestMicrophone(bool),
    SetAutostart(bool),
    SetResumeContinuous(bool),
    Finish {
        autostart: bool,
        resume_continuous: bool,
    },
}

pub fn onboarding_ui(
    root_ui: &mut egui::Ui,
    ui_state: &mut OnboardingUi,
    snapshot: &OnboardingSnapshot,
) -> Vec<OnboardingAction> {
    let ctx = root_ui.ctx().clone();
    apply_palette(&ctx);
    let palette = Palette::for_mode(ctx.theme() == egui::Theme::Dark);
    let mut actions: Vec<OnboardingAction> = Vec::new();
    if ui_state.testing_microphone && snapshot.mic_level_db.is_some() {
        ctx.request_repaint_after(std::time::Duration::from_millis(60));
    }
    handle_talk_recorder(&ctx, ui_state, snapshot, &mut actions);

    let frame = egui::Frame::new()
        .fill(palette.surface)
        .inner_margin(egui::Margin::same(20));
    egui::CentralPanel::default()
        .frame(frame)
        .show(root_ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(heading("Voice2Type setup"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        muted(&format!("Step {}/3", ui_state.step.number()))
                            .color(palette.text_muted),
                    );
                });
            });
            ui.add_space(10.0);
            match ui_state.step {
                OnboardingStep::Language => {
                    language_step(ui, ui_state, snapshot, &palette, &mut actions)
                }
                OnboardingStep::ShortcutAndMicrophone => {
                    shortcut_step(ui, ui_state, snapshot, &palette, &mut actions)
                }
                OnboardingStep::Startup => {
                    startup_step(ui, ui_state, snapshot, &palette, &mut actions)
                }
            }
        });
    actions
}

fn handle_talk_recorder(
    ctx: &Context,
    ui_state: &mut OnboardingUi,
    snapshot: &OnboardingSnapshot,
    actions: &mut Vec<OnboardingAction>,
) {
    if !ui_state.recording_talk {
        return;
    }
    match capture_chord(ctx, snapshot.platform) {
        ChordInput::Cancel => ui_state.cancel_recording_talk(),
        ChordInput::Incomplete { display } => ui_state.recorder_hint = display,
        ChordInput::Complete(candidate) => {
            ui_state.cancel_recording_talk();
            actions.push(OnboardingAction::RecordTalkShortcut(candidate));
        }
    }
}

fn language_step(
    ui: &mut egui::Ui,
    ui_state: &mut OnboardingUi,
    snapshot: &OnboardingSnapshot,
    palette: &Palette,
    actions: &mut Vec<OnboardingAction>,
) {
    if ui_state.selecting_languages {
        ui.label(section_title("Choose language packs").color(palette.text));
        ui.label(
            muted("Pick one or more. One pack can cover several languages.")
                .color(palette.text_muted),
        );
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label("Search packs");
            ui.add(
                egui::TextEdit::singleline(&mut ui_state.search)
                    .desired_width(280.0)
                    .hint_text("Language or file name"),
            );
        });
        ui.add_space(4.0);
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
        ScrollArea::vertical()
            .id_salt("onboarding-language-scroll")
            .max_height(250.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for row in &rows {
                    let selectable = matches!(
                        row.status,
                        DownloadRowStatus::NotInstalled | DownloadRowStatus::Error { .. }
                    ) && !row.is_local;
                    let installed = row.status.is_installed();
                    let mut checked = ui_state.selected_packs.contains(&row.pack_id) || installed;
                    let frame = egui::Frame::new()
                        .fill(palette.surface_raised)
                        .stroke(Stroke::new(1.0, palette.border))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(egui::Margin::same(10));
                    frame.show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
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
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(&row.coverage_label).strong().size(13.5),
                                    );
                                    ui.label(
                                        muted(&catalog::format_size(row.compressed_size))
                                            .color(palette.text_muted),
                                    );
                                });
                                ui.label(muted(&row.coverage_note).color(palette.text_muted));
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if installed {
                                    ui.label(
                                        RichText::new("Installed")
                                            .size(12.5)
                                            .color(palette.success),
                                    );
                                } else if matches!(row.status, DownloadRowStatus::Error { .. }) {
                                    ui.label(
                                        RichText::new("Download failed")
                                            .size(12.5)
                                            .color(palette.danger),
                                    );
                                }
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        ui.add_space(4.0);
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
        ui.label(
            muted(&format!(
                "{} pack{} selected - {}",
                selected_ids.len(),
                if selected_ids.len() == 1 { "" } else { "s" },
                catalog::format_size(selected_bytes)
            ))
            .color(palette.text_muted),
        );
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.button("Skip for now").clicked() {
                actions.push(OnboardingAction::SkipLanguages);
            }
            let can_install = !selected_ids.is_empty();
            if ui
                .add_enabled(
                    can_install,
                    egui::Button::new("Install and continue").fill(palette.accent),
                )
                .clicked()
            {
                actions.push(OnboardingAction::InstallPacks(selected_ids.clone()));
                ui_state.selecting_languages = false;
            }
        });
        if snapshot.installed_ids.is_empty() && snapshot.rows.is_empty() {
            ui.add_space(6.0);
            ui.label(
                RichText::new("The model catalog is unavailable in this build.")
                    .size(12.5)
                    .color(palette.danger),
            );
        }
    } else {
        ui.label(section_title("Installing language packs").color(palette.text));
        ui.label(
            muted("You can continue once at least one pack is installed. Downloads can also finish in Settings.")
                .color(palette.text_muted),
        );
        ui.add_space(6.0);
        let active_rows: Vec<LanguageRowSnapshot> = snapshot
            .rows
            .iter()
            .filter(|row| {
                row.status.is_active()
                    || row.status.is_installed()
                    || ui_state.selected_packs.contains(&row.pack_id)
            })
            .cloned()
            .collect();
        let mut temp_actions: Vec<crate::settings::SettingsAction> = Vec::new();
        ScrollArea::vertical()
            .id_salt("onboarding-download-scroll")
            .max_height(260.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for row in &active_rows {
                    let frame = egui::Frame::new()
                        .fill(palette.surface_raised)
                        .stroke(Stroke::new(1.0, palette.border))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(egui::Margin::same(10));
                    frame.show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&row.coverage_label).strong().size(13.5));
                                ui.label(muted(&row.file_name).color(palette.text_muted));
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                status_text(ui, palette, &row.status, row, &mut temp_actions);
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        for action in temp_actions {
            match action {
                crate::settings::SettingsAction::CancelDownload(id) => {
                    actions.push(OnboardingAction::CancelDownload(id));
                }
                crate::settings::SettingsAction::ResumeDownload(id) => {
                    actions.push(OnboardingAction::ResumeDownload(id));
                }
                crate::settings::SettingsAction::InstallPacks(ids) => {
                    actions.push(OnboardingAction::InstallPacks(ids));
                }
                _ => {}
            }
        }
        ui.add_space(6.0);
        let installed_count = snapshot.installed_ids.len();
        ui.horizontal(|ui| {
            if ui.button("Back").clicked() {
                ui_state.selecting_languages = true;
            }
            if installed_count == 0 && ui.button("Skip for now").clicked() {
                actions.push(OnboardingAction::SkipLanguages);
            }
            if ui
                .add_enabled(
                    installed_count > 0,
                    egui::Button::new("Continue").fill(palette.accent),
                )
                .clicked()
            {
                actions.push(OnboardingAction::ContinueAfterInstall);
                ui_state.step = OnboardingStep::ShortcutAndMicrophone;
            }
            if installed_count == 0 {
                ui.label(
                    muted("Waiting for at least one pack to finish installing...")
                        .color(palette.text_muted),
                );
            }
        });
    }
}

fn shortcut_step(
    ui: &mut egui::Ui,
    ui_state: &mut OnboardingUi,
    snapshot: &OnboardingSnapshot,
    palette: &Palette,
    actions: &mut Vec<OnboardingAction>,
) {
    ui.label(section_title("Shortcut and microphone").color(palette.text));
    ui.add_space(8.0);
    let binding = crate::view::binding_from_config_field(
        &snapshot.config,
        "talk_shortcut",
        snapshot.platform,
    );
    ui.horizontal(|ui| {
        ui.add_sized([150.0, 28.0], egui::Label::new("Talk shortcut"));
        let text = if ui_state.recording_talk {
            ui_state.recorder_hint.clone()
        } else {
            voice2type_core::shortcut::render_binding(binding, snapshot.platform)
        };
        let button = egui::Button::new(RichText::new(text).size(13.5).color(
            if ui_state.recording_talk {
                palette.accent
            } else {
                palette.text
            },
        ))
        .min_size(Vec2::new(220.0, 28.0));
        if ui.add(button).clicked() {
            ui_state.start_recording_talk();
        }
    });
    if ui_state.recording_talk {
        ui.label(muted("Press the keys... Escape cancels.").color(palette.text_muted));
    }
    if let Some(conflict) = &snapshot.talk_conflict {
        ui.label(RichText::new(conflict).size(12.5).color(palette.danger));
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.add_sized([150.0, 24.0], egui::Label::new("Talk behavior"));
        let mut behavior = snapshot.config.talk_behavior;
        if ui
            .radio_value(&mut behavior, TalkBehavior::PushToTalk, "Hold to talk")
            .changed()
        {
            actions.push(OnboardingAction::SetTalkBehavior(behavior));
        }
        if ui
            .radio_value(&mut behavior, TalkBehavior::Toggle, "Tap to start/stop")
            .changed()
        {
            actions.push(OnboardingAction::SetTalkBehavior(behavior));
        }
    });
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.add_sized([150.0, 28.0], egui::Label::new("Microphone"));
        let selected_label = snapshot
            .mic_devices
            .iter()
            .find(|device| device.id == snapshot.config.microphone)
            .map(|device| device.label.clone())
            .unwrap_or_else(|| "System default".to_string());
        let mut chosen = snapshot.config.microphone.clone();
        egui::ComboBox::from_id_salt("onboarding-microphone")
            .width(260.0)
            .selected_text(selected_label)
            .show_ui(ui, |ui| {
                for device in &snapshot.mic_devices {
                    if ui
                        .selectable_value(&mut chosen, device.id.clone(), &device.label)
                        .changed()
                    {
                        actions.push(OnboardingAction::SetMicrophone(chosen.clone()));
                    }
                }
            });
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add_sized([150.0, 28.0], egui::Label::new("Level"));
        let db = snapshot.mic_level_db.unwrap_or(-60.0);
        let fraction = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
        ui.add(
            egui::ProgressBar::new(fraction)
                .desired_width(240.0)
                .text(format!("{db:.0} dB")),
        );
        let testing = ui_state.testing_microphone;
        if ui.button(if testing { "Stop" } else { "Test" }).clicked() {
            ui_state.testing_microphone = !testing;
            actions.push(OnboardingAction::TestMicrophone(
                ui_state.testing_microphone,
            ));
        }
    });
    ui.label(
        muted("Microphone access is requested only when you test or use it.")
            .color(palette.text_muted),
    );
    ui.add_space(16.0);
    ui.separator();
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.button("Back").clicked() {
            ui_state.step = OnboardingStep::Language;
        }
        if ui
            .add(egui::Button::new("Continue").fill(palette.accent))
            .clicked()
        {
            ui_state.cancel_recording_talk();
            ui_state.step = OnboardingStep::Startup;
        }
    });
    ui.add_space(4.0);
    ui.label(muted("You can change both later in Settings.").color(palette.text_muted));
}

fn startup_step(
    ui: &mut egui::Ui,
    ui_state: &mut OnboardingUi,
    snapshot: &OnboardingSnapshot,
    palette: &Palette,
    actions: &mut Vec<OnboardingAction>,
) {
    ui.label(section_title("Startup").color(palette.text));
    ui.add_space(10.0);
    let mut autostart = snapshot.config.autostart;
    let response = ui.add_enabled(
        snapshot.autostart_available,
        egui::Checkbox::new(&mut autostart, "Start Voice2Type when I sign in"),
    );
    if response.changed() {
        actions.push(OnboardingAction::SetAutostart(autostart));
    }
    ui.label(muted("Runs quietly in the background with a tray icon.").color(palette.text_muted));
    if let Some(note) = &snapshot.autostart_note {
        ui.label(RichText::new(note).size(12.5).color(palette.warning));
    }
    ui.add_space(10.0);
    let mut resume = snapshot.config.resume_continuous;
    if ui
        .checkbox(&mut resume, "Resume continuous listening after startup")
        .changed()
    {
        actions.push(OnboardingAction::SetResumeContinuous(resume));
    }
    ui.label(
        muted("Off: Voice2Type starts idle. Turn continuous listening on whenever you need it.")
            .color(palette.text_muted),
    );
    ui.add_space(16.0);
    ui.separator();
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.button("Back").clicked() {
            ui_state.step = OnboardingStep::ShortcutAndMicrophone;
        }
        if ui
            .add(egui::Button::new("Finish").fill(palette.accent))
            .clicked()
        {
            actions.push(OnboardingAction::Finish {
                autostart,
                resume_continuous: resume,
            });
        }
    });
}
