use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use egui::Context;
use voice2type_core::catalog;
use voice2type_core::config::{Config, ThemeMode};
use voice2type_core::i18n;
use voice2type_core::shortcut::{Platform, ShortcutAction, render_binding};
use voice2type_ui::{
    DownloadRowStatus, LanguageOption, LanguageRowSnapshot, MicDeviceOption, OnboardingSnapshot,
    OnboardingStep, OnboardingUi, SettingsSnapshot, SettingsTab, SettingsUi, ShortcutRowSnapshot,
    SystemStatusSnapshot, apply_theme_preference, binding_from_config_field, init_context,
    install_fonts_for, onboarding_ui, settings_ui,
};

#[derive(Clone)]
#[allow(clippy::large_enum_variant)]
enum Screen {
    Onboarding {
        state: OnboardingUi,
        snapshot: OnboardingSnapshot,
    },
    Settings {
        state: SettingsUi,
        snapshot: SettingsSnapshot,
    },
}

#[derive(Clone)]
struct Scene {
    name: String,
    dark: bool,
    ui_language: &'static str,
    screen: Screen,
}

struct Waiting {
    file_name: String,
    started: Instant,
}

struct ShotsApp {
    scenes: Vec<Scene>,
    index: usize,
    frames_in_scene: usize,
    zoom: f32,
    fonts_installed: bool,
    out_dir: PathBuf,
    sender: Sender<std::sync::Arc<egui::ColorImage>>,
    receiver: Receiver<std::sync::Arc<egui::ColorImage>>,
    waiting: Option<Waiting>,
    saved: usize,
    failures: usize,
    size_logged: bool,
}

impl ShotsApp {
    fn new(ctx: &Context, scenes: Vec<Scene>, out_dir: PathBuf, zoom: f32) -> Self {
        init_context(ctx);
        let (sender, receiver) = channel();
        Self {
            scenes,
            index: 0,
            frames_in_scene: 0,
            zoom,
            fonts_installed: false,
            out_dir,
            sender,
            receiver,
            waiting: None,
            saved: 0,
            failures: 0,
            size_logged: false,
        }
    }

    fn finish_scene(&mut self, ctx: &Context) {
        self.index += 1;
        self.frames_in_scene = 0;
        self.waiting = None;
        if self.index >= self.scenes.len() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else {
            ctx.request_repaint();
        }
    }
}

impl eframe::App for ShotsApp {
    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        if !self.fonts_installed {
            let _ = install_fonts_for(ctx, "bn");
            self.fonts_installed = true;
        }
        ctx.set_zoom_factor(self.zoom);
        if self.index >= self.scenes.len() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if let Some(waiting) = &self.waiting {
            match self.receiver.try_recv() {
                Ok(image) => {
                    let path = self.out_dir.join(&waiting.file_name);
                    let width = image.width() as u32;
                    let height = image.height() as u32;
                    let saved = image::save_buffer(
                        &path,
                        image.as_raw(),
                        width,
                        height,
                        image::ExtendedColorType::Rgba8,
                    );
                    if !self.size_logged {
                        println!("screenshot pixels {}x{}", width, height);
                        self.size_logged = true;
                    }
                    match saved {
                        Ok(()) => {
                            self.saved += 1;
                            println!("saved {}", path.display());
                        }
                        Err(error) => {
                            self.failures += 1;
                            eprintln!("FAILED to save {}: {error}", path.display());
                        }
                    }
                    self.finish_scene(ctx);
                }
                Err(_) if waiting.started.elapsed() > Duration::from_secs(8) => {
                    self.failures += 1;
                    eprintln!("TIMEOUT waiting for {}", waiting.file_name);
                    self.finish_scene(ctx);
                }
                Err(_) => ctx.request_repaint(),
            }
            return;
        }
        if self.frames_in_scene >= 4 {
            let file_name = format!("{}.png", self.scenes[self.index].name);
            let sender = self.sender.clone();
            ctx.request_screenshot(move |image| {
                let _ = sender.send(image);
            });
            self.waiting = Some(Waiting {
                file_name,
                started: Instant::now(),
            });
            ctx.request_repaint();
            return;
        }
        ctx.request_repaint();
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if self.index >= self.scenes.len() {
            return;
        }
        let scene = self.scenes[self.index].clone();
        let ctx = ui.ctx().clone();
        apply_theme_preference(
            &ctx,
            if scene.dark {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            },
        );
        i18n::set_ui_language(scene.ui_language);
        match scene.screen {
            Screen::Onboarding {
                mut state,
                snapshot,
            } => {
                let _ = onboarding_ui(ui, &mut state, &snapshot);
            }
            Screen::Settings {
                mut state,
                snapshot,
            } => {
                let _ = settings_ui(ui, &mut state, &snapshot);
            }
        }
        if self.waiting.is_none() {
            self.frames_in_scene += 1;
        }
    }
}

fn rows() -> Vec<LanguageRowSnapshot> {
    catalog::PACKS
        .iter()
        .enumerate()
        .map(|(index, pack)| {
            let status = if pack.id == "bn" || pack.id == "hi" {
                DownloadRowStatus::Installed { verified: true }
            } else if pack.id == "ar" {
                DownloadRowStatus::Downloading {
                    downloaded: 12_000_000,
                    total: pack.compressed_size,
                    speed_bps: 4_200_000,
                    eta_secs: Some(5),
                }
            } else if pack.id == "de" {
                DownloadRowStatus::Queued
            } else if index == 4 {
                DownloadRowStatus::Paused {
                    downloaded: 6_000_000,
                    total: pack.compressed_size,
                }
            } else if index == 5 {
                DownloadRowStatus::Error {
                    message:
                        "The downloaded file did not match the checksum published in the catalog."
                            .to_string(),
                }
            } else {
                DownloadRowStatus::NotInstalled
            };
            LanguageRowSnapshot {
                pack_id: pack.id.to_string(),
                file_name: pack.file_name.to_string(),
                compressed_size: pack.compressed_size,
                coverage_label: pack.coverage_label(),
                coverage_note: pack.language_chips(),
                languages: pack
                    .languages
                    .iter()
                    .map(|code| (*code).to_string())
                    .collect(),
                status,
                is_local: false,
            }
        })
        .collect()
}

fn config() -> Config {
    Config {
        active_language: "bn".to_string(),
        interface_language: "en".to_string(),
        ..Config::default()
    }
}

fn mic_devices() -> Vec<MicDeviceOption> {
    vec![
        MicDeviceOption {
            id: String::new(),
            label: "System default".to_string(),
        },
        MicDeviceOption {
            id: "mic-1".to_string(),
            label: "Microphone Array (Realtek(R) Audio)".to_string(),
        },
    ]
}

fn onboarding_snapshot() -> OnboardingSnapshot {
    OnboardingSnapshot {
        config: config(),
        platform: Platform::Windows,
        rows: rows(),
        installed_ids: vec!["bn".to_string(), "hi".to_string()],
        installed_languages: vec!["bn".to_string(), "hi".to_string()],
        mic_devices: mic_devices(),
        mic_level_db: Some(-24.0),
        testing_microphone: true,
        talk_registered: true,
        ..OnboardingSnapshot::default()
    }
}

fn shortcut_rows(config: &Config) -> Vec<ShortcutRowSnapshot> {
    ShortcutAction::ALL
        .iter()
        .map(|action| {
            let binding =
                binding_from_config_field(config, action.config_field(), Platform::Windows);
            ShortcutRowSnapshot {
                action: binding,
                action_kind: *action,
                rendered: render_binding(binding, Platform::Windows),
                active: binding.enabled,
                suggested: action
                    .suggested_shortcut()
                    .map(|shortcut| shortcut.display(Platform::Windows))
                    .unwrap_or_default(),
            }
        })
        .collect()
}

fn settings_snapshot() -> SettingsSnapshot {
    let mut snapshot = SettingsSnapshot::default();
    snapshot.config = config();
    snapshot.platform = Platform::Windows;
    snapshot.active_language_installed = true;
    snapshot.active_language_provider = Some("Bengali".to_string());
    snapshot.installed_languages = vec![
        LanguageOption {
            code: "bn".to_string(),
            label: catalog::language_label("bn"),
            active: true,
            provider: "Bengali".to_string(),
        },
        LanguageOption {
            code: "hi".to_string(),
            label: catalog::language_label("hi"),
            active: false,
            provider: "Hindi".to_string(),
        },
    ];
    snapshot.shortcuts = shortcut_rows(&snapshot.config);
    snapshot.rows = rows();
    snapshot.system = SystemStatusSnapshot {
        microphone: "Microphone Array (Realtek(R) Audio)".to_string(),
        accessibility: "Available".to_string(),
        model: "TinyASR 14M - Bengali, Hindi".to_string(),
        password_pause: "Available".to_string(),
        theme_dark: false,
        theme_label: "Light".to_string(),
        autostart_available: true,
        autostart_note: None,
        continuous_label: "Off".to_string(),
        continuous_on: false,
        tray_available: true,
        overlay_available: true,
        mic_devices: mic_devices(),
        mic_level_db: Some(-18.0),
    };
    snapshot
}

fn onboarding_state(step: OnboardingStep) -> OnboardingUi {
    OnboardingUi {
        step,
        ..Default::default()
    }
}

fn build_scenes(mode: &str) -> Vec<Scene> {
    let mut scenes = Vec::new();
    for (dark, theme) in [(false, "light"), (true, "dark")] {
        if mode == "all" || mode == "onboarding" {
            let snapshot = onboarding_snapshot();
            let push = |scenes: &mut Vec<Scene>,
                        name: &str,
                        ui_language: &'static str,
                        state: OnboardingUi| {
                scenes.push(Scene {
                    name: format!("onboarding-{theme}-{name}"),
                    dark,
                    ui_language,
                    screen: Screen::Onboarding {
                        state,
                        snapshot: snapshot.clone(),
                    },
                });
            };
            push(
                &mut scenes,
                "01-interface-language",
                "en",
                onboarding_state(OnboardingStep::InterfaceLanguage),
            );
            push(
                &mut scenes,
                "02-speech-languages",
                "en",
                OnboardingUi {
                    step: OnboardingStep::SpeechLanguages,
                    selected_packs: vec!["ar".to_string(), "de".to_string()],
                    ..Default::default()
                },
            );
            push(
                &mut scenes,
                "03-speech-search-en",
                "en",
                OnboardingUi {
                    step: OnboardingStep::SpeechLanguages,
                    search: "en".to_string(),
                    selected_packs: vec!["ar".to_string(), "de".to_string()],
                    ..Default::default()
                },
            );
            push(
                &mut scenes,
                "04-installing",
                "en",
                OnboardingUi {
                    step: OnboardingStep::SpeechLanguages,
                    selecting_languages: false,
                    selected_packs: vec!["ar".to_string(), "de".to_string()],
                    ..Default::default()
                },
            );
            push(
                &mut scenes,
                "05-shortcut-microphone",
                "en",
                OnboardingUi {
                    step: OnboardingStep::ShortcutAndMicrophone,
                    testing_microphone: true,
                    ..Default::default()
                },
            );
            push(
                &mut scenes,
                "06-interface-bengali",
                "bn",
                onboarding_state(OnboardingStep::InterfaceLanguage),
            );
            push(
                &mut scenes,
                "07-speech-arabic",
                "ar",
                OnboardingUi {
                    step: OnboardingStep::SpeechLanguages,
                    selected_packs: vec!["ar".to_string()],
                    ..Default::default()
                },
            );
        }
        if mode == "all" || mode == "settings" {
            let snapshot = settings_snapshot();
            let push = |scenes: &mut Vec<Scene>,
                        name: &str,
                        ui_language: &'static str,
                        state: SettingsUi| {
                scenes.push(Scene {
                    name: format!("settings-{theme}-{name}"),
                    dark,
                    ui_language,
                    screen: Screen::Settings {
                        state,
                        snapshot: snapshot.clone(),
                    },
                });
            };
            push(
                &mut scenes,
                "01-general",
                "en",
                SettingsUi {
                    tab: SettingsTab::General,
                    ..Default::default()
                },
            );
            push(
                &mut scenes,
                "02-general-advanced",
                "en",
                SettingsUi {
                    tab: SettingsTab::General,
                    advanced_open: true,
                    testing_microphone: true,
                    scroll_offset: 760.0,
                    ..Default::default()
                },
            );
            push(
                &mut scenes,
                "03-shortcuts",
                "en",
                SettingsUi {
                    tab: SettingsTab::Shortcuts,
                    ..Default::default()
                },
            );
            push(
                &mut scenes,
                "04-shortcuts-recording",
                "en",
                SettingsUi {
                    tab: SettingsTab::Shortcuts,
                    recording: Some(ShortcutAction::Talk),
                    recorder_hint: "Ctrl + Alt + ...".to_string(),
                    ..Default::default()
                },
            );
            push(
                &mut scenes,
                "05-languages",
                "en",
                SettingsUi {
                    tab: SettingsTab::Languages,
                    ..Default::default()
                },
            );
            push(
                &mut scenes,
                "06-languages-search-en",
                "en",
                SettingsUi {
                    tab: SettingsTab::Languages,
                    search: "en".to_string(),
                    selected_packs: vec!["ar".to_string(), "de".to_string()],
                    ..Default::default()
                },
            );
            push(
                &mut scenes,
                "07-appearance",
                "en",
                SettingsUi {
                    tab: SettingsTab::Appearance,
                    ..Default::default()
                },
            );
            push(
                &mut scenes,
                "08-general-bengali",
                "bn",
                SettingsUi {
                    tab: SettingsTab::General,
                    ..Default::default()
                },
            );
            push(
                &mut scenes,
                "09-general-arabic",
                "ar",
                SettingsUi {
                    tab: SettingsTab::General,
                    ..Default::default()
                },
            );
        }
    }
    scenes
}

fn parse_size(value: &str) -> (f32, f32) {
    let mut parts = value.split('x');
    let width = parts
        .next()
        .and_then(|part| part.parse::<f32>().ok())
        .unwrap_or(780.0);
    let height = parts
        .next()
        .and_then(|part| part.parse::<f32>().ok())
        .unwrap_or(620.0);
    (width, height)
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = args.first().cloned().unwrap_or_else(|| "all".to_string());
    let size = args
        .get(1)
        .map(|value| parse_size(value))
        .unwrap_or((780.0, 620.0));
    let out_dir = PathBuf::from(
        args.get(2)
            .cloned()
            .unwrap_or_else(|| "target/ui-shots".to_string()),
    );
    let zoom = args
        .get(3)
        .and_then(|value| value.parse::<f32>().ok())
        .or_else(|| {
            std::env::var("V2T_SHOTS_ZOOM")
                .ok()
                .and_then(|value| value.parse::<f32>().ok())
        })
        .unwrap_or(1.0);
    std::fs::create_dir_all(&out_dir).expect("create screenshot directory");
    let scenes = build_scenes(&mode);
    if scenes.is_empty() {
        eprintln!("no scenes for mode {mode}");
        std::process::exit(2);
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Voice2Type Screenshots")
            .with_inner_size([size.0, size.1])
            .with_resizable(false),
        centered: true,
        persist_window: false,
        ..Default::default()
    };
    let out_dir_for_app = out_dir.clone();
    eframe::run_native(
        "Voice2Type Screenshots",
        options,
        Box::new(move |cc| {
            Ok(Box::new(ShotsApp::new(
                &cc.egui_ctx,
                scenes,
                out_dir_for_app,
                zoom,
            )))
        }),
    )
}
