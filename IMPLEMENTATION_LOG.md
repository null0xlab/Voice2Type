# Voice2Type Implementation Log

- Last updated: 2027-01-02. The latest UI pass (grouped Settings, three-step setup, application-drawn bidi, native overlay drag, parallel downloads, layout test, rebuilt installer and refreshed logo assets) is recorded in [docs/benchmarks/2027-01-01-windows-x86_64.md](docs/benchmarks/2027-01-01-windows-x86_64.md); the final local Windows build was `voice2type.exe` 19,269,120 bytes and `Voice2Type-Setup-0.1.0.exe` 8,360,285 bytes. Earlier date note: 2027-01-01 (runtime logs written in UTC may show 2026-12-31)
- Specification: [PLAN.md](PLAN.md) (Phase 1, plan date 2026-12-31), with the scope updates delivered in this session recorded below
- Application: Voice2Type, executable `voice2type`, bundle id `dev.voice2type.app`, version `0.1.0`
- Licence: MIT (application code, official Voice2Type logo assets and documentation); vendored TinyASR remains Apache-2.0 and FLEURS fixtures remain CC-BY-4.0; see [LICENSE](LICENSE) and [NOTICE](NOTICE)

This log records what was actually built, what was measured, which gates were run and what remains open. It deliberately does not claim results for platforms or acceptance checks that were not executed.

## 1. Status at a glance

| Area | State | Evidence |
| --- | --- | --- |
| Workspace and pinned inputs | Built | 5 workspace crates plus `xtask`; Rust 1.95.0; TinyASR vendored at `ded454fb883c967cbb970a866170ada4b7f85fc9`; model revision `0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239` |
| Windows build and gates | Passing locally and in CI | `cargo fmt --all -- --check`, `cargo xtask lint-comments` (72 Rust files), `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (165 tests: 16 app, 32 asr, 97 core, 2 platform, 11 ui, 3 layout harness, 4 xtask), `cargo deny check`, `python tools/i18n/i18n.py validate` (`ok: 225 UI keys across 249 languages`) |
| M0 proof of concept | Partially accepted on Windows only | `docs/reports/m0-*.json`; Bengali exact-match gap remains and is documented in the benchmark record |
| M1 Windows core alpha | Implemented; acceptance matrix partly executed | Code and unit tests exist; verified checks and gaps below |
| M2 continuous listening, full settings, lifecycle | Implemented; acceptance matrix partly executed | Four-page Aegean sidebar (General, Shortcuts, Languages, Appearance), three-step onboarding, 249 interface languages (225 keys), per-language model downloads, preview, continuous listening, floating microphone states and tray menu, switch-language shortcut |
| M3 macOS / Linux X11 | Partial scaffold, CI-built and CI-tested, not runtime-verified | `platform/macos` and `platform/linux` share clipboard/injection/hotkeys/autostart; CI on Ubuntu 24.04 (x86-64, arm64) and macOS passes fmt, clippy, all tests and packaging; no native overlay, accessibility target checks, watcher or monitor enumeration yet; install/uninstall scripts not executed on those systems |
| M4 Linux Wayland | Not implemented | No capability tiers, portals, layer-shell host or compositor tests; same partial scaffold as Linux X11 |
| M5 release hardening and packaging | Windows installer rebuilt and verified; v0.1.0 release assets rebuilt and republished from the final tag; code signing and interactive wizard click-through remain open | NSIS 3.13 MUI2 per-user installer with 60 languages, PerMonitorV2 manifest and artwork from the official logo; single default-checked "Create a desktop shortcut" checkbox; Start Menu app + "Uninstall Voice2Type" shortcuts; Apps & Features registration; silent install/uninstall verified on the final installer; unsigned; the v0.1.0 tag was moved to release commit `c7326c3` and the Release workflow rebuilt the Windows, Linux (x86-64, arm64) and macOS universal assets, `SHA256SUMS` and source archives |
| M6 post-0.1 candidates | Not started | Out of scope for 0.1 |

## 2. Environment used for verification

- OS: Microsoft Windows 11 Pro, version 10.0.26300, build 26300 (x86-64)
- CPU: Intel Core i5-10310U, 4 cores / 8 logical processors
- RAM: 15.73 GB reported by the OS
- GPU: Intel UHD Graphics, driver 31.0.101.2137
- Display: 1920x1080 physical at 150% scale (1280x720 logical)
- Rust: `rustc 1.95.0 (59807616e 2026-04-14)`, host `x86_64-pc-windows-gnu`; `cargo 1.95.0`
- C toolchain: MSYS2 MinGW-w64 GNU toolchain (not MSVC)
- `cargo-deny`: 0.22.3 official release binary used from a temporary directory
- NSIS: 3.11 (`makensis /V2`), 7-Zip for installer listing, Git Bash `bash -n` for shell-script syntax checks

No macOS or Linux machine was available for interactive runs. Nothing in this log was measured at runtime on macOS, Linux X11 or Wayland. macOS/Linux workflows in GitHub Actions compile, lint, run the full test suite and package the scaffold; that is build and test coverage, not runtime verification.

## 3. Delivered inventory

- `Cargo.toml` / `Cargo.lock`: workspace with edition 2024, `rust-version = "1.95"`, repository/homepage metadata for `https://github.com/null0xlab/Voice2Type`, release profile `lto = "thin"`, `strip = true`, `codegen-units = 1`.
- `crates/voice2type-core`: catalog; config schema 3 with schema 1/2 migration and `theme` field (`ThemeMode::System` default); state machines; gate; insertion rules; IPC; microphone position; shortcut model with default `Ctrl+Alt+L` SwitchLanguage; text assembly; embedded localization lookup/formatting (`src/i18n.rs` with `build.rs`).
- `crates/voice2type-asr`: TinyASR wrapper, WAV decode/resample, download with Range resume and checksum verification, model store.
- `crates/voice2type-platform`: `global-hotkey` manager, shared `autostart.rs` and `inject.rs`; verified Windows modules (clipboard, input, no-activate layered overlay host, target/UIA inspection, WTS/power/device watcher, window utilities); partial Linux/macOS scaffolds with clipboard, enigo injection, placeholder overlay/target/watcher/window modules. Shared portable code lives in `platform/shared` where applicable.
- `crates/voice2type-ui`: Aegean Light/Dark palette and tokens with WCAG AA contrast; runtime system-font discovery (no bundled fonts); official-logo textures; painted icon set; four-page settings with grouped cards, painted toggles/segmented controls/combo boxes, click-to-record shortcut rows, theme preview cards and live microphone preview; three-step onboarding with pinned footer; application-drawn bidi runs (`src/bidi.rs`) for right-to-left text; overlay/bubble layout, pulse ring and state glyphs.
- `crates/voice2type-app`: `voice2type` resident app with event-driven eframe host (fast tick only while active, 250 ms settle, deadline scheduling, hidden-root UI skip), audio thread, ASR worker, download worker, injector, logging, localized tray menu (Open Settings, Pause Listening, Switch Language, Hide Mic, Quit), IPC/single-instance lock, CLI; `voice2type-poc` and `voice2type-platform-probe` diagnostic binaries; Windows `app.rc` and `build.rs` resource embedding of the official logo.
- `tools/xtask`: token-aware `cargo xtask lint-comments` enforcing no inline Rust comments outside vendor/build directories.
- `tools/i18n`: `i18n.py` (`fetch-languages`, `extract`, `validate`, `translate`) and `gen_nsis_langs.py` generating UTF-8-BOM NSIS language/string includes (60 installer languages).
- `tools/brand/generate_logo.py` and `tools/brand/generate_installer_art.py`: derive every logo raster and installer bitmap from the official 600x600 PNG copied byte-for-byte to `assets/brand/voice2type-logo.png` (`assets/logo/png/voice2type-*.png`, raw RGBA tray/sidebar buffers, `voice2type.ico`, `voice2type.icns`, `packaging/windows/assets/*.bmp`) without redrawing or recolouring it.
- `locales/`: `languages.json` (249 languages, no `auto`), `ui/en.json` and 248 locale catalogs with 225 keys each, plus `dynamic-keys.txt` and `installer-keys.txt`.
- `packaging/`: Windows NSIS installer and generated 60-language includes; Linux `.deb`/tarball build script, desktop entry and `install.sh`/`uninstall.sh`; macOS `.app`/`.dmg`/`.zip` build script, Info.plist and `install.sh`/`uninstall.sh`.
- `.github/workflows/`: Windows gates + installer artifact, Linux and macOS structural build/package workflows, and a tag-triggered `release.yml` that builds on each OS and publishes the installers, packages, `SHA256SUMS` and source archives to GitHub Releases; Dependabot, issue forms and PR template.
- Benchmarks: `crates/voice2type-ui/examples/ui_bench.rs` (synthetic egui frame CPU for Settings).
- Documentation: [README.md](README.md) in the style of the reference voice2txt project, [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md), [docs/LOCALIZATION.md](docs/LOCALIZATION.md), [docs/BRAND_GUIDE.md](docs/BRAND_GUIDE.md), [docs/PRIVACY.md](docs/PRIVACY.md), [docs/PLATFORM_SUPPORT.md](docs/PLATFORM_SUPPORT.md), [docs/TESTING.md](docs/TESTING.md), [docs/README.md](docs/README.md), [CHANGELOG.md](CHANGELOG.md), [CONTRIBUTING.md](CONTRIBUTING.md), [SECURITY.md](SECURITY.md), [NOTICE](NOTICE), single [LICENSE](LICENSE) (MIT), [docs/benchmarks/2027-01-01-windows-x86_64.md](docs/benchmarks/2027-01-01-windows-x86_64.md) and [docs/releases/0.1.0.md](docs/releases/0.1.0.md).
- Unchanged from baseline: vendored TinyASR, FLEURS audio fixtures, M0 evidence JSON, issue/PR templates, `deny.toml`, `.cargo/config.toml`, `scripts/check-gates.ps1`, `.editorconfig`.

## 4. Scope updates and deviations from PLAN.md

1. **Licence changed to MIT only.** The original plan defaulted to dual MIT OR Apache-2.0. `LICENSE-MIT`/`LICENSE-APACHE` were replaced by a single MIT `LICENSE` (`Copyright (c) 2026-2027 Voice2Type contributors`). TinyASR remains Apache-2.0 and FLEURS fixtures CC-BY-4.0 in `NOTICE`.
2. **Fonts are not bundled.** `voice2type-ui` discovers and loads system fonts at runtime for Latin, Indic, Arabic, Hebrew, CJK, Thai, Khmer, Lao, Myanmar, Ethiopic and other scripts. Shaping tests cover Bengali/Devanagari conjuncts and Arabic RTL.
3. **Interface localization added.** The app embeds 249 interface languages (225 keys each), detects the OS language, applies changes immediately without restart, lays out right-to-left text with its own bidi run splitter (egui has no bidi support), and keeps the installer in 60 languages selected automatically from the Windows display language. Machine translations are generated at development time and committed; no runtime network translation. English is the fallback for missing strings.
4. **Settings keeps four sidebar pages.** General contains grouped cards for startup ("Start when I sign in"), listening mode, microphone selection with a live level test, interface language and, under Advanced, timing; Shortcuts supports click-to-record, reset and conflict warnings; Languages has search ranked by code and name, per-pack rows sorted installed first with Installed/Active badges, Download + size, in-row progress with speed/percentage/time left and import in a secondary menu; Appearance has System default / Light / Dark theme preview cards and a live microphone preview. The sidebar shows the official logo and product name with painted line-icon navigation, and the content column is centered at about 860 px.
5. **Official logo replaces all earlier artwork.** The supplied 600x600 RGBA PNG (opaque dark-teal rounded-square tile, transparent corners only) is the source of truth, copied byte-for-byte to `assets/brand/voice2type-logo.png`; `tools/brand/generate_logo.py` only resamples/derives formats (sizes above 600 px are upscaled with a warning), and `tools/brand/generate_installer_art.py` produces the installer Welcome/header bitmaps. Old logo assets, lyre/SVG/monochrome files and the earlier WebP/1024 px copies were removed. No simplified tray variant was made; the tray uses a 32 px raster derived from the source, and the 16 px readability caveat is documented in the brand guide.
6. **GNU instead of MSVC toolchain locally.** The verification machine has no MSVC build tools; local builds use `1.95.0-x86_64-pc-windows-gnu` with MSYS2 MinGW-w64. CI installs MSYS2 MinGW-w64 for Windows; MSVC builds remain unverified.
7. **TinyASR vendored as a workspace-excluded path dependency** at the pinned commit, with a `version` field for cargo-deny. Configuration lives in `config/config.toml`; schema 3 adds `interface_language`, `switch_language_shortcut` and `theme`, migrating schema 1/2 in memory (on-disk schema 1/2 files are preserved; saves write schema 3).
8. **Controller remains synchronous and owned by the eframe App**, driven by `Controller::tick` plus IPC/hotkey/tray/overlay events; audio, ASR, download and injection work run on their own threads.
9. **Single eframe root viewport** serves onboarding and settings, hidden when not needed; the floating microphone is a separate native Win32 layered overlay host. The root UI render is skipped entirely while hidden.
10. **Platform layer is partial outside Windows.** Linux/macOS modules exist for clipboard, enigo injection, global hotkeys, autostart and fallback window info, with placeholder target/watcher/overlay. There is no Wayland portal/layer-shell host. Install/uninstall shell scripts are provided and pass `bash -n`, but were not executed on those OSes.
11. **Packaging uses NSIS 3 MUI2, dpkg-deb/rpmbuild/tar and hdiutil/zip**, with no MSI or code signing. The Windows installer is per-user (`RequestExecutionLevel user`), PerMonitorV2 DPI aware, has Welcome / Install location / Shortcuts (one checked-by-default "Create a desktop shortcut" checkbox) / Install / Finish pages, selects its language automatically from the Windows display language (60 embedded translations, no popup), creates Start Menu app + "Uninstall Voice2Type" entries and Apps & Features registration, replaces an older install in place, and asks on uninstall whether to delete `%APPDATA%\voice2type\Voice2Type\` and legacy leftovers (silent mode keeps data unless `/DELETE_DATA=1`).
12. **Performance and scheduling.** The eframe host repaints only on input events, a 50 ms fast tick while `Controller::needs_fast_tick()` is true, a 250 ms settle window after continuous work stops, or real deadlines from `Controller::next_idle_deadline()` (pending-insertion expiry and idle model unload). There are no periodic hidden or visible-idle repaint timers. The hidden root skips UI layout, Languages rows are virtualized with `ScrollArea::show_rows`, progress bars disable animation, and the Windows overlay renders animation at 20 fps, reuses scratch buffers, blocks while hidden and polls at 40 ms only while visible or animated.
13. **Themes.** System default, Light and Dark use shared tokens only, selected in Appearance and persisted as `theme`; both palettes meet WCAG AA (unit-tested contrast pairs) and the app icon/logo assets are not recoloured per theme.
14. **Shortcuts and defaults.** Talk `Ctrl+Alt+Space`, Pause `Ctrl+Alt+P`, Switch dictation language `Ctrl+Alt+L` (works while the mic is on and cycles installed speech languages); Toggle mic and Open settings are unassigned by default. Continuous listening and resume-after-startup are off by default.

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

Full methods, per-run data and limitations are in [docs/benchmarks/2027-01-01-windows-x86_64.md](docs/benchmarks/2027-01-01-windows-x86_64.md). All figures are from the final release build unless marked as first pass.

### 6.1 Process startup, idle CPU and memory

| Measurement | Baseline | First pass | Final (overhaul) |
| --- | ---: | ---: | ---: |
| Startup to first window | ~131.5 ms target | median 91 ms (range 43-124 ms over 5 runs) | not re-run as a 5-run sample |
| Hidden resident idle, one core | 24.3% | 0.31% (15 s) | 0.16% (30 s, 0.047 s); earlier final 3 x 10 s: 0.31 / 0.16 / 0.62% (mean 0.36%) |
| Settings window visible and idle, one core | ~25% | 5.65% (15 s) | 0.21% mean over 3 clean stationary-pointer 10 s windows (0.00 / 0.47 / 0.16%); earlier final 4 x 10 s: 0.00-0.94% (mean 0.47%) |
| Hidden overlay idle, one core | covered by idle loop | 0.21% | hidden by config in final profile; overlay host still started at 20 fps when visible |
| Continuous listening silence, one core | not directly comparable | 3.40% | not changed by UI work; residual |
| One-off listening with silence, one core | 186.8% | 30.55% | not changed by UI work; residual |
| Hidden idle working set / private | ~85.7 MB / 40.8 MB | 87.6 MB / 44.3 MB | 81.4 MB / 40.2 MB |
| Settings visible working set / private | 85.7 MB / 40.8 MB | 90.0 MB / 45.7 MB | 87.4 MB / 43.7 MB |

The first-pass 5.65% visible-idle figure came from a 200 ms visible-idle timer; that timer was removed. Final visible-idle measurement took place on a shared desktop, so any sample in which the physical pointer moved was discarded (pointer motion legitimately produces input events and repaints). Final hidden and visible idle CPU are near zero and the process does not render frames when idle.

### 6.2 Synthetic Settings frame CPU (`ui_bench`)

Release-mode `ctx.run_ui` + `ctx.tessellate` frame wall time at 1200x760; before = commit `7ca83cf` in a temporary worktree, after = final source.

| Scenario | Before mean / p95 | After mean / p95 | After max |
| --- | ---: | ---: | ---: |
| General page idle render | 0.237 / 0.325 ms | 0.877 / 1.003 ms | 1.358 ms |
| Scroll Languages page | 1.299 / 1.729 ms | 0.561 / 0.931 ms | 1.282 ms |
| Switch all sidebar pages and scroll each | 0.621 / 1.330 ms | 0.422 / 0.889 ms | 1.174 ms |
| Resize Languages page | 2.922 / 4.698 ms | 0.637 / 0.719 ms | 0.914 ms |
| Open Languages secondary menu | 1.161 / 1.861 ms | 0.453 / 0.545 ms | 0.838 ms |

All final interaction p95s are at or below 1.003 ms against the 16.7 ms 60 fps budget. The General page idle-render regression (0.24 -> 0.88 ms mean) is real and disclosed: the new General page is denser, but the app renders no frames while idle. The tab-switch run asserts the click sequence visits General, Shortcuts, Languages and Appearance. No GPU presentation, vsync pacing or long-duration display frame-rate measurement exists yet.

### 6.3 Size

| Artifact | Size |
| --- | ---: |
| Release executable `target/release/voice2type.exe` (thin LTO, strip, codegen-units=1) | 18,267,136 bytes (18.27 MB) |
| Final NSIS installer `dist/windows/Voice2Type-Setup-0.1.0.exe` | 7,994,288 bytes (7.99 MB) |
| Debug executable (the earlier reported "228 MB") | 228,865,927 bytes; not targeted, debug symbols preserved |

The installer's 7z listing contains only the NSIS plugin payload, `voice2type.exe` and `uninstall.exe`; no speech models or data files are bundled.

## 7. Localization, brand and installer verification

- `python tools\i18n\i18n.py validate` -> `ok: 225 UI keys across 249 languages`. Every locale has identical keys, non-empty values and matching placeholder sets; English fallback is unit-tested.
- `locales/languages.json` holds 249 interface languages (no `auto`); RTL layout and complex-script shaping are unit-tested with runtime system fonts. Light and Dark screenshots of General, Shortcuts, Languages and Appearance were reviewed at 150% DPI in English; the Languages secondary menu button was fixed from a tofu glyph (`U+22EF`) to `"..."` after that review and the screenshot harness was re-run.
- Brand: the official supplied 600x600 RGBA PNG (copied byte-for-byte to `assets/brand/voice2type-logo.png`, SHA-256 `9A2639F0DCC6C4991EE412B9BF8A96BED978A0962231F205F70755ADA4AAE3F3`) is an opaque deep-teal rounded-square tile with a gold lyre and pale waveform bars; only the rounded corners are transparent (about 3.5% of pixels). `tools/brand/generate_logo.py` derives PNGs (16-1024 px; sizes above 600 px are upscaled and the generator warns), raw RGBA buffers (32/64 px), `.ico` (16-256 px), `.icns` and installer artwork via `tools/brand/generate_installer_art.py`; no redraw, recolour or simplified tray variant was made. At 16 px the tile reads as teal with a gold shape, but the lyre outline and separate waveform bars blur together; 24 px and above are recognisable. Old Calliope/SVG/monochrome/WebP assets and references were removed.
- Installer artifact (2027-01-02 second pass): `dist/windows/Voice2Type-Setup-0.1.0.exe`, 8,360,285 bytes, NSIS 3.13 MUI2, PerMonitorV2 manifest, high-resolution Welcome/header bitmaps from the official logo, multi-size icon, 60 translated languages selected automatically from the Windows display language without a language popup, pages Welcome, Directory, Shortcuts (one "Create a desktop shortcut" checkbox, checked by default), InstFiles and Finish, no components page and no horizontal scrollbar; built from the final release executable (19,269,120 bytes).
  - silent install to a fresh directory `/S /D=...`: exit 0; `voice2type.exe` (19,269,120 bytes) and `uninstall.exe` installed; `DisplayVersion` = 0.1.0; silent uninstall `/S`: exit 0, install directory removed.
  - earlier detailed checks (run on the 2027-01-01 build of the same NSIS script and uninstaller logic, before the page rewrite): Start Menu folder with two shortcuts, Desktop shortcut, registry values, in-place upgrade while the app was running without duplicate shortcuts, keep-data uninstall, reinstall plus `/DELETE_DATA=1` uninstall, and a 7z listing showing no bundled models.
  - interactive wizard pages (Welcome, Directory, Shortcuts) were captured non-interactively with `PrintWindow` at 150% scaling and inspected; 100%/200% scaling and a full interactive click-through were not exercised.
- Install/uninstall shell scripts for Linux and macOS (`packaging/linux/*.sh`, `packaging/macos/*.sh`) pass `bash -n`; they support `--prefix`/`--binary`/`--desktop-shortcut`, `--source`/`--dest`/`--app`, and `--delete-data`/`--keep-data` with an interactive prompt. The build scripts run in CI on Ubuntu 24.04 (x86-64 and arm64) and macOS; the install/uninstall scripts were not executed on Linux or macOS.
- Install/uninstall shell scripts for Linux and macOS (`packaging/linux/*.sh`, `packaging/macos/*.sh`) pass `bash -n`; they support `--prefix`/`--binary`/`--desktop-shortcut`, `--source`/`--dest`/`--app`, and `--delete-data`/`--keep-data` with an interactive prompt. They were not executed on Linux or macOS.

## 8. Gates, smoke checks and publication (2027-01-01)

| Gate | Result on final source |
| --- | --- |
| `cargo fmt --all -- --check` | exit 0 |
| `cargo xtask lint-comments` | exit 0; 72 Rust files checked, no inline comments |
| `cargo clippy --workspace --all-targets -- -D warnings` | exit 0 |
| `cargo test --workspace` | exit 0; 165 tests (16 app, 32 asr, 97 core, 2 platform, 11 ui, 3 layout harness, 4 xtask), 0 failed; layout harness ran 192 scenarios with 0 failures |
| `cargo deny check` | exit 0; advisories, bans, licences and sources ok (duplicate-version warnings only) |
| `python tools/i18n/i18n.py validate` | exit 0; 225 keys across 249 languages |

CLI, IPC, overlay probe, tray, microphone-meter, language-download, screenshot review and installer smoke checks are recorded in [docs/TESTING.md](docs/TESTING.md). Recoverable Windows capture notifications (`Xrun`, `RealtimeDenied`, `DeviceChanged`) are ignored so drivers such as Intel Smart Sound Technology no longer trigger a false `Microphone disconnected`; real failures close the capture stream. The temporary `V2T_TRACE` diagnostic added while investigating idle scheduling was removed before the final build; no debug instrumentation remains.

GitHub publication: the public repository is [null0xlab/Voice2Type](https://github.com/null0xlab/Voice2Type) on `main`. For commit `549e49f` the Windows, Linux (x86-64 and arm64) and macOS workflows all passed (runs 53288359771, 53288359791 and 53288359806); the earlier run for `aa3b222` had failed on Linux (missing Devanagari and other glyphs because only one Noto font per script group was loaded) and on macOS (`dist/macos` was not created before `lipo`), both fixed in `549e49f`/`27c5c70`. The [v0.1.0 release](https://github.com/null0xlab/Voice2Type/releases/tag/v0.1.0) was republished from release commit `c7326c3`: tag `v0.1.0` was force-updated to `c7326c3`, which triggered the tag-based Release workflow; its publish job overwrote the Windows installer, Linux `.deb`/`.rpm`/`.tar.gz` (x86-64 and arm64), macOS universal `.dmg`/`.zip` and `SHA256SUMS` via `gh release upload --clobber` (the two obsolete pre-universal macOS assets `Voice2Type-0.1.0.dmg` and `Voice2Type-0.1.0.zip` were deleted), and the release notes were refreshed from `docs/releases/0.1.0.md`. The published CI-built installer `Voice2Type-Setup-0.1.0.exe` (8,471,542 bytes, SHA-256 `0a159c2e...8792c`) was downloaded from the release and passed a silent install/uninstall check on Windows 11 (exit 0, `--version` printed `Voice2Type 0.1.0`, directory, shortcuts and registry values removed). Linux and macOS workflows are build, test and package checks only, not runtime verification of those platforms.

## 9. Remaining work and known limitations

1. **Speech engine residuals:** resolve the Bengali short-fixture surface-form gap or document an explicit normalisation rule; investigate Bengali finalization latency (1.7 s and 3.8 s) on reference hardware. One-off silence CPU is 30.55% of one core and loaded continuous silence 3.4%, both above the 1% loaded-idle target; continue ASR/audio-thread optimisation if that budget is enforced.
2. **Acceptance and benchmarks:** add a committed process-level benchmark harness (`tools/bench` or `--diagnose --bench`) and collect 60 s p50/p95 CPU, memory, wakeup, latency, battery and 30-minute network audits on reference-class hardware (ideally 8 GB RAM); measure GPU-presented frame rate/vsync pacing and run long scroll sessions. Current numbers are single-machine samples and a synthetic CPU frame benchmark.
3. **Interactive and edge-case verification:** live dictation into real editors/browsers/terminals with focus recheck, password-field auto-pause, lock/suspend resume, device loss/hot-plug, live Hugging Face downloads with cancel/resume/corruption, tray icon state variants, hidden-microphone invariants, interactive installer wizard click-through, and screenshot review of every translated language and RTL locale in both themes.
4. **Software signing:** sign the Windows installer and add macOS notarization; review duplicate dependency versions and add SBOM/licence report if required.
5. **macOS and Linux runtime:** finish native backends (overlay, accessibility target/password checks, system watcher, monitor/work-area enumeration, held-modifier inspection, Wayland portals/layer shell), run and fix install/uninstall scripts on real Linux and macOS machines, and collect platform benchmarks. Current scaffolds are built/packaged by CI only.
6. **Translations:** native-speaker review of machine translations, especially long settings hints, errors and low-resource languages, remains welcome through [docs/LOCALIZATION.md](docs/LOCALIZATION.md).
7. **Brand:** no simplified 16 px tray-specific mark was produced; if the 32 px raster derived from the official bitmap proves unclear on specific tray themes, a separately approved simplification decision is needed (never an automatic redraw).
8. **Release process:** moving the published `v0.1.0` tag to the overhaul commit was an explicit maintainer decision so the existing release now carries the rebuilt assets; future changes should use a new semver tag/release rather than moving an existing tag again.

## 10. Privacy note

- The runtime app performs network requests only for user-started model downloads; no telemetry, automatic update checks or runtime translation calls exist.
- Interface catalogs and fonts are local (embedded at build time and loaded from the OS respectively).
- The runtime log contains operational messages (startup/shutdown, microphone, model load and download messages, shortcut conflicts) and does not log audio, partial transcripts or final transcripts. Diagnostic output prints configuration and pack metadata only.
- Test profile config, logs and downloaded models under `%APPDATA%\voice2type\Voice2Type\` are local runtime data and must not be committed.
