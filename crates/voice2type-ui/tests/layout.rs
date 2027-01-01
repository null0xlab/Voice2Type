use std::panic::{AssertUnwindSafe, catch_unwind};

use egui::epaint::{ClippedShape, Shape};
use egui::{Color32, FontId, Pos2, RawInput, Rect, Vec2};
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

const PHYSICAL_SCREENS: [(f32, f32); 2] = [(1366.0, 768.0), (1920.0, 1080.0)];
const SCALES: [f32; 4] = [1.0, 1.25, 1.5, 2.0];

fn rows() -> Vec<LanguageRowSnapshot> {
    catalog::PACKS
        .iter()
        .enumerate()
        .map(|(index, pack)| {
            let status = if pack.id == "bn" || pack.id == "hi" {
                DownloadRowStatus::Installed { verified: true }
            } else if index == 2 {
                DownloadRowStatus::Downloading {
                    downloaded: 12_000_000,
                    total: pack.compressed_size,
                    speed_bps: 4_200_000,
                    eta_secs: Some(5),
                }
            } else if index == 3 {
                DownloadRowStatus::Paused {
                    downloaded: 6_000_000,
                    total: pack.compressed_size,
                }
            } else if index == 4 {
                DownloadRowStatus::Verifying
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

#[derive(Debug, Default, Clone)]
struct Findings {
    horizontal_text_clip: Vec<String>,
    horizontal_shape_overflow: Vec<String>,
    vertical_clip_at_screen_edge: Vec<String>,
    clip_rect_outside_screen: Vec<String>,
    scroll_vertical_clips: usize,
    texts: usize,
    shapes: usize,
}

impl Findings {
    fn hard_failures(&self) -> usize {
        self.horizontal_text_clip.len()
            + self.horizontal_shape_overflow.len()
            + self.vertical_clip_at_screen_edge.len()
            + self.clip_rect_outside_screen.len()
    }
}

fn short(text: &str) -> String {
    let cleaned: String = text.chars().filter(|c| *c != '\n').take(48).collect();
    cleaned
}

fn visit(shape: &Shape, clip: Rect, screen: Rect, findings: &mut Findings) {
    match shape {
        Shape::Vec(shapes) => {
            for inner in shapes {
                visit(inner, clip, screen, findings);
            }
        }
        Shape::Text(text) => {
            let rect = Rect::from_min_size(text.pos, text.galley.size());
            if !rect.intersects(clip) {
                return;
            }
            findings.texts += 1;
            let label = short(text.galley.text());
            if rect.left() < clip.left() - 1.0 || rect.right() > clip.right() + 1.0 {
                findings.horizontal_text_clip.push(format!(
                    "\"{label}\" rect=({:.1}..{:.1}) clip=({:.1}..{:.1})",
                    rect.left(),
                    rect.right(),
                    clip.left(),
                    clip.right()
                ));
            }
            if rect.top() < clip.top() - 1.0 || rect.bottom() > clip.bottom() + 1.0 {
                if clip.bottom() > screen.bottom() - 1.0
                    && clip.top() < screen.top() + 1.0
                    && (clip.left() <= screen.left() + 1.0 && clip.right() >= screen.right() - 1.0)
                {
                    findings.vertical_clip_at_screen_edge.push(format!(
                        "\"{label}\" rect.y=({:.1}..{:.1}) clip.y=({:.1}..{:.1})",
                        rect.top(),
                        rect.bottom(),
                        clip.top(),
                        clip.bottom()
                    ));
                } else {
                    findings.scroll_vertical_clips += 1;
                }
            }
        }
        Shape::Noop => {}
        other => {
            let rect = other.visual_bounding_rect();
            if !rect.intersects(clip) {
                return;
            }
            findings.shapes += 1;
            if rect.left() < clip.left() - 1.0 || rect.right() > clip.right() + 1.0 {
                findings.horizontal_shape_overflow.push(format!(
                    "shape rect=({:.1}..{:.1}) clip=({:.1}..{:.1})",
                    rect.left(),
                    rect.right(),
                    clip.left(),
                    clip.right()
                ));
            }
            if rect.bottom() > clip.bottom() + 1.0 || rect.top() < clip.top() - 1.0 {
                let full_width =
                    clip.left() <= screen.left() + 1.0 && clip.right() >= screen.right() - 1.0;
                if full_width
                    && clip.bottom() > screen.bottom() - 1.0
                    && clip.top() < screen.top() + 1.0
                {
                    findings.vertical_clip_at_screen_edge.push(format!(
                        "shape rect.y=({:.1}..{:.1}) clip.y=({:.1}..{:.1})",
                        rect.top(),
                        rect.bottom(),
                        clip.top(),
                        clip.bottom()
                    ));
                } else {
                    findings.scroll_vertical_clips += 1;
                }
            }
        }
    }
}

fn inspect(shapes: &[ClippedShape], screen: Rect) -> Findings {
    let mut findings = Findings::default();
    let allowed = screen.expand(0.75);
    for clipped in shapes {
        if !clipped.clip_rect.intersects(screen) {
            continue;
        }
        if clipped.clip_rect.width() <= 0.0 || clipped.clip_rect.height() <= 0.0 {
            continue;
        }
        if !allowed.contains_rect(clipped.clip_rect) {
            findings.clip_rect_outside_screen.push(format!(
                "clip=({:.1},{:.1})..({:.1},{:.1})",
                clipped.clip_rect.left(),
                clipped.clip_rect.top(),
                clipped.clip_rect.right(),
                clipped.clip_rect.bottom()
            ));
        }
        visit(&clipped.shape, clipped.clip_rect, screen, &mut findings);
    }
    findings
}

fn run_scenario(
    ctx: &egui::Context,
    logical_size: Vec2,
    dark: bool,
    mut draw: impl FnMut(&mut egui::Ui, &egui::Context),
) -> Findings {
    apply_theme_preference(
        ctx,
        if dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        },
    );
    let screen = Rect::from_min_size(Pos2::ZERO, logical_size);
    let mut time = 1.0_f64;
    let mut last = None;
    for _ in 0..3 {
        time += 1.0 / 60.0;
        let raw = RawInput {
            screen_rect: Some(screen),
            time: Some(time),
            focused: true,
            ..Default::default()
        };
        let mut output = ctx.run_ui(raw, |ui| draw(ui, ctx));
        let _ = ctx.tessellate(output.shapes.clone(), 1.0);
        output.textures_delta.clear();
        last = Some(output.shapes);
    }
    inspect(
        &last.unwrap(),
        Rect::from_min_size(Pos2::ZERO, Vec2::new(screen.width(), screen.height())),
    )
}

#[test]
fn language_search_ranks_exact_en_first_and_lists_all_matches() {
    let results = i18n::search_languages("en");
    assert_eq!(results.first().map(|language| language.code), Some("en"));
    let codes: Vec<&str> = results.iter().map(|language| language.code).collect();
    assert!(
        codes.contains(&"bn"),
        "Bengali should match 'en': {codes:?}"
    );
    assert!(codes.contains(&"fr"), "French should match 'en': {codes:?}");
    assert!(
        !codes.contains(&"hi"),
        "Hindi should not match 'en': {codes:?}"
    );
    let all = i18n::search_languages("");
    for language in i18n::languages() {
        if language.code == "auto" {
            continue;
        }
        assert!(
            all.iter().any(|entry| entry.code == language.code),
            "empty query should include {}",
            language.code
        );
    }
    let exact = i18n::search_languages("bn");
    assert_eq!(exact.first().map(|language| language.code), Some("bn"));
    let native = i18n::search_languages("বাংলা");
    assert_eq!(native.first().map(|language| language.code), Some("bn"));
}

fn strict_glyph_checks() -> bool {
    cfg!(windows) || std::env::var_os("V2T_REQUIRE_ALL_GLYPHS").is_some()
}

#[test]
fn every_ui_language_native_name_lays_out_without_missing_glyphs() {
    let ctx = egui::Context::default();
    init_context(&ctx);
    let _ = install_fonts_for(&ctx, "en");
    if !strict_glyph_checks() {
        println!("strict all-language glyph coverage is skipped without V2T_REQUIRE_ALL_GLYPHS");
        return;
    }
    ctx.set_missing_glyph_policy(egui::MissingGlyphPolicy::Panic);
    let mut checked = 0;
    for language in i18n::languages() {
        let galley = ctx.fonts_mut(|fonts| {
            fonts.layout_no_wrap(
                language.native_name.to_string(),
                FontId::proportional(16.0),
                Color32::WHITE,
            )
        });
        let glyphs: usize = galley.rows.iter().map(|row| row.glyphs.len()).sum();
        assert!(
            glyphs > 0,
            "native name for {} ({}) produced no glyphs",
            language.code,
            language.native_name
        );
        assert!(
            galley.size().x > 4.0 && galley.size().y > 4.0,
            "native name for {} ({}) has degenerate size {:?}",
            language.code,
            language.native_name,
            galley.size()
        );
        checked += 1;
    }
    assert!(
        checked >= 50,
        "expected the full interface language list, got {checked}"
    );
}

#[test]
fn onboarding_and_settings_layout_holds_at_all_sizes_and_scales() {
    let ctx = egui::Context::default();
    init_context(&ctx);
    let _ = install_fonts_for(&ctx, "en");
    if strict_glyph_checks() {
        ctx.set_missing_glyph_policy(egui::MissingGlyphPolicy::Panic);
    }
    i18n::set_ui_language("en");

    let onboarding_snapshot = onboarding_snapshot();
    let settings_snapshot = settings_snapshot();
    let mut total_runs = 0usize;
    let mut total_failures = 0usize;

    for (physical_w, physical_h) in PHYSICAL_SCREENS {
        for scale in SCALES {
            let logical = Vec2::new(physical_w / scale, physical_h / scale);
            for dark in [false, true] {
                let theme = if dark { "dark" } else { "light" };
                for step in [
                    OnboardingStep::InterfaceLanguage,
                    OnboardingStep::SpeechLanguages,
                    OnboardingStep::ShortcutAndMicrophone,
                ] {
                    let mut states: Vec<(&str, OnboardingUi)> = vec![(
                        "default",
                        OnboardingUi {
                            step,
                            ..Default::default()
                        },
                    )];
                    if step == OnboardingStep::SpeechLanguages {
                        states.push((
                            "search-en-selected",
                            OnboardingUi {
                                step,
                                search: "en".to_string(),
                                selected_packs: vec!["ar".to_string(), "de".to_string()],
                                ..Default::default()
                            },
                        ));
                        states.push((
                            "install-view",
                            OnboardingUi {
                                step,
                                selecting_languages: false,
                                selected_packs: vec!["ar".to_string(), "de".to_string()],
                                ..Default::default()
                            },
                        ));
                    }
                    if step == OnboardingStep::ShortcutAndMicrophone {
                        states[0].1.testing_microphone = true;
                    }
                    for (variant, mut state) in states {
                        let name = format!("onboarding/{theme}/{step:?}/{variant}");
                        let result = catch_unwind(AssertUnwindSafe(|| {
                            run_scenario(&ctx, logical, dark, |ui, _| {
                                let _ = onboarding_ui(ui, &mut state, &onboarding_snapshot);
                            })
                        }));
                        total_runs += 1;
                        match result {
                            Ok(findings) => {
                                if findings.hard_failures() > 0 {
                                    total_failures += 1;
                                    report(
                                        &name, physical_w, physical_h, scale, logical, &findings,
                                    );
                                }
                            }
                            Err(payload) => {
                                total_failures += 1;
                                let message = payload
                                    .downcast_ref::<String>()
                                    .cloned()
                                    .or_else(|| {
                                        payload.downcast_ref::<&str>().map(|s| s.to_string())
                                    })
                                    .unwrap_or_default();
                                println!(
                                    "PANIC {name} @ {physical_w}x{physical_h} scale {scale}: {message}"
                                );
                            }
                        }
                    }
                }
                for tab in SettingsTab::ALL {
                    let mut variants: Vec<(&str, SettingsUi)> = vec![(
                        "default",
                        SettingsUi {
                            tab,
                            ..Default::default()
                        },
                    )];
                    if tab == SettingsTab::General {
                        variants.push((
                            "advanced",
                            SettingsUi {
                                tab,
                                advanced_open: true,
                                testing_microphone: true,
                                ..Default::default()
                            },
                        ));
                    }
                    if tab == SettingsTab::Shortcuts {
                        variants.push((
                            "recording",
                            SettingsUi {
                                tab,
                                recording: Some(ShortcutAction::Talk),
                                recorder_hint: "Ctrl + Alt + ...".to_string(),
                                ..Default::default()
                            },
                        ));
                    }
                    if tab == SettingsTab::Appearance {
                        variants.push((
                            "interface-search",
                            SettingsUi {
                                tab,
                                interface_search: "en".to_string(),
                                ..Default::default()
                            },
                        ));
                    }
                    for (variant, mut state) in variants {
                        let name = format!("settings/{theme}/{tab:?}/{variant}");
                        let result = catch_unwind(AssertUnwindSafe(|| {
                            run_scenario(&ctx, logical, dark, |ui, _| {
                                let _ = settings_ui(ui, &mut state, &settings_snapshot);
                            })
                        }));
                        total_runs += 1;
                        match result {
                            Ok(findings) => {
                                if findings.hard_failures() > 0 {
                                    total_failures += 1;
                                    report(
                                        &name, physical_w, physical_h, scale, logical, &findings,
                                    );
                                }
                            }
                            Err(payload) => {
                                total_failures += 1;
                                let message = payload
                                    .downcast_ref::<String>()
                                    .cloned()
                                    .or_else(|| {
                                        payload.downcast_ref::<&str>().map(|s| s.to_string())
                                    })
                                    .unwrap_or_default();
                                println!(
                                    "PANIC {name} @ {physical_w}x{physical_h} scale {scale}: {message}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    println!("layout runs={total_runs} failing={total_failures}");
    assert_eq!(
        total_failures, 0,
        "layout violations were found; see output above"
    );
}

fn report(
    name: &str,
    physical_w: f32,
    physical_h: f32,
    scale: f32,
    logical: Vec2,
    findings: &Findings,
) {
    println!(
        "FAIL {name} @ {physical_w}x{physical_h} scale {scale} logical={:.0}x{:.0} texts={} shapes={} scroll_clips={}",
        logical.x, logical.y, findings.texts, findings.shapes, findings.scroll_vertical_clips
    );
    for entry in findings.horizontal_text_clip.iter().take(6) {
        println!("   text-clip: {entry}");
    }
    for entry in findings.horizontal_shape_overflow.iter().take(4) {
        println!("   shape-overflow: {entry}");
    }
    for entry in findings.vertical_clip_at_screen_edge.iter().take(4) {
        println!("   vertical-edge: {entry}");
    }
    for entry in findings.clip_rect_outside_screen.iter().take(4) {
        println!("   clip-outside: {entry}");
    }
}
