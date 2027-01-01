# Changelog

All notable changes to Voice2Type are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses semantic versioning. The first public release is [Voice2Type 0.1.0](https://github.com/null0xlab/Voice2Type/releases/tag/v0.1.0) on 2027-01-01.

## [0.1.0] - 2027-01-01

### Added

- Rust workspace with `voice2type-core`, `voice2type-asr`, `voice2type-platform`, `voice2type-ui` and `voice2type-app` (executables `voice2type`, `voice2type-poc` and `voice2type-platform-probe`).
- Windows backend for global shortcuts, clipboard snapshot/restore, direct Unicode and clipboard-paste insertion, target and password-field inspection, non-activating layered overlay host, WTS/power/device watcher and autostart.
- TinyASR integration pinned to vendored commit `ded454fb883c967cbb970a866170ada4b7f85fc9` with model revision `0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239`.
- Language-pack catalog (38 packs plus shared VAD) with compressed and uncompressed SHA-256 verification for the release-gated packs, resumable downloads, cancel, queueing, removal, partial clearing and manual import.
- One-off dictation and continuous listening state machines, energy gate, pre-roll, per-phrase TinyASR sessions, phrase separator, pending/last transcript handling and idle model unload.
- Official Voice2Type logo adopted from the supplied 1024x1024 artwork: byte-for-byte copy in `assets/brand/voice2type-logo.webp`, resampled PNG sizes, `.ico` and `.icns` in `assets/logo/`, embedded in the app window, sidebar, tray, installer and shortcuts. The source is opaque RGB with a white background and no alpha channel; it stays readable at 16 px as a dark-teal badge with the gold emblem, so no simplified tray variant is shipped.
- Native-title-bar settings window with a 240 px sidebar showing the logo, app name and four pages (General, Shortcuts, Languages, Appearance) with line icons. Page titles are 32 px with 32 px padding and 8 px spacing; the Interface language picker is inside General.
- Three-step first-run setup with autostart opt-in (on by default after setup) and startup resume option (off by default).
- Languages page: full-width search, compact rows with thin separators, language names as titles, Installed and Active badges or a Download button with pack size, installed rows first, progress rendered inside the row, and file import/partial cleanup in a secondary menu.
- System (default), Light and Dark themes applied instantly through shared tokens, including `#FAF8F4`/`#FFFFFF`/`#1C1B1A`/`#6B6760`/`#1F4E5F`/`#B08D57` light and `#141517`/`#1D1F22`/`#F2EFE9`/`#A5A29B`/`#6FB3C4`/`#CFA96E` dark palettes, paused `#E0902F`, error `#C2483D` and WCAG AA contrast tests.
- Floating microphone with 32/40/52 px sizes (default 40), drag with position memory, never focusing the target, right-click language menu, and refined states: outlined Idle, filled Listening with waveform and soft pulse ring, Paused with pause icon and Error with warning icon. The live bubble shows "Listening..." with the speech-language badge.
- Tray icon and localized tray menu with Open Settings, Pause Listening, Switch Language, Hide Mic and Quit.
- Speech-language switching shortcut (`Ctrl+Alt+L` by default) that works while the microphone is on, cycles installed speech languages and shows the active speech language on the floating microphone and in the tray tooltip/menu.
- Interface localization in all 249 languages from Google Translate's public language list: 225 English keys embedded at build time, runtime OS-language detection, searchable native-name picker, immediate offline switching without restart, right-to-left row layout, system-font discovery at runtime (no bundled fonts) and 60 translated NSIS installer languages. Machine translations are generated at development time and validated for keys and placeholders.
- Windows per-user NSIS 3 installer with 60 installer languages: "Create a desktop shortcut" component checked by default, Start Menu folder with the app and "Uninstall Voice2Type" entries, Installed apps and Programs and Features registration with name, icon, publisher, version, estimated size and uninstall command, in-place upgrades without duplicate shortcuts or registry entries, and an uninstaller that closes the running app, removes program files, shortcuts, autostart and registry entries, and asks whether to delete downloaded models and settings (`/DELETE_DATA=1` for silent uninstall).
- Linux and macOS `install.sh` and `uninstall.sh` helpers with desktop-entry, icon and autostart cleanup plus an interactive or flag-controlled prompt to delete models and settings.
- Linux and macOS structural port scaffolds: shared clipboard/injection/hotkeys/autostart modules, fallback platform modules, `.deb`/tarball and `.app`/`.dmg`/`.zip` packaging scripts, and GitHub Actions workflows that run gates and package artifacts.
- Single-instance lock, line-framed local IPC, CLI forwarding (`--settings`, `--quit`, `--action`, `--trigger`, `--autostart`, `--diagnose`, `--autostart-status`, `--version`, `--help`) and bounded operational logging without audio or transcripts.
- `crates/voice2type-ui/examples/ui_bench.rs` synthetic interaction benchmark for scrolling, tab switching, resizing and dropdown opening; M0 evidence reports in `docs/reports/`, performance records in `docs/benchmarks/2027-01-01-windows-x86_64.md`, and verification notes in `IMPLEMENTATION_LOG.md` and `docs/TESTING.md`.
- `cargo xtask lint-comments` comment linter, `deny.toml`, local gate script, Windows/Linux/macOS CI workflows, a tag-triggered release workflow that builds on each OS and publishes the installer, Linux and macOS packages plus `SHA256SUMS` to GitHub Releases, Dependabot configuration, issue forms and pull request template.
- Open-source project documentation: MIT `LICENSE`, `NOTICE`, README in the reference voice2txt style, CONTRIBUTING, CODE_OF_CONDUCT, SECURITY, architecture, privacy, platform support, localization, brand guide and testing docs.

### Changed

- First-run defaults: autostart is on after setup; continuous listening and resume-after-startup are both off and dependent options are disabled while their parent is off. Stale `resume_continuous` is cleared when autostart is off.
- Replaced the previous generic icon code with the official supplied Voice2Type artwork and refreshed the UI with the Aegean palette.
- The eframe host now uses fast ticks only while work is active and event-driven deadlines otherwise, eliminating periodic visible/hidden repaint timers; progress bars disable built-in animation. The Windows overlay renders only while visible or animating, reuses a scratch pixel buffer and polls only in those states.
- Checkbox, badge, button and card styling now draws from theme tokens so unchecked boxes stay clearly visible in both themes.
- Release profile uses thin LTO, symbol stripping and single codegen unit; the Windows installer packages the stripped release executable and no speech models.
- Project licence simplified to MIT for application code, original artwork and documentation; vendored TinyASR (Apache-2.0) and FLEURS fixtures (CC-BY-4.0) retain their own licences.
- Settings/interface language and speech language are independent settings; config schema 3 adds `interface_language`, `switch_language_shortcut` and `theme` with in-memory migration from schema 1/2.

### Fixed

- Recoverable microphone stream notifications (`Xrun`, real-time scheduling denial and automatic route changes) no longer trigger the false `Microphone disconnected` error, and a real stream failure closes the capture stream. This fixes dictation failing on the first WASAPI packet with drivers such as Intel Smart Sound Technology.
- Fixed unreadable dark-teal "Active language" text and model file names on dark surfaces, clipped left edges and cards touching window edges, mid-card floating status/install buttons, and nearly invisible unchecked checkboxes.
- Replaced the Languages secondary-menu label that rendered as a missing-glyph box (U+22EF) with a plain `...` label that is present in every interface font.
- Hidden and visible idle CPU now stay near zero without periodic repaints; hidden idle dropped from 24.3% to 0.16% of one core, stationary-pointer settings-visible idle to about 0.21%, and one-off listening-with-silence from 186.8% to 30.55% on the verification machine. The previous visible-idle regression that requested a continuous repaint stream was removed.
- Old local install leftovers were identified: the earlier NSIS build left `%LOCALAPPDATA%\com.guchang233.voice2type` (WebView2 cache) and the shared profile `%APPDATA%\voice2type\Voice2Type` behind, and the previous uninstaller did not remove the autostart value or prompt for profile data; the new uninstaller handles all of these.
- Download worker errors for unknown catalog packs and shared speech-detector failures now pass through the interface translation catalog.
- NSIS language includes are generated as UTF-8 with BOM so non-ASCII and RTL installer strings compile correctly.
- Settings window UI layout no longer runs while hidden, and overlay animation no longer reallocates/copies the pixel buffer every frame.

### Known limitations

- Only the Windows backend is implemented and runtime-verified; macOS and Linux have partial, unverified port scaffolds that compile and package in CI. Linux Wayland capability tiers, portals and layer-shell are not implemented.
- The Bengali short fixture does not match the FLEURS reference exactly in surface form (numerals, spacing and punctuation); Bengali finalization latency remains above the 450 ms target and needs reference-hardware investigation.
- One-off listening silence CPU is 30.55% of one core and loaded continuous silence is 3.4%; a 60-second p50/p95 benchmark suite, wakeups, battery and 30-minute network audits remain open.
- The Windows installer is unsigned, and macOS packages are not notarized. Interactive installer wizard pages were not clicked through; Linux and macOS install/uninstall scripts were syntax-checked only and not run on those systems.
- Interface translations are machine-generated and need native-speaker review for quality, especially long hints, errors and low-resource languages.
- Live Hugging Face downloads, full end-to-end dictation into third-party editors/browsers and the full M1/M2 acceptance matrix are not yet covered by scripted verification on this machine.
