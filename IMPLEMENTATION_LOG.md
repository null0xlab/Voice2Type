# Voice2Type Implementation Log

- Last updated: 2027-01-01 (local machine date; runtime logs written in UTC may show 2026-12-31)
- Specification: [PLAN.md](PLAN.md) (Phase 1, plan date 2026-12-31), with the scope updates delivered in this session recorded below
- Application: Voice2Type, executable `voice2type`, bundle id `dev.voice2type.app`, version `0.1.0`
- Licence: MIT (application code, original Calliope lyre artwork and documentation); vendored TinyASR remains Apache-2.0 and FLEURS fixtures remain CC-BY-4.0; see [LICENSE](LICENSE) and [NOTICE](NOTICE)

This log records what was actually built, what was measured, which gates were run and what remains open. It deliberately does not claim results for platforms or acceptance checks that were not executed.

## 1. Status at a glance

| Area | State | Evidence |
| --- | --- | --- |
| Workspace and pinned inputs | Built | 5 workspace crates plus `xtask`; Rust 1.95.0; TinyASR vendored at `ded454fb883c967cbb970a866170ada4b7f85fc9`; model revision `0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239` |
| Windows build and gates | Passing locally and in GitHub Actions | `cargo fmt`, `cargo xtask lint-comments`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (152 tests), `cargo deny check`, `python tools/i18n/i18n.py validate` (244 keys x 249 languages) on 2027-01-01; Windows, Linux and macOS workflows pass on `main` |
| M0 proof of concept | Partially accepted on Windows only | `docs/reports/m0-*.json`; Bengali exact-match gap remains and is documented in the benchmark record |
| M1 Windows core alpha | Implemented; acceptance matrix partly executed | Code and unit tests exist; verified checks and gaps below |
| M2 continuous listening, full settings, lifecycle | Implemented; acceptance matrix partly executed | Five-tab settings, three-step onboarding, interface localization, preview, continuous mode, tray, hidden mic and switch-language shortcut implemented |
| M3 macOS / Linux X11 | Partial scaffold, not runtime-verified | `src/macos` and `src/linux` share clipboard/injection/hotkeys/autostart and compile/package in CI; no native overlay, accessibility target checks, watcher or monitor enumeration yet |
| M4 Linux Wayland | Not implemented | No capability tiers, portals, layer-shell host or compositor tests; same partial scaffold as Linux X11 |
| M5 release hardening and packaging | Windows installer built, smoke-tested and published in GitHub Release v0.1.0; signing/open items remain | NSIS 3 per-user installer with 60 languages, uninstall preserving profile; unsigned; GitHub Release also carries Linux/macOS preview packages, `SHA256SUMS` and source archives; SBOM and full acceptance/benchmark matrices open |
| M6 post-0.1 candidates | Not started | Out of scope for 0.1 |

## 2. Environment used for verification

- OS: Microsoft Windows 11 Pro, version 10.0.26300, build 26300 (x86-64)
- CPU: Intel Core i5-10310U, 4 cores / 8 logical processors
- RAM: 15.73 GB reported by the OS
- GPU: Intel UHD Graphics, driver 31.0.101.2137
- Rust: `rustc 1.95.0 (59807616e 2026-04-14)`, host `x86_64-pc-windows-gnu`; `cargo 1.95.0`
- C toolchain: MSYS2 MinGW-w64 GNU toolchain (not MSVC)
- `cargo-deny`: 0.22.3 official release binary used from a temporary directory and placed on `PATH` for gate runs

No macOS or Linux machine was available. Nothing in this log was measured at runtime on macOS, Linux X11 or Wayland. macOS/Linux workflows in GitHub Actions compile, lint, test and package the scaffold only.

## 3. Delivered inventory

- `Cargo.toml` / `Cargo.lock`: workspace with edition 2024, `rust-version = "1.95"`, real repository/homepage metadata for `https://github.com/null0xlab/Voice2Type`, release profile `lto = "thin"`, `strip = true`, `codegen-units = 1`.
- `crates/voice2type-core`: catalog; config schema 3 with schema 1/2 migration; state machines; gate; insertion rules; IPC; microphone position; shortcut model with default `Ctrl+Alt+L` SwitchLanguage; text assembly; embedded localization lookup/formatting (`src/i18n.rs` with `build.rs`).
- `crates/voice2type-asr`: TinyASR wrapper, WAV decode/resample, download with Range resume and checksum verification, model store.
- `crates/voice2type-platform`: `global-hotkey` manager, shared `autostart.rs` and `inject.rs`; verified Windows modules (clipboard, input, overlay host, target/UIA inspection, WTS/power/device watcher, window utilities); partial Linux/macOS scaffolds with clipboard, enigo injection, placeholder overlay/target/watcher/window modules.
- `crates/voice2type-ui`: Aegean palette and tokens, runtime system-font discovery (no bundled fonts), Calliope lyre in-app icons, onboarding, **five-tab** settings (General, Shortcuts, Languages, Interface, Appearance), shortcut recorder, overlay/bubble layout and snapshots, RTL-aware layout.
- `crates/voice2type-app`: `voice2type` resident app with event-driven eframe host and hidden-root UI skip, audio thread, ASR worker, download worker, injector, logging, localized tray, IPC/single-instance lock, CLI; `voice2type-poc` and `voice2type-platform-probe` diagnostic binaries; Windows `app.rc` and `build.rs` resource embedding.
- `tools/xtask`: token-aware `cargo xtask lint-comments` enforcing no inline Rust comments outside vendor/build directories.
- `tools/i18n`: `i18n.py` (`fetch-languages`, `extract`, `validate`, `translate`) and `gen_nsis_langs.py` generating UTF-8-BOM NSIS language/string includes.
- `tools/brand/generate_logo.py`: one vector geometry generating all Calliope SVGs, PNG sizes, monochrome/tray exports, `.ico` and `.icns` under `assets/logo/`.
- `locales/`: `languages.json` (249 languages, no `auto`), `ui/en.json` and 248 locale catalogs with 244 keys each, plus `dynamic-keys.txt` and `installer-keys.txt`.
- `packaging/`: Windows NSIS installer and generated 60-language includes; Linux `.deb`/tarball build script and desktop entry; macOS `.app`/`.dmg`/`.zip` build script and Info.plist.
- `.github/workflows/`: Windows gates + installer artifact, Linux and macOS structural build/package workflows, and a tag-triggered `release.yml` that builds on each OS and publishes the installers, packages, `SHA256SUMS` and source archives to GitHub Releases; Dependabot, issue forms and PR template.
- Documentation: [README.md](README.md) in the style of the reference voice2txt project, [docs/LOCALIZATION.md](docs/LOCALIZATION.md), [docs/BRAND_GUIDE.md](docs/BRAND_GUIDE.md), updated architecture, privacy, platform, testing, index, [CHANGELOG.md](CHANGELOG.md), [CONTRIBUTING.md](CONTRIBUTING.md), [SECURITY.md](SECURITY.md), [NOTICE](NOTICE) and single [LICENSE](LICENSE) (MIT).
- Unchanged from baseline: vendored TinyASR, FLEURS audio fixtures, M0 evidence JSON, issue/PR templates, `deny.toml`, `.cargo/config.toml`, `scripts/check-gates.ps1`, `.editorconfig`.

## 4. Scope updates and deviations from PLAN.md

1. **Licence changed to MIT only.** The original plan defaulted to dual MIT OR Apache-2.0. The delivery scope asks for an open-source repository matching the reference voice2txt style; `LICENSE-MIT`/`LICENSE-APACHE` were replaced by a single MIT `LICENSE` (`Copyright (c) 2026-2027 Voice2Type contributors`). TinyASR remains Apache-2.0 and FLEURS fixtures CC-BY-4.0 in `NOTICE`.
2. **Fonts are no longer bundled.** The Noto Sans Bengali font and OFL file were removed; `voice2type-ui` discovers and loads system fonts at runtime for Latin, Indic, Arabic, Hebrew, CJK, Thai, Khmer, Lao, Myanmar, Ethiopic and other scripts. Shaping tests cover Bengali/Devanagari conjuncts and Arabic RTL.
3. **Interface localization added.** The original plan was English-only UI. The current app embeds 249 interface languages (244 keys each), detects the OS language, applies changes immediately without restart, supports RTL row layout and keeps the installer in 60 languages. Machine translations are generated at development time and committed; no runtime network translation.
4. **Settings gained a fifth tab.** The plan specified four tabs (General, Shortcuts, Languages, Appearance). The Interface tab was added for the interface language, from the delivery scope.
5. **GNU instead of MSVC toolchain locally.** The verification machine has no MSVC build tools; local builds use `1.95.0-x86_64-pc-windows-gnu` with MSYS2 MinGW-w64. CI installs MSYS2 MinGW-w64 for Windows; MSVC builds remain unverified.
6. **TinyASR vendored as a workspace-excluded path dependency** at the pinned commit, with a `version` field for cargo-deny. Configuration lives in `config/config.toml`; schema 3 adds `interface_language` and `switch_language_shortcut`, migrating schema 1/2 in memory (on-disk schema 1/2 files are preserved; saves write schema 3).
7. **Controller remains synchronous and owned by the eframe App**, driven by `Controller::tick` plus IPC/hotkey/tray/overlay events; audio, ASR, download and injection work run on their own threads.
8. **Single eframe root viewport** serves onboarding and settings, hidden when not needed; the floating microphone is a separate native Win32 layered overlay host. The root UI render is skipped entirely while hidden.
9. **Platform layer is partial outside Windows.** Linux/macOS modules exist for clipboard, enigo injection, global hotkeys, autostart and fallback window info, with placeholder target/watcher/overlay. There is no Wayland portal/layer-shell host. These are structural porting scaffolds, not supported runtimes.
10. **Packaging uses NSIS, dpkg-deb/tar and hdiutil/zip**, with no MSI or signing. The Windows installer is per-user (`RequestExecutionLevel user`) and preserves `%APPDATA%\voice2type\Voice2Type\` on uninstall.
11. **Performance work.** The eframe host switched from an unconditional 50 ms repaint to event-driven animation and idle intervals (`ACTIVE_TICK = 50 ms`, `VISIBLE_TICK = 200 ms`, `IDLE_TICK = 500 ms`), skipped UI layout while `root_visible == false`, and the Windows overlay switched from 30 fps to 20 fps animation, reused its scratch buffer, blocked while hidden and polls at 40 ms only while visible or animated.
12. **Branding.** Leftover bundled fonts and old dual-licence files were removed; remaining product naming is Voice2Type with legacy profile directory compatibility. The original Calliope lyre mark replaced the previous generic icon geometry everywhere, including the exe resource and installer.

## 5. M0 results (Windows x86-64 only)

All numbers come from `docs/reports/` and were produced by `voice2type-poc` and `voice2type-platform-probe` on this machine before the optimisation pass. They are single-run measurements, not p50/p95 statistics.

### 5.1 Transcribe WAV

| Run | Audio s | Load ms | Transcribe ms | RTF | Exact match | Whitespace-normalised match |
| --- | ---: | ---: | ---: | ---: | --- | --- |
| `bn_short` | 6.60 | 400.8 | 1540.1 | 0.2333 | false | false |
| `bn_second` | 13.08 | 393.3 | 3242.1 | 0.2479 | false | false |
| `en_short` | 6.54 | 391.1 | 478.5 | 0.0732 | true | true |
| `en_second` | 7.92 | 388.0 | 672.5 | 0.0849 | false | false |

**Open acceptance gap:** the Bengali short fixture differs from the FLEURS reference in surface form (spelled-out `???` instead of `100`, a nukta variant, case endings and punctuation). English `en_short` matches exactly; `en_second` writes `UN` instead of `U.N.`. Session-pair results show no cross-phrase bleed (`no_cross_phrase_bleed: true`) with bigram similarities 0.857/0.938 (Bengali) and 1.0/1.0 (English). Bengali finalization latency (1.7 s and 3.8 s) remains above the 450 ms target and needs investigation on reference hardware; see [benchmarks/2027-01-01-windows-x86_64.md](docs/benchmarks/2027-01-01-windows-x86_64.md).

### 5.2 Platform probes

- Overlay probe: DPI scale 1.5; layered, no-activate, tool-window, topmost, ownerless host; mic and bubble pixels rendered correctly; 0 render errors; foreground never changed across show, menu, submenu, bubble click and drag; drag moved 80 px; overlay torn down cleanly.
- Hotkey probe: Talk and Pause registered; duplicate chord rejected with conflict; press and release received.
- Clipboard probe: Bengali clipboard paste, English direct Unicode and English clipboard paste all inserted exact text into the probe's Win32 Edit target; complete snapshot including custom format restored.

## 6. Performance and size (Windows 11 x86-64)

Measured on the release build with the temporary PowerShell harness described in [docs/TESTING.md](docs/TESTING.md); raw details and limitations are in [docs/benchmarks/2027-01-01-windows-x86_64.md](docs/benchmarks/2027-01-01-windows-x86_64.md).

| Measurement | Before | After |
| --- | ---: | ---: |
| Startup to first window | ~131.5 ms | median 91 ms (range 43-124 ms over 5 runs) |
| Hidden resident idle, one core | 24.3% | 0.31% |
| Settings window open and idle, one core | ~25% | 5.65% |
| Hidden overlay idle, one core | covered by idle loop | 0.21% |
| Continuous listening silence, one core | not measured as baseline | 3.40% |
| One-off listening with silence, one core | 186.8% | 30.55% |
| Hidden idle working set / private | ~85.7 MB / 40.8 MB | 87.6 MB / 44.3 MB |
| One-off listening working set / private | 172.3 MB / 118.4 MB | 144.0 MB / 97.6 MB |
| Release executable | 14,209,024 bytes | about 18.8 MB (grew with embedded 249-language catalogs and assets) |
| Windows installer | none | about 8 MB, under 20 MB target |
| Debug executable (the reported "228 MB") | 228,865,927 bytes | not targeted; debug symbols preserved |

Residual: one-off silence CPU improved roughly 6x but remains 30.55% of one core; model loaded continuous silence is 3.4% (above the 1% target); hidden idle memory is slightly higher than the earlier baseline. Single 15-second samples on one machine are not the full 60-second p50/p95 protocol.

## 7. Localization, brand and installer verification

- `python tools\i18n\i18n.py validate` -> `ok: 244 UI keys across 249 languages`. The extractor scans `t("...")`, `tf("...")`, `show_message` and failure literals plus `locales/dynamic-keys.txt` and `locales/installer-keys.txt`. Named placeholders are protected with numbered tokens during machine translation and validated afterwards.
- `python tools\i18n\gen_nsis_langs.py` wrote 60 NSIS languages to `packaging/windows/lang/`; NSIS 3.11 compiled the installer with 0 warnings.
- Installer artifact: `dist/windows/Voice2Type-Setup-0.1.0.exe`, 7.83 MB (8,212,711 bytes at the final verification run; release executable 18,866,688 bytes). Silent install exit 0; installed files, Start Menu shortcuts and per-user uninstall registry values verified; existing profile config hash unchanged. Installed `--version` = `Voice2Type 0.1.0`, `--diagnose` exit 0, app ran (~89.5 MB working set) and `--quit` exited cleanly. Silent uninstall exit 0; install directory, shortcuts and registry keys removed; profile config hash and three installed model files unchanged.
- Logo and icons regenerated from `tools/brand/generate_logo.py`; brand rules documented in [docs/BRAND_GUIDE.md](docs/BRAND_GUIDE.md).

## 8. Gates and smoke tests (2027-01-01)

| Gate | Result |
| --- | --- |
| `cargo fmt --all -- --check` | exit 0 |
| `cargo xtask lint-comments` | exit 0 (all workspace Rust files checked) |
| `cargo clippy --workspace --all-targets -- -D warnings` | exit 0 |
| `cargo test --workspace` | exit 0; 152 tests (16 app, 27 asr, 97 core, 2 platform, 6 ui, 4 xtask), 0 failed |
| `cargo deny check` | exit 0; advisories, bans, licences and sources ok (duplicate-version warnings only) |
| `python tools/i18n/i18n.py validate` | exit 0; 244 keys across 249 languages |

CLI, IPC, overlay, tray, microphone-stream and installer smoke checks were exercised on the release and debug builds as recorded in [docs/TESTING.md](docs/TESTING.md). Recoverable Windows capture notifications (`Xrun`, `RealtimeDenied`, `DeviceChanged`) are ignored so drivers such as Intel Smart Sound Technology no longer trigger a false `Microphone disconnected`; real failures close the capture stream.

GitHub publication: the public repository is [null0xlab/Voice2Type](https://github.com/null0xlab/Voice2Type) with description and topics set. The Windows workflow (gates, installer build and artifact upload), Linux workflow (gates and `.deb`/`.tar.gz` packaging) and macOS workflow (gates and `.dmg`/`.zip` packaging) pass on `main`; private vulnerability reporting is enabled and issue forms are present. The first public release, [v0.1.0](https://github.com/null0xlab/Voice2Type/releases/tag/v0.1.0), attaches the Windows installer, Linux and macOS preview packages, `SHA256SUMS` and GitHub's source-code zip/tar.gz archives; release notes state that only Windows is runtime-verified. The workflows are structural checks and artifact builders for Linux and macOS, not runtime verification of those platforms.

## 9. Remaining work and known limitations

1. Resolve the Bengali short-fixture surface-form gap or document an explicit normalisation rule; investigate Bengali finalization latency on reference hardware.
2. Complete the M1/M2 acceptance matrices with scripted real-app tests: live dictation into editors/browsers/terminals, focus spy and screenshot review of the current overlay/onboarding/settings, tray state variants, live Hugging Face downloads with cancel/resume/corruption, and device/lock/suspend edge cases.
3. Add a committed benchmark harness (`tools/bench` or `--diagnose --bench`) and collect 60-second p50/p95 CPU, memory, wakeup, latency and battery measurements plus 30-minute network audits. Current numbers are single-machine 15-second samples.
4. Residual CPU: one-off silence is 30.55% of one core and loaded continuous silence 3.4%; continue ASR/audio-thread optimisation if targeting the 1% loaded-idle budget.
5. Finish native macOS and Linux backends: overlay, accessibility target/password checks, system watcher, monitor/work-area enumeration, held-modifier inspection, Wayland portals/layer shell and runtime verification. Current scaffolds are built/packaged by CI but not runtime-tested.
6. Windows release hardening: code signing, upgrade-in-place and clean-machine uninstall tests, optional MSI/portable ZIP, SBOM/licence report, and review of duplicate dependency versions. Release v0.1.0 is published but unsigned.
7. Native-speaker review of machine translations, especially long settings hints, errors and low-resource languages, remains welcome through [docs/LOCALIZATION.md](docs/LOCALIZATION.md).

## 10. Privacy note

- The runtime app performs network requests only for user-started model downloads; no telemetry, automatic update checks or runtime translation calls exist.
- Interface catalogs and fonts are local (embedded at build time and loaded from the OS respectively).
- The runtime log contains operational messages (startup/shutdown, microphone, model load and download messages, shortcut conflicts) and does not log audio, partial transcripts or final transcripts. Diagnostic output prints configuration and pack metadata only.
- Test profile config, logs and downloaded models under `%APPDATA%\voice2type\Voice2Type\` are local runtime data and must not be committed.
