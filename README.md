<div align="center">

<img src="assets/logo/png/voice2type-128.png" alt="Voice2Type logo" width="96">

# Voice2Type

**Voice typing that stays local.**

A free, open-source **desktop voice-typing app for Windows** - offline, system-wide dictation with TinyASR, a floating microphone, continuous listening and a fully localized interface.

[![Windows 11 x86-64](https://img.shields.io/badge/Windows-11%20x64-0078D4?logo=windows&logoColor=white)](#platform-support)
[![Rust 1.95](https://img.shields.io/badge/Rust-1.95-000000?logo=rust&logoColor=white)](#build-from-source)
[![Local speech only](https://img.shields.io/badge/Speech-Local%20only-2D6B50)](#privacy)
[![Interface languages](https://img.shields.io/badge/Interface-249%20languages-1F4E5F)](#languages)
[![CI](https://github.com/null0xlab/Voice2Type/actions/workflows/windows.yml/badge.svg?branch=main)](https://github.com/null0xlab/Voice2Type/actions/workflows/windows.yml)
[![Release](https://img.shields.io/github/v/release/null0xlab/Voice2Type)](https://github.com/null0xlab/Voice2Type/releases/latest)
[![License: MIT](https://img.shields.io/badge/License-MIT-green.svg)](LICENSE)

[Quick Start](#quick-start) · [Features](#why-voice2type) · [Shortcuts](#shortcuts) · [Languages](#languages) · [Documentation](#documentation) · [Contributing](CONTRIBUTING.md)

</div>

## Why Voice2Type

- **Truly local dictation.** Speech recognition runs on your machine with TinyASR and downloaded language packs. Audio and transcripts never leave the device, and there is no telemetry, analytics or automatic update check.
- **Two ways to dictate.** Use **one-off dictation** for a quick sentence, or turn on **continuous listening** for long writing sessions with per-phrase recognition, automatic pre-roll and an optional phrase separator.
- **A microphone that stays out of your way.** The floating microphone never steals focus, can be dragged anywhere, remembers its position, shows your active speech language and offers a right-click language menu. Prefer no floating button? Hide it and keep a tray-only indicator.
- **Speaks the languages you do.** Choose from 38 TinyASR language packs, download only the ones you need, and switch the dictation language at any time with **Ctrl + Alt + L** - even while the microphone is listening. The floating mic and tray show the active speech language.
- **An interface in your language.** Pick any of **249 interface languages**, including right-to-left scripts, from a searchable native-name list. Interface translations are embedded in the app, work offline, apply immediately without a restart and fall back to English when a string is missing.
- **Designed, not assembled.** The Aegean palette, WCAG AA contrast, shape-and-colour microphone states, the official Voice2Type logo and minimal, cheap motion are shared across the floating mic, tray, onboarding and settings window.
- **Looks right in any light.** Follow the system theme or choose Light or Dark in **Settings → Appearance**; the choice applies instantly through shared colour tokens with WCAG AA contrast.
- **Small and fast.** Release builds use thin LTO and symbol stripping; the Windows installer is about 8 MB and never bundles speech models. See [Performance and size](#performance-and-size).

## Quick Start

### Download a release

All installers are published on [GitHub Releases](https://github.com/null0xlab/Voice2Type/releases/latest) together with checksums (`SHA256SUMS`) and GitHub's automatically attached source-code archives. The [Actions](https://github.com/null0xlab/Voice2Type/actions) tab keeps CI build artifacts for testing, but Releases is the place to download and install.

| Platform | Release asset(s) | Status |
| --- | --- | --- |
| Windows 11 x86-64 | `Voice2Type-Setup-0.1.0.exe` | **Implemented and runtime-verified.** Per-user installer, 60 installer languages, no bundled speech models. |
| Linux x86-64 | `Voice2Type-0.1.0-amd64.deb`, `Voice2Type-0.1.0-linux-amd64.tar.gz` | **Preview scaffold, not runtime-verified.** Built on Ubuntu CI; overlay, target checks and system watcher are incomplete. |
| macOS | `Voice2Type-0.1.0.dmg`, `Voice2Type-0.1.0.zip` | **Preview scaffold, not runtime-verified.** Ad-hoc signed only, not notarized; overlay, target checks and system watcher are incomplete. |
| Source code | `Source code (zip)`, `Source code (tar.gz)` on the release page | Full repository snapshot for the release tag; use `git clone` for history. |

### Install on Windows (recommended)

1. Download `Voice2Type-Setup-0.1.0.exe` from the [Releases](https://github.com/null0xlab/Voice2Type/releases/latest) page and run it. It installs for your user account into `%LOCALAPPDATA%\Programs\Voice2Type`; administrator rights are not required. The installer asks for your language from 60 translated NSIS languages. It creates a Start Menu folder with the app and an Uninstall entry, offers a checked-by-default desktop shortcut, and registers Voice2Type in Windows Settings > Apps and in Programs and Features.
2. On first launch the three-step setup opens:
   - **Language:** choose your dictation language, select one or more TinyASR packs and wait for them to download and verify.
   - **Shortcut and microphone:** test the microphone, confirm or change the Talk shortcut and choose the floating mic size.
   - **Startup:** Voice2Type starts when you sign in by default; continuous listening and resume-after-startup are off by default and depend on autostart being on.
3. Put the cursor into any text field and press **Ctrl + Alt + Space** (or click the floating microphone) and start speaking.

> **Installer notes.** The installer is not code-signed yet, so Windows SmartScreen may ask you to confirm. Upgrades replace the previous version in place without creating duplicate shortcuts or registry entries. Uninstalling closes the running app, removes the program files, desktop and Start Menu shortcuts, the autostart entry and the registry entries, then asks whether to also delete downloaded models and settings (silent uninstall accepts `/DELETE_DATA=1` or keeps them by default). The installer can be built locally with `powershell -NoProfile -ExecutionPolicy Bypass -File packaging\windows\build.ps1` (requires `makensis` on `PATH`).

### macOS and Linux (not yet supported)

The release page includes `.deb`/`.tar.gz` packages for Linux and `.dmg`/`.zip` packages for macOS so the shared port scaffold can be tried, but these are **unverified developer previews**, not supported dictation runtimes. The repository also ships install and uninstall scripts for manual/source installs:

```bash
# Linux: build, install for the current user and uninstall
packaging/linux/build.sh
packaging/linux/install.sh                                  # optional: --prefix=DIR --desktop-shortcut
packaging/linux/uninstall.sh                                # optional: --prefix=DIR --delete-data|--keep-data

# macOS: build, install and uninstall
packaging/macos/build.sh
packaging/macos/install.sh                                  # optional: --source=PATH --dest=PATH
packaging/macos/uninstall.sh                                # optional: --app=PATH --delete-data|--keep-data
```

The uninstallers stop the app, remove program files, application/desktop entries and autostart files, and in an interactive terminal ask whether to delete downloaded models and settings; `--delete-data` or `--keep-data` answers that question for scripts. The floating overlay, accessibility target checks, password-field detection and system watcher are not implemented on those platforms. See [Platform Support](#platform-support), [docs/PLATFORM_SUPPORT.md](docs/PLATFORM_SUPPORT.md) and the [v0.1.0 release notes](docs/releases/0.1.0.md).

### Build from source

Requirements:

- Windows 11 x86-64 (Windows 10 is untested)
- Rust `1.95.0` via rustup; `rust-toolchain.toml` selects `1.95.0-x86_64-pc-windows-gnu`
- MSYS2 MinGW-w64 GNU toolchain for linking (`windres` is used for the app icon and version resource)
- Optional: NSIS 3 (`makensis`) to build the installer
- Optional: `cargo-deny` 0.22.x on `PATH` for the dependency gate

```powershell
git clone https://github.com/null0xlab/Voice2Type.git
cd Voice2Type
cargo build --release -p voice2type-app --bin voice2type
.\target\release\voice2type.exe
```

Build the installer:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File packaging\windows\build.ps1
# -> dist\windows\Voice2Type-Setup-0.1.0.exe
```

The first launch is a normal (non-autostart) launch and opens Setup when onboarding is incomplete. Settings reopen from the tray, the microphone right-click menu, the Open settings shortcut or `voice2type --settings`. A language pack and the shared speech detector must be installed from the Languages tab (or imported locally) before dictation can run.

## Two Microphone Modes

| Mode | Best for | Behaviour |
| --- | --- | --- |
| **One-off dictation** | A sentence or short paragraph | Press the Talk shortcut or click the mic, speak, and Voice2Type stops on the configured silence timeout (or when you press Talk again) and inserts the final transcript. |
| **Continuous listening** | Long writing sessions | Stays ready until you stop. Each phrase uses a fresh TinyASR session with pre-roll, inserts a phrase separator when enabled, and re-checks the target before inserting. Auto-pauses on password fields, lock or suspend. |

The floating microphone is a small round button (32, 40 or 52 px, default 40), draggable, never takes keyboard focus and can be hidden. Its states use **shape and colour**: idle is outlined, listening is filled with a waveform and a soft pulse ring, paused shows pause bars and error shows a warning triangle. While listening, a bubble above the mic shows "Listening..." and the active speech-language badge. The tray menu contains Open Settings, Pause Listening, Switch Language, Hide Mic and Quit.

## Shortcuts

| Action | Default | Notes |
| --- | --- | --- |
| Talk (one-off dictation) | **Ctrl + Alt + Space** | Configurable, can be disabled or reset |
| Pause / resume continuous listening | **Ctrl + Alt + P** | Keeps the model loaded while paused |
| Switch dictation language | **Ctrl + Alt + L** | Works while the microphone is on; cycles installed speech languages |
| Toggle microphone visibility | Unassigned | Suggested: Ctrl + Alt + H |
| Open settings | Unassigned | Suggested: Ctrl + Alt + Comma |

Record shortcuts in **Settings → Shortcuts**. Reserved Windows chords (F12, Super key combinations) and duplicates are rejected; a conflicting shortcut keeps its previous binding. The active speech language is always shown on the floating microphone badge and in the tray tooltip and menu.

## Languages

Two language settings are deliberately independent:

- **Interface language** - any of **249 languages** from Google Translate's public language list, shown by native name with search and OS-language detection on first run. Choose it in **Settings → General** (or the setup language step); it applies immediately across onboarding, settings, tray, overlay, tooltips, window titles and error messages. Translations are embedded at build time, so switching works offline. Right-to-left languages use RTL row layout, and complex scripts use fonts loaded from the operating system at runtime instead of bundled font files. The Windows installer includes 60 translated NSIS languages.
- **Dictation language** - 38 TinyASR language packs (some cover several languages). Only installed packs can be chosen; downloading is per pack from the Languages tab and verified by SHA-256. Interface language never implies speech recognition support.

Machine translations are generated at development time and committed under `locales/ui/`. Missing keys fall back to English. See [docs/LOCALIZATION.md](docs/LOCALIZATION.md) for the catalog format, placeholder validation, regeneration commands and how to contribute translation corrections.

## Privacy

- **Local processing.** Speech recognition runs on-device with TinyASR. Audio, partial hypotheses and transcripts are handled in memory only; Voice2Type never writes them to disk or to the runtime log.
- **Network only when you ask.** The only network requests are model-pack and shared-VAD downloads explicitly started by you, to the pinned Hugging Face revision `0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239` over HTTPS, verified against SHA-256 hashes before install. There is no telemetry, crash upload or update check.
- **Clipboard caveat.** Clipboard-paste mode (used automatically for non-ASCII text and for all text in Clipboard mode) briefly puts the transcript on the system clipboard and then restores the previous contents if nothing else changed it. Use Direct mode or ASCII text in Auto mode to avoid the clipboard.
- **Diagnostics are safe to share after review.** `voice2type --diagnose` prints paths, configuration and pack metadata only; it contains no audio or transcripts. Review the log before posting it publicly.

Full details of files, logs, IPC and clipboard behaviour are in [docs/PRIVACY.md](docs/PRIVACY.md).

## Local Data

Runtime state lives per user under `%APPDATA%\voice2type\Voice2Type\`:

- `config\config.toml` - settings (schema 3; older schema 1/2 files are migrated in memory/preserved, and schema 3 adds `interface_language` and the default `Ctrl+Alt+L` language shortcut)
- `data\models\` - installed packs, shared VAD, partial downloads and `installed.json`
- `data\logs\voice2type.log` - operational log, rotated at 1 MiB to `voice2type.log.old`
- `data\voice2type.lock` - single-instance lock

Downloaded models and local runtime data are ignored by `.gitignore`; do not post them in issues. The installer leaves this folder in place unless you answer Yes to the uninstall question about deleting downloaded models and settings.

## CLI Options

```text
voice2type                Start, or open Settings if already running
voice2type --autostart    Quiet resident start for sign-in autostart
voice2type --action talk|pause|toggle-mic|next-language|settings
voice2type --trigger      Alias for --action talk
voice2type --settings     Open Settings in the running instance
voice2type --quit         Ask the running instance to quit
voice2type --version      Print the version
voice2type --diagnose     Print local diagnostics without transcripts
voice2type --autostart-status
voice2type --help
```

With no running instance, `--autostart` launches the resident app and stays running until `--quit` (or the tray/menu Quit item). With an instance already running, it exits 0 immediately. Exit codes are 0 for success, 1 for a runtime failure and 2 for a usage error. The release build is a Windows GUI-subsystem executable with no console window; capture its CLI output with `Start-Process -Wait` and redirected streams, or run it from `cmd.exe`/a console host.

## Performance and Size

The reported "228 MB" was the unstripped **debug** executable (`target\debug\voice2type.exe`). The release profile (thin LTO, `strip = true`, `codegen-units = 1`) produces an executable of 18,267,136 bytes (18.27 MB) and the NSIS installer compresses it to 7,994,288 bytes (7.99 MB) - well under the 20 MB target. Speech models are never included in the installer; they are downloaded separately on request.

Measured before/after improvements on Windows 11 x86-64 (details, method and limitations in [docs/benchmarks/2027-01-01-windows-x86_64.md](docs/benchmarks/2027-01-01-windows-x86_64.md)):

| Measurement | Before | After |
| --- | ---: | ---: |
| Startup to first window | ~131.5 ms | median 91 ms (range 43-124 ms over 5 runs) |
| Hidden resident idle, one core | 24.3% | 0.16% (30 s); 0.36% mean over 3 x 10 s (range 0.16-0.62%) |
| Settings window open and idle, one core | ~25% | 0.21% mean over 3 clean 10 s windows (range 0.00-0.47%) |
| One-off listening with silence, one core | 186.8% | 30.55% (unchanged by the UI work) |
| Hidden idle working set / private | ~85.7 MB / 40.8 MB | 81.4 MB / 40.2 MB |
| Languages scroll, frame CPU mean / p95 | 1.30 ms / 1.73 ms | 0.56 ms / 0.93 ms |
| Switch sidebar tabs, frame CPU mean / p95 | 0.62 ms / 1.33 ms | 0.42 ms / 0.89 ms |
| Resize Languages page, frame CPU mean / p95 | 2.92 ms / 4.70 ms | 0.64 ms / 0.72 ms |
| Open Languages secondary menu, frame CPU mean / p95 | 1.16 ms / 1.86 ms | 0.45 ms / 0.55 ms |

Fixes behind these numbers: the eframe host now repaints only on events, fast ticks while work is active (a 50 ms tick, with a 250 ms settle window after it stops), or real deadlines (pending-insertion expiry and idle model unload); there are no periodic hidden or visible-idle repaint timers. The hidden root skips UI layout entirely, progress bars disable built-in animation, and the Windows overlay renders animation at 20 fps, reuses scratch buffers, blocks while hidden and polls at 40 ms only while visible or animated. `crates/voice2type-ui/examples/ui_bench.rs` is a repeatable synthetic egui frame-time benchmark for idle rendering, scrolling, tab switching, resizing and opening the secondary menu; all measured p95 interaction frame CPU times are at or below 1.0 ms, well inside the 16.7 ms budget for 60 fps, and the real process does not render frames while idle. The redesigned General page renders at 0.88 ms mean / 1.00 ms p95 in that synthetic test versus 0.24 / 0.33 ms for the sparser old page; this regression is disclosed in the benchmark record. Streaming Bengali/English speech-to-text latency was not modified; the recorded single-run M0 numbers remain in the benchmark record.

## Platform Support

| Platform | Status |
| --- | --- |
| Windows 11 x86-64 | **Implemented and verified** on Windows 11 build 26300 with the GNU toolchain: gates, release build, installer install/run/uninstall and manual app checks |
| Windows 10 x86-64 | Not tested |
| Windows on ARM64 | Not implemented or tested |
| macOS (arm64 / x86-64) | **Partial port / unverified.** Platform module scaffolding (clipboard, enigo text/paste injection, global hotkeys, autostart, fallback monitor info, eframe UI, localization) and packaging/CI workflow exist, but the floating overlay, accessibility target checks, password-field detection and system watcher are not implemented. Not a supported runtime yet. |
| Linux X11 / Wayland | **Partial port / unverified.** Same shared scaffolding as macOS plus clipboard-rs/enigo dependencies and `.deb`/tarball packaging in CI. No X11/Wayland overlay, focus or target inspection, portals or layer-shell host exist. Not a supported runtime yet. |

Windows is the only runtime that has been tested by the maintainers. Linux and macOS are built and packaged by CI and attached to GitHub Releases as structural port previews; see [docs/PLATFORM_SUPPORT.md](docs/PLATFORM_SUPPORT.md) for the exact feature matrix and known gaps.

## Troubleshooting

- **No speech recognition / "No model for this language".** Install a TinyASR pack covering the active speech language in **Settings → Languages** (or **Setup → Language**). Interface language does not install speech models.
- **Microphone shows disconnected.** Recoverable Windows audio notifications (for example Intel Smart Sound Technology's first-packet `Xrun`) no longer disconnect the app. Check the microphone in **Settings → General → Test microphone** and confirm Windows microphone privacy access is enabled for desktop apps.
- **Insertion is blocked.** Voice2Type refuses to type into password fields and into windows running as administrator while Voice2Type itself is not elevated; the status message tells you which case applied. Run Voice2Type elevated or use a standard window.
- **A shortcut does nothing.** Another app may own the chord. Open **Settings → Shortcuts** to see the conflict and choose another binding; duplicate and reserved chords are rejected.
- **Text in some scripts renders as boxes.** Voice2Type loads system fonts at runtime; install the matching OS language font pack (for example Nirmala UI/Noto for Indic scripts or the CJK/Arabic font features for your Windows edition) and restart the app.
- **SmartScreen warns about the installer.** The installer is not code-signed; choose **More info → Run anyway**, or build it yourself from this repository.
- **Unsigned release status.** Release installers are published on [GitHub Releases](https://github.com/null0xlab/Voice2Type/releases/latest) but are not code-signed. The Windows installer is the supported asset; Linux and macOS assets are unverified port previews.

## Documentation

| Guide | What you will find |
| --- | --- |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | Crates, runtime threads, data flow, storage and tooling |
| [docs/PRIVACY.md](docs/PRIVACY.md) | What is processed in memory, written to disk, sent over the network and kept off limits |
| [docs/PLATFORM_SUPPORT.md](docs/PLATFORM_SUPPORT.md) | Feature-by-feature platform status and limitations |
| [docs/TESTING.md](docs/TESTING.md) | Gates, unit coverage, smoke checks and verification results |
| [docs/LOCALIZATION.md](docs/LOCALIZATION.md) | Interface translation catalogs, validation, installer languages and contributor corrections |
| [docs/BRAND_GUIDE.md](docs/BRAND_GUIDE.md) | Official logo, derived assets, Aegean palette, state icons and usage rules |
| [docs/benchmarks/](docs/benchmarks/) | Dated measurement records with methods and missing metrics |
| [PLAN.md](PLAN.md) | Product, architecture, privacy and milestone specification |
| [IMPLEMENTATION_LOG.md](IMPLEMENTATION_LOG.md) | What is actually built, measured, verified and still open |
| [CHANGELOG.md](CHANGELOG.md) | Release history and known limitations |
| [CONTRIBUTING.md](CONTRIBUTING.md) | Development workflow, gates, project principles and review process |
| [SECURITY.md](SECURITY.md) | Private vulnerability reporting |
| [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) | Community expectations |

## Contributing

Contributions, bug reports, translation corrections and platform work are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) before opening a pull request, follow the [Code of Conduct](CODE_OF_CONDUCT.md), and use the issue forms for bugs and feature requests. Delivered Rust code must stay free of inline comments (`cargo xtask lint-comments`), formatted and clippy-clean. Translation fixes can be made directly in `locales/ui/<code>.json`; see [docs/LOCALIZATION.md](docs/LOCALIZATION.md).

If Voice2Type helps you, consider starring the repo and sharing it: #VoiceTyping #SpeechToText #LocalAI #Accessibility #Rust

## Credits and License

Voice2Type application code, documentation and the official Voice2Type logo assets are licensed under the **MIT License** - see [LICENSE](LICENSE).

- Speech recognition: [TinyASR](https://github.com/TelegramMessenger/TinyASR) is vendored at commit `ded454fb883c967cbb970a866170ada4b7f85fc9` under Apache-2.0; model packs are downloaded separately from the pinned Hugging Face revision and retain their upstream Apache-2.0 licence.
- Test audio fixtures: Google FLEURS `dev` split under CC-BY-4.0; see [tests/fixtures/README.md](tests/fixtures/README.md).
- Interface fonts: not bundled; loaded from system fonts at runtime.
- Third-party Rust crates retain their own licences; the full attribution summary is in [NOTICE](NOTICE) and the dependency policy in `deny.toml`.

MIT © [null0xlab](https://github.com/null0xlab)
