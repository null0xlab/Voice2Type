# Changelog

All notable changes to Voice2Type are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses semantic versioning once releases are published. The workspace version is currently `0.1.0` and no release artifacts have been published.

## [Unreleased]

### Added

- Rust workspace with `voice2type-core`, `voice2type-asr`, `voice2type-platform`, `voice2type-ui` and `voice2type-app` (executables `voice2type`, `voice2type-poc` and `voice2type-platform-probe`).
- Windows backend for global shortcuts, clipboard snapshot/restore, direct Unicode and clipboard-paste insertion, target and password-field inspection, non-activating layered overlay host, WTS/power/device watcher and autostart.
- TinyASR integration pinned to vendored commit `ded454fb883c967cbb970a866170ada4b7f85fc9` with model revision `0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239`.
- Language-pack catalog (38 packs plus shared VAD) with compressed and uncompressed SHA-256 verification for the release-gated packs, resumable downloads, cancel, queueing, removal, partial clearing and manual import.
- One-off dictation and continuous listening state machines, energy gate, pre-roll, per-phrase TinyASR sessions, phrase separator, pending/last transcript handling and idle model unload.
- Four-tab settings window (General, Shortcuts, Languages, Appearance) and three-step first-run setup with autostart opt-in and startup resume option.
- Floating microphone host with size, opacity, position memory and live bubble; tray icon, tray menu and hidden-microphone mode.
- Single-instance lock, line-framed local IPC, CLI forwarding (`--settings`, `--quit`, `--action`, `--trigger`, `--autostart`, `--diagnose`, `--autostart-status`, `--version`, `--help`) and bounded operational logging without audio or transcripts.
- M0 evidence reports in `docs/reports/` and a measurement record in `docs/benchmarks/`.
- `cargo xtask lint-comments` comment linter, `deny.toml`, local gate script, Windows CI workflow, Dependabot configuration, issue forms and pull request template.
- Open-source project documentation: dual MIT/Apache-2.0 licence files, NOTICE, README, CONTRIBUTING, CODE_OF_CONDUCT, SECURITY, architecture, privacy, platform support, testing docs, `.editorconfig` and a documentation index.

### Fixed

- Recoverable microphone stream notifications (`Xrun`, real-time scheduling denial and automatic route changes) no longer trigger the false `Microphone disconnected` error, and a real stream failure now closes the capture stream. This fixes dictation failing on the first WASAPI packet with drivers such as Intel Smart Sound Technology.

### Known limitations

- Only the Windows backend is implemented; macOS, Linux X11 and Wayland are not implemented and non-Windows targets are not expected to compile.
- The Bengali short fixture does not match the FLEURS reference exactly in surface form (numerals, spacing and punctuation).
- M1/M2 acceptance matrices, performance/memory/battery/network measurements and release packaging/signing remain to be completed.
- No git repository, release tag or published artifact exists yet.
