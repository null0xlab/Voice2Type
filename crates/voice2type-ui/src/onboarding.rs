use egui::{
    Align, Context, CornerRadius, FontId, Pos2, Rect, RichText, ScrollArea, Sense, Stroke,
    UiBuilder, Vec2,
};
use voice2type_core::catalog;
use voice2type_core::config::TalkBehavior;
use voice2type_core::i18n::{self, t, tf};
use voice2type_core::shortcut::Shortcut;

use crate::bidi::{bidi_label, visual_widget};
use crate::icons::brand_logo_texture;
use crate::settings::{card, elide_galley, language_title, setting_row, status_text};
use crate::shortcut_input::{ChordInput, capture_chord};
use crate::theme::{
    Palette, apply_palette, muted, primary_button, row_ui, trailing, trailing_label, with_alpha,
};
use crate::view::{DownloadRowStatus, LanguageRowSnapshot, OnboardingSnapshot};

const PAGE_PADDING: f32 = 24.0;
const CONTENT_MAX_WIDTH: f32 = 720.0;
const HEADER_HEIGHT: f32 = 40.0;
const FOOTER_HEIGHT: f32 = 56.0;
const PACK_ROW_HEIGHT: f32 = 50.0;
const STEP_COUNT: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnboardingStep {
    InterfaceLanguage,
    SpeechLanguages,
    ShortcutAndMicrophone,
}

impl OnboardingStep {
    pub const fn number(self) -> u8 {
        match self {
            Self::InterfaceLanguage => 1,
            Self::SpeechLanguages => 2,
            Self::ShortcutAndMicrophone => 3,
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
            step: OnboardingStep::InterfaceLanguage,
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
            let full = ui.available_rect_before_wrap();
            let header_rect = Rect::from_min_size(full.min, Vec2::new(full.width(), HEADER_HEIGHT));
            let footer_rect = Rect::from_min_max(
                Pos2::new(full.left(), full.bottom() - FOOTER_HEIGHT),
                full.right_bottom(),
            );
            let content_rect = Rect::from_min_max(
                Pos2::new(full.left(), header_rect.bottom() + 8.0),
                Pos2::new(full.right(), footer_rect.top() - 6.0),
            );
            let column = |rect: Rect| -> Rect {
                let width = rect.width().clamp(200.0, CONTENT_MAX_WIDTH);
                let left = rect.left() + (rect.width() - width) * 0.5;
                Rect::from_min_size(Pos2::new(left, rect.top()), Vec2::new(width, rect.height()))
            };
            let header_col = column(header_rect);
            let content_col = column(content_rect);
            let footer_col = column(footer_rect);

            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(header_col)
                    .layout(egui::Layout::top_down(Align::Min)),
                |ui| header(ui, ui_state, &palette),
            );

            let mut footer_style = FooterStyle::default();
            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(content_col)
                    .layout(egui::Layout::top_down(Align::Min)),
                |ui| {
                    ScrollArea::vertical()
                        .id_salt(format!("onboarding-step-{}", ui_state.step.number()))
                        .max_height(content_col.height())
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.set_width(content_col.width());
                            match ui_state.step {
                                OnboardingStep::InterfaceLanguage => interface_language_step(
                                    ui,
                                    ui_state,
                                    snapshot,
                                    &palette,
                                    &mut actions,
                                    &mut footer_style,
                                ),
                                OnboardingStep::SpeechLanguages => speech_language_step(
                                    ui,
                                    ui_state,
                                    snapshot,
                                    &palette,
                                    &mut actions,
                                    &mut footer_style,
                                ),
                                OnboardingStep::ShortcutAndMicrophone => shortcut_step(
                                    ui,
                                    ui_state,
                                    snapshot,
                                    &palette,
                                    &mut actions,
                                    &mut footer_style,
                                ),
                            }
                            ui.add_space(16.0);
                        });
                },
            );

            ui.painter().line_segment(
                [
                    Pos2::new(footer_col.left(), footer_col.top() - 2.0),
                    Pos2::new(footer_col.right(), footer_col.top() - 2.0),
                ],
                Stroke::new(1.0, palette.border),
            );
            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(footer_col.shrink2(Vec2::new(0.0, 6.0)))
                    .layout(egui::Layout::top_down(Align::Min)),
                |ui| {
                    row_ui(ui, |ui| {
                        if !footer_style.summary.is_empty() {
                            bidi_label(ui, muted(&footer_style.summary).color(palette.text_muted));
                        }
                        trailing(ui, |ui| {
                            let order = if i18n::ui_is_rtl() {
                                [2u8, 1, 0]
                            } else {
                                [0u8, 1, 2]
                            };
                            for slot in order {
                                match slot {
                                    0 => {
                                        if let Some((label, enabled)) = footer_style.primary.clone()
                                        {
                                            let button = if enabled {
                                                primary_button(
                                                    &palette,
                                                    visual_widget(
                                                        ui,
                                                        RichText::new(&label)
                                                            .size(14.0)
                                                            .strong()
                                                            .color(palette.on_primary),
                                                    ),
                                                )
                                            } else {
                                                egui::Button::new(visual_widget(
                                                    ui,
                                                    RichText::new(&label)
                                                        .size(14.0)
                                                        .strong()
                                                        .color(with_alpha(
                                                            palette.on_primary,
                                                            0.65,
                                                        )),
                                                ))
                                                .fill(with_alpha(palette.primary, 0.45))
                                                .stroke(Stroke::NONE)
                                            };
                                            let response = ui.add_enabled(enabled, button);
                                            if response.clicked() {
                                                match footer_style.primary_action.take() {
                                                    Some(FooterAction::NextStep(step)) => {
                                                        ui_state.cancel_recording_talk();
                                                        ui_state.step = step;
                                                    }
                                                    Some(FooterAction::Install(ids)) => {
                                                        actions.push(
                                                            OnboardingAction::InstallPacks(ids),
                                                        );
                                                        ui_state.selecting_languages = false;
                                                    }
                                                    Some(FooterAction::ContinueAfterInstall) => {
                                                        actions.push(
                                                            OnboardingAction::ContinueAfterInstall,
                                                        );
                                                        ui_state.step =
                                                            OnboardingStep::ShortcutAndMicrophone;
                                                    }
                                                    Some(FooterAction::Finish) => {
                                                        ui_state.cancel_recording_talk();
                                                        actions.push(OnboardingAction::Finish {
                                                            autostart: snapshot.config.autostart,
                                                        });
                                                    }
                                                    Some(FooterAction::BackToSelection) | None => {}
                                                }
                                            }
                                        }
                                    }
                                    1 => {
                                        if footer_style.show_skip
                                            && ui
                                                .button(visual_widget(ui, t("Skip for now")))
                                                .clicked()
                                        {
                                            actions.push(OnboardingAction::SkipLanguages);
                                        }
                                    }
                                    _ => {
                                        if footer_style.back.is_some()
                                            && ui.button(visual_widget(ui, t("Back"))).clicked()
                                        {
                                            let back = footer_style.back.take();
                                            ui_state.cancel_recording_talk();
                                            match back {
                                                Some(FooterAction::NextStep(step)) => {
                                                    ui_state.step = step
                                                }
                                                Some(FooterAction::BackToSelection) => {
                                                    ui_state.selecting_languages = true;
                                                    ui_state.step = OnboardingStep::SpeechLanguages;
                                                }
                                                _ => {}
                                            }
                                        }
                                    }
                                }
                            }
                        });
                    });
                },
            );
        });
    actions
}

#[derive(Default)]
struct FooterStyle {
    summary: String,
    back: Option<FooterAction>,
    show_skip: bool,
    primary: Option<(String, bool)>,
    primary_action: Option<FooterAction>,
}

enum FooterAction {
    NextStep(OnboardingStep),
    BackToSelection,
    Install(Vec<String>),
    ContinueAfterInstall,
    Finish,
}

fn header(ui: &mut egui::Ui, ui_state: &OnboardingUi, palette: &Palette) {
    row_ui(ui, |ui| {
        let texture = brand_logo_texture(ui.ctx());
        ui.add(
            egui::Image::new(&texture)
                .fit_to_exact_size(Vec2::splat(30.0))
                .corner_radius(CornerRadius::same(8)),
        );
        bidi_label(
            ui,
            RichText::new("Voice2Type")
                .size(16.0)
                .strong()
                .color(palette.text),
        );
        bidi_label(
            ui,
            RichText::new(t("Setup"))
                .size(14.0)
                .color(palette.text_muted),
        );
        trailing(ui, |ui| {
            trailing_label(
                ui,
                &tf(
                    "Step {step}/3",
                    &[("step", &ui_state.step.number().to_string())],
                ),
                12.5,
                palette.text_muted,
                None,
            );
            let step = ui_state.step.number();
            for index in (1..=STEP_COUNT).rev() {
                let active = index <= step;
                let (rect, _) = ui.allocate_exact_size(Vec2::new(18.0, 6.0), Sense::hover());
                ui.painter().rect_filled(
                    rect,
                    CornerRadius::same(3),
                    if active {
                        palette.primary
                    } else {
                        with_alpha(palette.text_muted, 0.25)
                    },
                );
            }
        });
    });
}

fn page_heading(ui: &mut egui::Ui, palette: &Palette, title: &str, subtitle: &str) {
    bidi_label(
        ui,
        RichText::new(title).size(21.0).strong().color(palette.text),
    );
    ui.add_space(4.0);
    bidi_label(ui, muted(subtitle).color(palette.text_muted));
    ui.add_space(14.0);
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

fn interface_language_step(
    ui: &mut egui::Ui,
    ui_state: &mut OnboardingUi,
    snapshot: &OnboardingSnapshot,
    palette: &Palette,
    actions: &mut Vec<OnboardingAction>,
    footer: &mut FooterStyle,
) {
    page_heading(
        ui,
        palette,
        t("Interface language"),
        t("Choose the language used by Voice2Type. You can change it later in Settings."),
    );
    card(ui, palette, |ui| {
        bidi_label(
            ui,
            RichText::new(t("Interface language"))
                .size(14.0)
                .strong()
                .color(palette.text),
        );
        ui.add_space(2.0);
        bidi_label(
            ui,
            muted(t("Search by language name or code.")).color(palette.text_muted),
        );
        ui.add_space(10.0);
        let current = i18n::language_by_code(&snapshot.config.interface_language)
            .or_else(|| i18n::language_by_code("en"));
        let selected_text = current
            .map(|language| format!("{}  ({})", language.native_name, language.english_name))
            .unwrap_or_else(|| "English (English)".to_string());
        let combo = egui::ComboBox::from_id_salt("onboarding-interface-language")
            .width(ui.available_width().clamp(220.0, 420.0))
            .selected_text(visual_widget(ui, RichText::new(selected_text).size(14.5)))
            .show_ui(ui, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut ui_state.interface_search)
                        .desired_width(340.0)
                        .hint_text(t("Search by name or code")),
                );
                ui.add_space(4.0);
                let matches = i18n::search_languages(&ui_state.interface_search);
                if matches.is_empty() {
                    bidi_label(ui, muted(t("No languages match")).color(palette.text_muted));
                    return;
                }
                ScrollArea::vertical()
                    .id_salt("onboarding-interface-options")
                    .max_height(280.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for language in matches {
                            let selected = snapshot.config.interface_language == language.code;
                            let label = format!(
                                "{}  -  {}  ({})",
                                language.native_name, language.english_name, language.code
                            );
                            let response = ui.selectable_label(selected, visual_widget(ui, label));
                            if response.clicked() && !selected {
                                actions.push(OnboardingAction::SetInterfaceLanguage(
                                    language.code.to_string(),
                                ));
                                ui_state.interface_search.clear();
                                ui.close();
                            }
                        }
                    });
            });
        let _ = combo;
        ui.add_space(8.0);
        bidi_label(ui,
            muted(t(
                "Interface translations are machine translated. Interface language changes immediately without restarting the app.",
            ))
            .color(palette.text_muted),
        );
    });
    ui.add_space(12.0);
    bidi_label(
        ui,
        muted(t(
            "Speech recognition languages are chosen in the next step.",
        ))
        .color(palette.text_muted),
    );
    footer.primary = Some((t("Continue").to_string(), true));
    footer.primary_action = Some(FooterAction::NextStep(OnboardingStep::SpeechLanguages));
}

fn speech_language_step(
    ui: &mut egui::Ui,
    ui_state: &mut OnboardingUi,
    snapshot: &OnboardingSnapshot,
    palette: &Palette,
    actions: &mut Vec<OnboardingAction>,
    footer: &mut FooterStyle,
) {
    if ui_state.selecting_languages {
        selection_view(ui, ui_state, snapshot, palette, footer);
    } else {
        install_view(ui, ui_state, snapshot, palette, actions, footer);
    }
}

fn selection_view(
    ui: &mut egui::Ui,
    ui_state: &mut OnboardingUi,
    snapshot: &OnboardingSnapshot,
    palette: &Palette,
    footer: &mut FooterStyle,
) {
    page_heading(
        ui,
        palette,
        t("Speech languages"),
        t("Pick one or more speech recognition languages. One pack can cover several languages."),
    );
    ui.add(
        egui::TextEdit::singleline(&mut ui_state.search)
            .desired_width(f32::INFINITY)
            .hint_text(t("Search languages")),
    );
    ui.add_space(10.0);
    let query = ui_state.search.trim().to_lowercase();
    let mut rows: Vec<&LanguageRowSnapshot> = snapshot
        .rows
        .iter()
        .filter(|row| crate::settings::row_matches(row, &query))
        .collect();
    rows.sort_by(|left, right| {
        let left_rank = if query.is_empty() {
            0
        } else {
            crate::settings::row_rank(left, &query)
        };
        let right_rank = if query.is_empty() {
            0
        } else {
            crate::settings::row_rank(right, &query)
        };
        let rank = left_rank.cmp(&right_rank);
        let left_installed = left.status.is_installed();
        let right_installed = right.status.is_installed();
        rank.then_with(|| right_installed.cmp(&left_installed))
            .then_with(|| {
                crate::settings::language_title(left)
                    .to_lowercase()
                    .cmp(&crate::settings::language_title(right).to_lowercase())
            })
    });
    card(ui, palette, |ui| {
        if rows.is_empty() {
            ui.add_space(8.0);
            bidi_label(ui, muted(t("No packs match")).color(palette.text_muted));
            ui.add_space(8.0);
            return;
        }
        for (index, row) in rows.iter().enumerate() {
            if index > 0 {
                let (rect, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
                ui.painter().line_segment(
                    [rect.left_center(), rect.right_center()],
                    Stroke::new(1.0, palette.border),
                );
            }
            pack_row(ui, palette, row, ui_state);
        }
    });
    if snapshot.installed_ids.is_empty() && snapshot.rows.is_empty() {
        ui.add_space(8.0);
        bidi_label(
            ui,
            RichText::new(t("The model catalog is unavailable in this build."))
                .size(12.5)
                .color(palette.danger),
        );
    }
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
    footer.summary = if selected_ids.is_empty() {
        String::new()
    } else {
        tf(
            "{count} pack{plural} selected - {size}",
            &[("count", &count), ("plural", plural), ("size", &size)],
        )
    };
    footer.back = Some(FooterAction::NextStep(OnboardingStep::InterfaceLanguage));
    footer.show_skip = true;
    let can_install = !selected_ids.is_empty();
    footer.primary = Some((t("Install and continue").to_string(), can_install));
    footer.primary_action = Some(FooterAction::Install(selected_ids));
}

fn pack_row(
    ui: &mut egui::Ui,
    palette: &Palette,
    row: &LanguageRowSnapshot,
    ui_state: &mut OnboardingUi,
) {
    let width = ui.available_width();
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, PACK_ROW_HEIGHT), Sense::click());
    let installed = row.status.is_installed();
    let selectable = !row.is_local
        && matches!(
            row.status,
            DownloadRowStatus::NotInstalled | DownloadRowStatus::Error { .. }
        );
    let selected = ui_state.selected_packs.contains(&row.pack_id);
    if selectable && response.hovered() {
        ui.painter().rect_filled(
            rect.shrink2(Vec2::new(-4.0, 0.0)),
            CornerRadius::same(6),
            with_alpha(palette.text_muted, 0.08),
        );
    }
    let rtl = i18n::ui_is_rtl();
    let box_size = 18.0;
    let box_left = if rtl {
        rect.right() - 12.0 - box_size
    } else {
        rect.left() + 12.0
    };
    let box_rect = Rect::from_min_size(
        Pos2::new(box_left, rect.center().y - box_size * 0.5),
        Vec2::splat(box_size),
    );
    let checked = selected || installed;
    if checked {
        let fill = if installed && !selected {
            with_alpha(palette.primary, 0.55)
        } else {
            palette.primary
        };
        ui.painter()
            .rect_filled(box_rect, CornerRadius::same(4), fill);
    } else {
        ui.painter().rect_stroke(
            box_rect,
            CornerRadius::same(4),
            Stroke::new(1.5, palette.border_strong),
            egui::StrokeKind::Inside,
        );
    }
    if checked {
        let tick = Stroke::new(2.0, palette.on_primary);
        let left = box_rect.left();
        let top = box_rect.top();
        ui.painter().line_segment(
            [
                Pos2::new(left + 4.0, top + 9.5),
                Pos2::new(left + 7.5, top + 13.0),
            ],
            tick,
        );
        ui.painter().line_segment(
            [
                Pos2::new(left + 7.5, top + 13.0),
                Pos2::new(left + 14.0, top + 5.5),
            ],
            tick,
        );
    }
    let right_text = if installed {
        Some((t("Installed").to_string(), palette.success))
    } else if matches!(row.status, DownloadRowStatus::Error { .. }) {
        Some((t("Download failed").to_string(), palette.danger))
    } else {
        let size = catalog::format_size(row.compressed_size);
        Some((size, palette.text_muted))
    };
    let right_font = FontId::proportional(12.5);
    let right_galley = right_text.map(|(text, color)| {
        let galley = elide_galley(ui.painter(), &text, right_font.clone(), color, 150.0);
        (galley, color)
    });
    let right_width = right_galley
        .as_ref()
        .map(|(galley, _)| galley.size().x)
        .unwrap_or(0.0);
    let side_pad = 12.0;
    let text_gap = 10.0;
    let title_font = FontId::proportional(14.5);
    let title = language_title(row);
    let available_title =
        (width - side_pad * 2.0 - box_size - text_gap - right_width - 14.0).max(60.0);
    let title_galley = elide_galley(
        ui.painter(),
        &title,
        title_font,
        palette.text,
        available_title,
    );
    let title_pos = if rtl {
        Pos2::new(
            box_rect.left() - text_gap - title_galley.size().x,
            rect.center().y - title_galley.size().y * 0.5,
        )
    } else {
        Pos2::new(
            box_rect.right() + text_gap,
            rect.center().y - title_galley.size().y * 0.5,
        )
    };
    ui.painter()
        .with_clip_rect(rect)
        .galley(title_pos, title_galley, palette.text);
    if let Some((galley, color)) = right_galley {
        let pos = if rtl {
            Pos2::new(rect.left() + side_pad, rect.center().y)
        } else {
            Pos2::new(rect.right() - side_pad, rect.center().y)
        };
        let top_left = pos
            + Vec2::new(
                if rtl { 0.0 } else { -galley.size().x },
                -galley.size().y * 0.5,
            );
        ui.painter()
            .with_clip_rect(rect)
            .galley(top_left, galley, color);
    }
    if response.clicked() && selectable {
        if selected {
            ui_state.selected_packs.retain(|id| id != &row.pack_id);
        } else {
            ui_state.selected_packs.push(row.pack_id.clone());
        }
    }
}

fn install_view(
    ui: &mut egui::Ui,
    ui_state: &mut OnboardingUi,
    snapshot: &OnboardingSnapshot,
    palette: &Palette,
    actions: &mut Vec<OnboardingAction>,
    footer: &mut FooterStyle,
) {
    page_heading(
        ui,
        palette,
        t("Installing language packs"),
        t(
            "You can continue once at least one pack is installed. Downloads can also finish in Settings.",
        ),
    );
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
    let mut extra: Vec<crate::settings::SettingsAction> = Vec::new();
    for row in &active_rows {
        card(ui, palette, |ui| {
            let full_width = ui.available_width();
            let status_width = match &row.status {
                DownloadRowStatus::Downloading { .. } => 380.0_f32,
                DownloadRowStatus::Paused { .. } => 310.0,
                DownloadRowStatus::Error { .. } => 310.0,
                DownloadRowStatus::NotInstalled => 180.0,
                _ => 200.0,
            }
            .min((full_width - 160.0).max(140.0));
            let title = language_title(row);
            setting_row(ui, palette, &title, None, status_width, |ui| {
                status_text(ui, palette, &row.status, row, &mut extra);
            });
        });
        ui.add_space(8.0);
    }
    if snapshot.installed_ids.is_empty() {
        ui.add_space(4.0);
        bidi_label(
            ui,
            muted(t("Waiting for at least one pack to finish installing..."))
                .color(palette.text_muted),
        );
    }
    for action in extra {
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
    footer.back = Some(FooterAction::BackToSelection);
    footer.show_skip = installed_count == 0;
    footer.primary = Some((t("Continue").to_string(), installed_count > 0));
    footer.primary_action = Some(FooterAction::ContinueAfterInstall);
}

fn shortcut_step(
    ui: &mut egui::Ui,
    ui_state: &mut OnboardingUi,
    snapshot: &OnboardingSnapshot,
    palette: &Palette,
    actions: &mut Vec<OnboardingAction>,
    footer: &mut FooterStyle,
) {
    page_heading(
        ui,
        palette,
        t("Shortcut and microphone"),
        t("Choose how you talk to Voice2Type and check that your microphone works."),
    );
    card(ui, palette, |ui| {
        let binding = crate::view::binding_from_config_field(
            &snapshot.config,
            "talk_shortcut",
            snapshot.platform,
        );
        setting_row(
            ui,
            palette,
            t("Talk shortcut"),
            Some(t(
                "Click to record a new shortcut, then press the keys. Escape cancels.",
            )),
            210.0,
            |ui| {
                let text = if ui_state.recording_talk {
                    ui_state.recorder_hint.clone()
                } else {
                    voice2type_core::shortcut::render_binding(binding, snapshot.platform)
                };
                let button = egui::Button::new(visual_widget(
                    ui,
                    RichText::new(text)
                        .size(13.5)
                        .color(if ui_state.recording_talk {
                            palette.accent
                        } else {
                            palette.text
                        }),
                ))
                .min_size(Vec2::new(190.0, 32.0));
                if ui.add(button).clicked() {
                    ui_state.start_recording_talk();
                }
            },
        );
        if let Some(conflict) = &snapshot.talk_conflict {
            ui.add_space(4.0);
            bidi_label(ui, RichText::new(conflict).size(12.5).color(palette.danger));
        }
        if snapshot.talk_registered && snapshot.talk_conflict.is_none() {
            ui.add_space(4.0);
            bidi_label(
                ui,
                muted(t("The shortcut is registered and ready.")).color(palette.text_muted),
            );
        }
        ui.add_space(10.0);
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
        ui.painter().line_segment(
            [rect.left_center(), rect.right_center()],
            Stroke::new(1.0, palette.border),
        );
        ui.add_space(10.0);
        setting_row(
            ui,
            palette,
            t("Talk behavior"),
            Some(t(
                "Hold to talk like a walkie-talkie, or tap once to start and stop.",
            )),
            260.0,
            |ui| {
                let mut behavior = snapshot.config.talk_behavior;
                ui.vertical(|ui| {
                    if ui
                        .radio_value(
                            &mut behavior,
                            TalkBehavior::PushToTalk,
                            visual_widget(ui, t("Hold to talk")),
                        )
                        .changed()
                    {
                        actions.push(OnboardingAction::SetTalkBehavior(behavior));
                    }
                    if ui
                        .radio_value(
                            &mut behavior,
                            TalkBehavior::Toggle,
                            visual_widget(ui, t("Tap to start/stop")),
                        )
                        .changed()
                    {
                        actions.push(OnboardingAction::SetTalkBehavior(behavior));
                    }
                });
            },
        );
    });
    ui.add_space(14.0);
    card(ui, palette, |ui| {
        setting_row(
            ui,
            palette,
            t("Microphone"),
            Some(t(
                "Microphone access is requested only when you test or use it.",
            )),
            250.0,
            |ui| {
                let selected_label = snapshot
                    .mic_devices
                    .iter()
                    .find(|device| device.id == snapshot.config.microphone)
                    .map(|device| device.label.clone())
                    .unwrap_or_else(|| t("System default").to_string());
                let mut chosen = snapshot.config.microphone.clone();
                egui::ComboBox::from_id_salt("onboarding-microphone")
                    .width(240.0)
                    .selected_text(visual_widget(ui, selected_label))
                    .show_ui(ui, |ui| {
                        for device in &snapshot.mic_devices {
                            if ui
                                .selectable_value(
                                    &mut chosen,
                                    device.id.clone(),
                                    visual_widget(ui, device.label.clone()),
                                )
                                .changed()
                            {
                                actions.push(OnboardingAction::SetMicrophone(chosen.clone()));
                            }
                        }
                    });
            },
        );
        ui.add_space(10.0);
        row_ui(ui, |ui| {
            let db = snapshot.mic_level_db.unwrap_or(-60.0);
            let fraction = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
            ui.add(
                egui::ProgressBar::new(fraction)
                    .desired_width((ui.available_width() - 130.0).clamp(140.0, 360.0))
                    .animate(false)
                    .text(format!("{db:.0} dB")),
            );
            trailing(ui, |ui| {
                let testing = ui_state.testing_microphone;
                if ui
                    .button(visual_widget(
                        ui,
                        if testing { t("Stop") } else { t("Test") },
                    ))
                    .clicked()
                {
                    ui_state.testing_microphone = !testing;
                    actions.push(OnboardingAction::TestMicrophone(
                        ui_state.testing_microphone,
                    ));
                }
            });
        });
    });
    ui.add_space(14.0);
    card(ui, palette, |ui| {
        setting_row(
            ui,
            palette,
            t("Startup"),
            Some(t("Runs quietly in the background with a tray icon.")),
            240.0,
            |ui| {
                let mut autostart = snapshot.config.autostart;
                let response = ui.add_enabled(
                    snapshot.autostart_available,
                    egui::Checkbox::new(
                        &mut autostart,
                        visual_widget(ui, t("Start when I sign in")),
                    ),
                );
                if response.changed() {
                    actions.push(OnboardingAction::SetAutostart(autostart));
                }
            },
        );
        if let Some(note) = &snapshot.autostart_note {
            ui.add_space(4.0);
            bidi_label(ui, RichText::new(note).size(12.5).color(palette.warning));
        }
    });
    footer.back = Some(FooterAction::NextStep(OnboardingStep::SpeechLanguages));
    footer.summary = t("You can change everything later in Settings.").to_string();
    footer.primary = Some((t("Finish").to_string(), true));
    footer.primary_action = Some(FooterAction::Finish);
}
