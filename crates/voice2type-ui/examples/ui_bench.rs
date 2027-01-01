use std::time::Instant;

use egui::{Event, Modifiers, MouseWheelUnit, Pos2, RawInput, Rect, Vec2};
use voice2type_core::catalog;
use voice2type_ui::{
    DownloadRowStatus, LanguageOption, LanguageRowSnapshot, SettingsSnapshot, SettingsTab,
    SettingsUi, init_context, settings_ui,
};

fn snapshot() -> SettingsSnapshot {
    let mut snapshot = SettingsSnapshot::default();
    snapshot.config.active_language = "bn".to_string();
    snapshot.active_language_installed = true;
    snapshot.installed_languages = vec![
        LanguageOption {
            code: "bn".to_string(),
            label: catalog::language_label("bn"),
            active: true,
            provider: "Bengali".to_string(),
        },
        LanguageOption {
            code: "en".to_string(),
            label: catalog::language_label("en"),
            active: false,
            provider: "English".to_string(),
        },
    ];
    snapshot.system.mic_devices = vec![
        voice2type_ui::MicDeviceOption {
            id: String::new(),
            label: "System default".to_string(),
        },
        voice2type_ui::MicDeviceOption {
            id: "mic-1".to_string(),
            label: "Microphone Array (Realtek)".to_string(),
        },
    ];
    snapshot.rows = catalog::PACKS
        .iter()
        .enumerate()
        .map(|(index, pack)| LanguageRowSnapshot {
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
            status: if index <= 1 {
                DownloadRowStatus::Installed { verified: true }
            } else if index == 2 {
                DownloadRowStatus::Downloading {
                    downloaded: 12_000_000,
                    total: 30_000_000,
                    speed_bps: 4_200_000,
                    eta_secs: Some(4),
                }
            } else {
                DownloadRowStatus::NotInstalled
            },
            is_local: false,
        })
        .collect();
    snapshot
}

fn raw_input(time: f64, screen: Rect, events: Vec<Event>) -> RawInput {
    RawInput {
        screen_rect: Some(screen),
        time: Some(time),
        focused: true,
        events,
        ..Default::default()
    }
}

fn run_frame(
    ctx: &egui::Context,
    ui_state: &mut SettingsUi,
    snapshot: &SettingsSnapshot,
    raw: RawInput,
) -> f64 {
    let started = Instant::now();
    let mut output = ctx.run_ui(raw, |ui| {
        let _ = settings_ui(ui, ui_state, snapshot);
    });
    output.textures_delta.clear();
    if std::env::var_os("V2T_BENCH_REPAINT").is_some() {
        let delay = output
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .map(|viewport| viewport.repaint_delay);
        println!("repaint_delay={delay:?}");
    }
    let _ = ctx.tessellate(output.shapes, output.pixels_per_point);
    started.elapsed().as_secs_f64() * 1000.0
}

fn wheel(delta_y: f32) -> Event {
    Event::MouseWheel {
        unit: MouseWheelUnit::Point,
        delta: Vec2::new(0.0, delta_y),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    }
}

fn move_to(pos: Pos2) -> Event {
    Event::PointerMoved(pos)
}

fn click_events(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn summarize(name: &str, mut samples: Vec<f64>) {
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = samples.len();
    let mean = samples.iter().sum::<f64>() / n as f64;
    let p50 = samples[n / 2];
    let p95 = samples[((n as f64 * 0.95) as usize).min(n - 1)];
    let max = samples[n - 1];
    println!(
        "{name}: frames={n} mean={mean:.3} ms p50={p50:.3} ms p95={p95:.3} ms max={max:.3} ms fps_p95={:.0}",
        1000.0 / p95
    );
}

fn main() {
    let snapshot = snapshot();
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 760.0));
    let ctx = egui::Context::default();
    init_context(&ctx);
    let _ = voice2type_ui::install_fonts_for(&ctx, "en");
    let mut time = 0.0;

    {
        let mut ui_state = SettingsUi {
            tab: SettingsTab::General,
            ..Default::default()
        };
        let mut samples = Vec::new();
        let mut events = vec![move_to(Pos2::new(4.0, 4.0))];
        for i in 0..130 {
            time += 1.0 / 60.0;
            let ms = run_frame(
                &ctx,
                &mut ui_state,
                &snapshot,
                raw_input(time, screen, events),
            );
            events = Vec::new();
            if i >= 10 {
                samples.push(ms);
            }
        }
        summarize("general_idle", samples);
    }
    {
        let mut ui_state = SettingsUi {
            tab: SettingsTab::Languages,
            ..Default::default()
        };
        let mut samples = Vec::new();
        let mut events = vec![move_to(Pos2::new(760.0, 430.0))];
        for i in 0..260 {
            time += 1.0 / 60.0;
            events.push(wheel(if i % 40 < 20 { -48.0 } else { 48.0 }));
            let ms = run_frame(
                &ctx,
                &mut ui_state,
                &snapshot,
                raw_input(time, screen, events),
            );
            events = vec![move_to(Pos2::new(760.0, 430.0))];
            if i >= 20 {
                samples.push(ms);
            }
        }
        summarize("scroll_languages", samples);
    }
    {
        let mut ui_state = SettingsUi {
            tab: SettingsTab::General,
            ..Default::default()
        };
        let mut samples = Vec::new();
        let mut visited = Vec::new();
        let ys = [108.0_f32, 160.0, 212.0, 264.0];
        for (index, y) in ys.iter().enumerate() {
            let pos = Pos2::new(120.0, *y);
            let _ = run_frame(
                &ctx,
                &mut ui_state,
                &snapshot,
                raw_input(time, screen, vec![move_to(pos)]),
            );
            time += 1.0 / 60.0;
            let _ = run_frame(
                &ctx,
                &mut ui_state,
                &snapshot,
                raw_input(time, screen, vec![click_events(pos, true)]),
            );
            time += 1.0 / 60.0;
            let _ = run_frame(
                &ctx,
                &mut ui_state,
                &snapshot,
                raw_input(time, screen, vec![click_events(pos, false)]),
            );
            visited.push(ui_state.tab);
            if ui_state.tab != SettingsTab::ALL[index] {
                ui_state.tab = SettingsTab::ALL[index];
            }
            let mut events = vec![move_to(Pos2::new(700.0, 300.0))];
            for i in 0..40 {
                time += 1.0 / 60.0;
                events.push(wheel(-32.0));
                let ms = run_frame(
                    &ctx,
                    &mut ui_state,
                    &snapshot,
                    raw_input(time, screen, events),
                );
                events = vec![move_to(Pos2::new(700.0, 300.0))];
                if i >= 4 {
                    samples.push(ms);
                }
            }
        }
        println!("clicked_tabs={visited:?}");
        assert_eq!(visited, SettingsTab::ALL);
        summarize("switch_tabs", samples);
    }
    {
        let mut ui_state = SettingsUi {
            tab: SettingsTab::Languages,
            ..Default::default()
        };
        let mut samples = Vec::new();
        let mut events = vec![move_to(Pos2::new(700.0, 300.0))];
        for i in 0..240 {
            time += 1.0 / 60.0;
            let t = i as f32 / 239.0;
            let width = 980.0 + 500.0 * (t * std::f32::consts::TAU).sin().abs();
            let height = 660.0 + 220.0 * (t * std::f32::consts::PI).sin();
            let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(width, height));
            let ms = run_frame(
                &ctx,
                &mut ui_state,
                &snapshot,
                raw_input(time, rect, events),
            );
            events = vec![move_to(Pos2::new(700.0, 300.0))];
            if i >= 20 {
                samples.push(ms);
            }
        }
        summarize("resize_languages", samples);
    }
    {
        let ctx = egui::Context::default();
        init_context(&ctx);
        let _ = voice2type_ui::install_fonts_for(&ctx, "en");
        time = 0.0;
        let mut ui_state = SettingsUi {
            tab: SettingsTab::Languages,
            ..Default::default()
        };
        let mut focused = None;
        'outer: for y in (70..=150).step_by(8) {
            for x in (290..=620).step_by(20) {
                let pos = Pos2::new(x as f32, y as f32);
                time += 1.0 / 60.0;
                let _ = run_frame(
                    &ctx,
                    &mut ui_state,
                    &snapshot,
                    raw_input(time, screen, vec![move_to(pos)]),
                );
                time += 1.0 / 60.0;
                let _ = run_frame(
                    &ctx,
                    &mut ui_state,
                    &snapshot,
                    raw_input(time, screen, vec![click_events(pos, true)]),
                );
                time += 1.0 / 60.0;
                let _ = run_frame(
                    &ctx,
                    &mut ui_state,
                    &snapshot,
                    raw_input(time, screen, vec![click_events(pos, false)]),
                );
                time += 1.0 / 60.0;
                let _ = run_frame(
                    &ctx,
                    &mut ui_state,
                    &snapshot,
                    raw_input(time, screen, vec![Event::Text("e".to_string())]),
                );
                if ui_state.search == "e" {
                    focused = Some(pos);
                    break 'outer;
                }
            }
        }
        println!("search_focused_at={focused:?}");
        assert!(focused.is_some(), "languages search field was not focused");
        ui_state.search.clear();
        let mut samples = Vec::new();
        for i in 0..180 {
            time += 1.0 / 60.0;
            let events = if i % 30 == 15 {
                vec![Event::Key {
                    key: egui::Key::Backspace,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }]
            } else if i % 30 < 10 {
                vec![Event::Text(
                    "en".chars().nth((i % 30 % 2) as usize).unwrap().to_string(),
                )]
            } else {
                Vec::new()
            };
            let ms = run_frame(
                &ctx,
                &mut ui_state,
                &snapshot,
                raw_input(time, screen, events),
            );
            if i >= 10 {
                samples.push(ms);
            }
        }
        summarize("languages_search_typing", samples);
    }
}
