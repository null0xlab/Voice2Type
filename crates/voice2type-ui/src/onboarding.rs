use egui::{Align, Context, CornerRadius, FontId, Pos2, RichText, ScrollArea, Sense, Stroke, Vec2};
use voice2type_core::catalog;
use voice2type_core::config::TalkBehavior;
use voice2type_core::i18n::{self, t, tf};
use voice2type_core::shortcut::Shortcut;

use crate::icons::brand_logo_texture;
use crate::settings::{badge, card, language_title, row_matches, status_text};
use crate::shortcut_input::{ChordInput, capture_chord};
use crate::theme::{
    Palette, apply_palette, body_layout, muted, page_title, primary_button, row_ui, trailing,
};
use crate::view::{DownloadRowStatus, LanguageRowSnapshot, OnboardingSnapshot};

const PAGE_PADDING: f32 = 32.0;
const PACK_ROW_HEIGHT: f32 = 56.0;
const INTERFACE_ROW_HEIGHT: f32 = 38.0;
const FOOTER_SPACE: f32 = 86.0;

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
    pub interface_search: String,
    pub interface_picker_open: bool,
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
            interface_search: String::new(),
            interface_picker_open: false,
            recording_talk: false,
            recorder_hint: t("Press the keys...").to_string(),
            testing_microphone: false,
        }
    }
}

impl OnboardingUi {
    pub fn start_recording_talk(&mut self) {
        self.recording_talk = true;
        self.recorder_hint = t("Press the keys...").to_string();
    }

    pub fn cancel_recording_talk(&mut self) {
        self.recording_talk = false;
        self.recorder_hint = t("Press the keys...").to_string();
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
    SetInterfaceLanguage(String),
    Finish { autostart: bool },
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
    if ui_state.testing_microphone
        && !snapshot.testing_microphone
        && snapshot.mic_level_db.is_none()
    {
        ui_state.testing_microphone = false;
    }
    handle_talk_recorder(&ctx, ui_state, snapshot, &mut actions);

    let frame = egui::Frame::new()
        .fill(palette.background)
        .inner_margin(egui::Margin::same(PAGE_PADDING as i8));
    egui::CentralPanel::default()
        .frame(frame)
        .show(root_ui, |ui| {
            let mut body = |ui: &mut egui::Ui| {
                header(ui, ui_state, &palette);
                ui.add_space(8.0);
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
            };
            body_layout(ui, &mut body);
        });
    actions
}

fn header(ui: &mut egui::Ui, ui_state: &OnboardingUi, palette: &Palette) {
    row_ui(ui, |ui| {
        let texture = brand_logo_texture(ui.ctx());
        ui.add(
            egui::Image::new(&texture)
                .fit_to_exact_size(Vec2::splat(32.0))
                .corner_radius(CornerRadius::same(8)),
        );
        ui.label(
            RichText::new("Voice2Type")
                .size(16.0)
                .strong()
                .color(palette.text),
        );
        ui.label(
            RichText::new(t("Setup"))
                .size(14.0)
                .color(palette.text_muted),
        );
        trailing(ui, |ui| {
            ui.label(
                muted(&tf(
                    "Step {step}/3",
                    &[("step", &ui_state.step.number().to_string())],
                ))
                .color(palette.text_muted),
            );
        });
    });
}

fn content_height(ui: &egui::Ui) -> f32 {
    (ui.available_height() - FOOTER_SPACE).max(160.0)
}

fn footer_row(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(8.0);
    row_ui(ui, add_contents);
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
        selection_view(ui, ui_state, snapshot, palette, actions);
    } else {
        install_view(ui, ui_state, snapshot, palette, actions);
    }
}

fn selection_view(
    ui: &mut egui::Ui,
    ui_state: &mut OnboardingUi,
    snapshot: &OnboardingSnapshot,
    palette: &Palette,
    actions: &mut Vec<OnboardingAction>,
) {
    ui.label(page_title(t("Choose language packs")).color(palette.text));
    ui.add_space(8.0);
    let max_height = content_height(ui);
    ScrollArea::vertical()
        .id_salt("onboarding-language-step")
        .max_height(max_height)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            interface_picker(ui, ui_state, snapshot, palette, actions);
            ui.add_space(16.0);
            ui.label(
                RichText::new(t("Languages"))
                    .size(15.0)
                    .strong()
                    .color(palette.text),
            );
            ui.add_space(4.0);
            ui.label(
                muted(t("Pick one or more speech recognition languages. One pack can cover several languages."))
                    .color(palette.text_muted),
            );
            ui.add_space(8.0);
            ui.add(
                egui::TextEdit::singleline(&mut ui_state.search)
                    .desired_width(f32::INFINITY)
                    .hint_text(t("Search languages")),
            );
            ui.add_space(8.0);
            let query = ui_state.search.trim().to_lowercase();
            let mut rows: Vec<&LanguageRowSnapshot> = snapshot
                .rows
                .iter()
                .filter(|row| row_matches(row, &query))
                .collect();
            rows.sort_by(|left, right| {
                let left_installed = left.status.is_installed();
                let right_installed = right.status.is_installed();
                right_installed
                    .cmp(&left_installed)
                    .then_with(|| {
                        language_title(left)
                            .to_lowercase()
                            .cmp(&language_title(right).to_lowercase())
                    })
            });
            card(ui, palette, |ui| {
                if rows.is_empty() {
                    ui.add_space(10.0);
                    ui.label(muted(t("No packs match")).color(palette.text_muted));
                    ui.add_space(10.0);
                    return;
                }
                let total = rows.len();
                let list_height = (total as f32 * PACK_ROW_HEIGHT).min(232.0);
                ScrollArea::vertical()
                    .id_salt("onboarding-language-list")
                    .max_height(list_height)
                    .auto_shrink([false, false])
                    .show_rows(ui, PACK_ROW_HEIGHT, total, |ui, range| {
                        for index in range {
                            pack_row(ui, palette, rows[index], ui_state);
                        }
                    });
            });
            if snapshot.installed_ids.is_empty() && snapshot.rows.is_empty() {
                ui.add_space(8.0);
                ui.label(
                    RichText::new(t("The model catalog is unavailable in this build."))
                        .size(12.5)
                        .color(palette.danger),
                );
            }
        });
    let selected_ids: Vec<String> = ui_state
        .selected_packs
        .iter()
        .filter(|id| {
            snapshot.rows.iter().any(|row| {
                &row.pack_id == *id
                    && !row.is_local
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
    let count = selected_ids.len().to_string();
    let plural = if selected_ids.len() == 1 { "" } else { "s" };
    let size = catalog::format_size(selected_bytes);
    trailing(ui, |ui| {
        if !selected_ids.is_empty() {
            ui.label(
                muted(&tf(
                    "{count} pack{plural} selected - {size}",
                    &[("count", &count), ("plural", plural), ("size", &size)],
                ))
                .color(palette.text_muted),
            );
        }
    });
    footer_row(ui, |ui| {
        if ui.button(t("Skip for now")).clicked() {
            actions.push(OnboardingAction::SkipLanguages);
        }
        trailing(ui, |ui| {
            let can_install = !selected_ids.is_empty();
            if ui
                .add_enabled(
                    can_install,
                    primary_button(palette, t("Install and continue")),
                )
                .clicked()
            {
                actions.push(OnboardingAction::InstallPacks(selected_ids.clone()));
                ui_state.selecting_languages = false;
            }
        });
    });
}

fn interface_picker(
    ui: &mut egui::Ui,
    ui_state: &mut OnboardingUi,
    snapshot: &OnboardingSnapshot,
    palette: &Palette,
    actions: &mut Vec<OnboardingAction>,
) {
    card(ui, palette, |ui| {
        row_ui(ui, |ui| {
            ui.label(
                RichText::new(t("Interface language"))
                    .size(14.5)
                    .strong()
                    .color(palette.text),
            );
            trailing(ui, |ui| {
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
                if ui.button(t("Change")).clicked() {
                    ui_state.interface_search.clear();
                    ui_state.interface_picker_open = !ui_state.interface_picker_open;
                }
            });
        });
        if !ui_state.interface_picker_open {
            return;
        }
        ui.add_space(8.0);
        ui.add(
            egui::TextEdit::singleline(&mut ui_state.interface_search)
                .desired_width(f32::INFINITY)
                .hint_text(t("Search by name or code")),
        );
        ui.add_space(4.0);
        let matches = i18n::search_languages(&ui_state.interface_search);
        if matches.is_empty() {
            ui.label(muted(t("No languages match")).color(palette.text_muted));
            return;
        }
        let total = matches.len();
        let list_height = (total as f32 * INTERFACE_ROW_HEIGHT).min(132.0);
        ScrollArea::vertical()
            .id_salt("onboarding-interface-scroll")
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
                            crate::theme::with_alpha(
                                palette.primary,
                                if palette.dark { 0.22 } else { 0.10 },
                            ),
                        );
                    } else if response.hovered() {
                        ui.painter().rect_filled(
                            rect,
                            CornerRadius::same(8),
                            crate::theme::with_alpha(palette.text_muted, 0.08),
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
                        Pos2::new(
                            rect.right() - 12.0 - galley.size().x,
                            rect.center().y - galley.size().y * 0.5,
                        )
                    } else {
                        Pos2::new(rect.left() + 12.0, rect.center().y - galley.size().y * 0.5)
                    };
                    ui.painter().with_clip_rect(rect).galley(pos, galley, color);
                    if response.clicked() && !selected {
                        actions.push(OnboardingAction::SetInterfaceLanguage(
                            language.code.to_string(),
                        ));
                    }
                }
            });
    });
}

fn pack_row(
    ui: &mut egui::Ui,
    palette: &Palette,
    row: &LanguageRowSnapshot,
    ui_state: &mut OnboardingUi,
) {
    let full_width = ui.available_width();
    ui.allocate_ui_with_layout(
        Vec2::new(full_width, PACK_ROW_HEIGHT),
        egui::Layout::top_down(Align::Min),
        |ui| {
            ui.set_width(full_width);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(full_width, 1.0), Sense::hover());
            ui.painter().line_segment(
                [rect.left_top(), rect.right_top()],
                Stroke::new(1.0, palette.border),
            );
            ui.add_space(10.0);
            row_ui(ui, |ui| {
                let installed = row.status.is_installed();
                if installed {
                    let mut on = true;
                    ui.add_enabled(false, egui::Checkbox::new(&mut on, ""));
                } else {
                    let selectable = !row.is_local
                        && matches!(
                            row.status,
                            DownloadRowStatus::NotInstalled | DownloadRowStatus::Error { .. }
                        );
                    let mut checked = ui_state.selected_packs.contains(&row.pack_id);
                    let response =
                        ui.add_enabled(selectable, egui::Checkbox::new(&mut checked, ""));
                    if response.changed() {
                        if checked {
                            if !ui_state.selected_packs.contains(&row.pack_id) {
                                ui_state.selected_packs.push(row.pack_id.clone());
                            }
                        } else {
                            ui_state.selected_packs.retain(|id| id != &row.pack_id);
                        }
                    }
                }
                let title_width = (full_width - 190.0).max(120.0);
                ui.add_sized(
                    [title_width, 28.0],
                    egui::Label::new(
                        RichText::new(language_title(row))
                            .size(14.5)
                            .strong()
                            .color(palette.text),
                    )
                    .truncate(),
                );
                trailing(ui, |ui| {
                    if installed {
                        badge(ui, t("Installed"), palette.success, palette.badge_fill());
                    } else if matches!(row.status, DownloadRowStatus::Error { .. }) {
                        ui.label(
                            RichText::new(t("Download failed"))
                                .size(12.5)
                                .color(palette.danger),
                        );
                    } else {
                        ui.label(
                            muted(&catalog::format_size(row.compressed_size))
                                .color(palette.text_muted),
                        );
                    }
                });
            });
        },
    );
}

fn install_view(
    ui: &mut egui::Ui,
    ui_state: &mut OnboardingUi,
    snapshot: &OnboardingSnapshot,
    palette: &Palette,
    actions: &mut Vec<OnboardingAction>,
) {
    ui.label(page_title(t("Installing language packs")).color(palette.text));
    ui.add_space(8.0);
    ui.label(
        muted(t("You can continue once at least one pack is installed. Downloads can also finish in Settings."))
            .color(palette.text_muted),
    );
    ui.add_space(12.0);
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
    let max_height = content_height(ui);
    let mut unused_actions: Vec<crate::settings::SettingsAction> = Vec::new();
    ScrollArea::vertical()
        .id_salt("onboarding-download-step")
        .max_height(max_height)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            for row in &active_rows {
                card(ui, palette, |ui| {
                    row_ui(ui, |ui| {
                        ui.add_sized(
                            [200.0, 28.0],
                            egui::Label::new(
                                RichText::new(language_title(row))
                                    .size(14.5)
                                    .strong()
                                    .color(palette.text),
                            )
                            .truncate(),
                        );
                        trailing(ui, |ui| {
                            status_text(ui, palette, &row.status, row, &mut unused_actions);
                        });
                    });
                });
                ui.add_space(8.0);
            }
            let installed_count = snapshot.installed_ids.len();
            if installed_count == 0 {
                ui.add_space(4.0);
                ui.label(
                    muted(t("Waiting for at least one pack to finish installing..."))
                        .color(palette.text_muted),
                );
            }
        });
    for action in unused_actions {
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
    let installed_count = snapshot.installed_ids.len();
    footer_row(ui, |ui| {
        if ui.button(t("Back")).clicked() {
            ui_state.selecting_languages = true;
        }
        if installed_count == 0 && ui.button(t("Skip for now")).clicked() {
            actions.push(OnboardingAction::SkipLanguages);
        }
        trailing(ui, |ui| {
            if ui
                .add_enabled(installed_count > 0, primary_button(palette, t("Continue")))
                .clicked()
            {
                actions.push(OnboardingAction::ContinueAfterInstall);
                ui_state.step = OnboardingStep::ShortcutAndMicrophone;
            }
        });
    });
}

fn shortcut_step(
    ui: &mut egui::Ui,
    ui_state: &mut OnboardingUi,
    snapshot: &OnboardingSnapshot,
    palette: &Palette,
    actions: &mut Vec<OnboardingAction>,
) {
    ui.label(page_title(t("Shortcut and microphone")).color(palette.text));
    ui.add_space(8.0);
    let max_height = content_height(ui);
    ScrollArea::vertical()
        .id_salt("onboarding-shortcut-step")
        .max_height(max_height)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            card(ui, palette, |ui| {
                let binding = crate::view::binding_from_config_field(
                    &snapshot.config,
                    "talk_shortcut",
                    snapshot.platform,
                );
                row_ui(ui, |ui| {
                    ui.add_sized(
                        [150.0, 32.0],
                        egui::Label::new(
                            RichText::new(t("Talk shortcut"))
                                .size(14.0)
                                .strong()
                                .color(palette.text),
                        ),
                    );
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
                    .min_size(Vec2::new(220.0, 32.0));
                    if ui.add(button).clicked() {
                        ui_state.start_recording_talk();
                    }
                });
                if ui_state.recording_talk {
                    ui.label(
                        muted(t("Press the keys... Escape cancels.")).color(palette.text_muted),
                    );
                }
                if let Some(conflict) = &snapshot.talk_conflict {
                    ui.label(RichText::new(conflict).size(12.5).color(palette.danger));
                }
                ui.add_space(8.0);
                row_ui(ui, |ui| {
                    ui.add_sized(
                        [150.0, 24.0],
                        egui::Label::new(
                            RichText::new(t("Talk behavior"))
                                .size(14.0)
                                .color(palette.text),
                        ),
                    );
                    let mut behavior = snapshot.config.talk_behavior;
                    if ui
                        .radio_value(&mut behavior, TalkBehavior::PushToTalk, t("Hold to talk"))
                        .changed()
                    {
                        actions.push(OnboardingAction::SetTalkBehavior(behavior));
                    }
                    if ui
                        .radio_value(&mut behavior, TalkBehavior::Toggle, t("Tap to start/stop"))
                        .changed()
                    {
                        actions.push(OnboardingAction::SetTalkBehavior(behavior));
                    }
                });
            });
            ui.add_space(16.0);
            card(ui, palette, |ui| {
                row_ui(ui, |ui| {
                    ui.add_sized(
                        [150.0, 32.0],
                        egui::Label::new(
                            RichText::new(t("Microphone"))
                                .size(14.0)
                                .strong()
                                .color(palette.text),
                        ),
                    );
                    let selected_label = snapshot
                        .mic_devices
                        .iter()
                        .find(|device| device.id == snapshot.config.microphone)
                        .map(|device| device.label.clone())
                        .unwrap_or_else(|| t("System default").to_string());
                    let mut chosen = snapshot.config.microphone.clone();
                    egui::ComboBox::from_id_salt("onboarding-microphone")
                        .width(220.0)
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
                ui.add_space(8.0);
                row_ui(ui, |ui| {
                    ui.add_sized(
                        [150.0, 28.0],
                        egui::Label::new(RichText::new(t("Level")).size(14.0).color(palette.text)),
                    );
                    let db = snapshot.mic_level_db.unwrap_or(-60.0);
                    let fraction = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
                    ui.add(
                        egui::ProgressBar::new(fraction)
                            .desired_width(170.0)
                            .animate(false)
                            .text(format!("{db:.0} dB")),
                    );
                    let testing = ui_state.testing_microphone;
                    if ui
                        .button(if testing { t("Stop") } else { t("Test") })
                        .clicked()
                    {
                        ui_state.testing_microphone = !testing;
                        actions.push(OnboardingAction::TestMicrophone(
                            ui_state.testing_microphone,
                        ));
                    }
                });
                ui.add_space(4.0);
                ui.label(
                    muted(t(
                        "Microphone access is requested only when you test or use it.",
                    ))
                    .color(palette.text_muted),
                );
            });
            ui.add_space(12.0);
            ui.label(muted(t("You can change both later in Settings.")).color(palette.text_muted));
        });
    footer_row(ui, |ui| {
        if ui.button(t("Back")).clicked() {
            ui_state.step = OnboardingStep::Language;
        }
        trailing(ui, |ui| {
            if ui.add(primary_button(palette, t("Continue"))).clicked() {
                ui_state.cancel_recording_talk();
                ui_state.step = OnboardingStep::Startup;
            }
        });
    });
}

fn startup_step(
    ui: &mut egui::Ui,
    ui_state: &mut OnboardingUi,
    snapshot: &OnboardingSnapshot,
    palette: &Palette,
    actions: &mut Vec<OnboardingAction>,
) {
    ui.label(page_title(t("Startup")).color(palette.text));
    ui.add_space(8.0);
    let max_height = content_height(ui);
    ScrollArea::vertical()
        .id_salt("onboarding-startup-step")
        .max_height(max_height)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            card(ui, palette, |ui| {
                let mut autostart = snapshot.config.autostart;
                let response = ui.add_enabled(
                    snapshot.autostart_available,
                    egui::Checkbox::new(&mut autostart, t("Start Voice2Type when I sign in")),
                );
                if response.changed() {
                    actions.push(OnboardingAction::SetAutostart(autostart));
                }
                ui.label(
                    muted(t("Runs quietly in the background with a tray icon."))
                        .color(palette.text_muted),
                );
                if let Some(note) = &snapshot.autostart_note {
                    ui.label(RichText::new(note).size(12.5).color(palette.warning));
                }
                ui.add_space(12.0);
                let mut resume = snapshot.config.resume_continuous;
                ui.add_enabled(
                    false,
                    egui::Checkbox::new(
                        &mut resume,
                        t("Resume continuous listening after startup"),
                    ),
                );
                ui.label(
                    muted(t("Turn on continuous listening in Settings to use this option."))
                        .color(palette.text_muted),
                );
                ui.add_space(4.0);
                ui.label(
                    muted(t(
                        "Off: Voice2Type starts idle. Turn continuous listening on whenever you need it.",
                    ))
                    .color(palette.text_muted),
                );
            });
            ui.add_space(12.0);
            ui.label(
                muted(t("You can change both later in Settings.")).color(palette.text_muted),
            );
        });
    footer_row(ui, |ui| {
        if ui.button(t("Back")).clicked() {
            ui_state.step = OnboardingStep::ShortcutAndMicrophone;
        }
        trailing(ui, |ui| {
            if ui.add(primary_button(palette, t("Finish"))).clicked() {
                actions.push(OnboardingAction::Finish {
                    autostart: snapshot.config.autostart,
                });
            }
        });
    });
}
