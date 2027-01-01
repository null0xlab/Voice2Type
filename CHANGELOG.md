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
- Five-tab settings window (General, Shortcuts, Languages, Interface, Appearance) and three-step first-run setup with autostart opt-in and startup resume option.
- Speech-language switching shortcut (`Ctrl+Alt+L` by default) that works while the microphone is on, cycles installed speech languages and shows the active speech language on the floating microphone and in the tray tooltip/menu.
- Interface localization in all 249 languages from Google Translate's public language list: 244 English keys embedded at build time, runtime OS-language detection, searchable native-name picker, immediate offline switching without restart, right-to-left row layout, system-font discovery at runtime (no bundled fonts) and 60 translated NSIS installer languages. Machine translations are generated at development time and validated for keys and placeholders.
- Original Calliope lyre logo and icon family generated from one SVG geometry (`assets/logo/`, `tools/brand/generate_logo.py`) with documented brand rules, Aegean light/dark palette, WCAG AA contrast tests and shape-plus-colour microphone states.
- Windows per-user NSIS 3 installer with Start Menu shortcut, optional desktop shortcut, uninstaller that preserves user data, executable icon/version resource and 60 installer languages.
- Linux and macOS structural port scaffolds: shared clipboard/injection/hotkeys/autostart modules, fallback platform modules, `.deb`/tarball and `.app`/`.dmg`/`.zip` packaging scripts, and GitHub Actions workflows that run gates and package artifacts.
- Floating microphone host with size, opacity, position memory and live bubble; tray icon, tray menu and hidden-microphone mode.
- Single-instance lock, line-framed local IPC, CLI forwarding (`--settings`, `--quit`, `--action`, `--trigger`, `--autostart`, `--diagnose`, `--autostart-status`, `--version`, `--help`) and bounded operational logging without audio or transcripts.
- M0 evidence reports in `docs/reports/`, performance records in `docs/benchmarks/2027-01-01-windows-x86_64.md` with before/after measurements, and verification notes in `IMPLEMENTATION_LOG.md` and `docs/TESTING.md`.
- `cargo xtask lint-comments` comment linter, `deny.toml`, local gate script, Windows/Linux/macOS CI workflows, a tag-triggered release workflow that builds on each OS and publishes the installer, Linux and macOS packages plus `SHA256SUMS` to GitHub Releases, Dependabot configuration, issue forms and pull request template.
- Open-source project documentation: MIT `LICENSE`, `NOTICE`, README in the reference voice2txt style, CONTRIBUTING, CODE_OF_CONDUCT, SECURITY, architecture, privacy, platform support, localization, brand guide and testing docs.

### Changed

- Replaced the previous generic icon code with the Calliope lyre mark and refreshed the UI with the Aegean palette.
- Reworked the UI host render loop to schedule event-driven repaints (50 ms active, 200 ms visible-idle, 500 ms hidden) and skip UI layout entirely while the settings/setup root window is hidden.
- Reworked the Windows overlay render loop to render at 20 fps while animating, reuse a scratch pixel buffer, block while hidden and poll only while visible or animated.
- Release profile now uses thin LTO, symbol stripping and single codegen unit; the Windows installer packages the stripped release executable and no speech models.
- Project licence simplified to MIT for application code, original artwork and documentation; vendored TinyASR (Apache-2.0) and FLEURS fixtures (CC-BY-4.0) retain their own licences.
- Settings/interface language and speech language are independent settings; config schema 3 adds `interface_language` and `switch_language_shortcut` with in-memory migration from schema 1/2.

### Fixed

- Recoverable microphone stream notifications (`Xrun`, real-time scheduling denial and automatic route changes) no longer trigger the false `Microphone disconnected` error, and a real stream failure closes the capture stream. This fixes dictation failing on the first WASAPI packet with drivers such as Intel Smart Sound Technology.
- Hidden idle CPU dropped from 24.3% to 0.31% of one core, settings-visible idle from ~25% to 5.65%, and one-off listening-with-silence from 186.8% to 30.55% on the verification machine.
- Download worker errors for unknown catalog packs and shared speech-detector failures now pass through the interface translation catalog.
- NSIS language includes are generated as UTF-8 with BOM so non-ASCII and RTL installer strings compile correctly.
- Settings window UI layout no longer runs while hidden, and overlay animation no longer reallocates/copies the pixel buffer every frame.

### Known limitations

- Only the Windows backend is implemented and runtime-verified; macOS and Linux have partial, unverified port scaffolds that compile and package in CI. Linux Wayland capability tiers, portals and layer-shell are not implemented.
- The Bengali short fixture does not match the FLEURS reference exactly in surface form (numerals, spacing and punctuation); Bengali finalization latency remains above the 450 ms target and needs reference-hardware investigation.
- One-off listening silence CPU is 30.55% of one core and loaded continuous silence is 3.4%; a committed benchmark harness, 60-second p50/p95 runs, wakeups, battery and 30-minute network audits remain open.
- The Windows installer is unsigned, and upgrade-in-place/clean-machine uninstall have not been tested. Linux and macOS release assets are structural previews and are not runtime-verified.
- Interface translations are machine-generated and need native-speaker review for quality, especially long hints, errors and low-resource languages.
- Live Hugging Face downloads and full end-to-end dictation into third-party editors/browsers are not yet covered by scripted verification on this machine.
