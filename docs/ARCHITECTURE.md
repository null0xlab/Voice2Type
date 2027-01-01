# Architecture

Voice2Type is a Rust workspace for offline, system-wide voice typing. The Windows backend is the only implemented and verified runtime; macOS and Linux have partial platform module scaffolding and CI packaging workflows, described under [Platform layer](#platform-layer). See [PLATFORM_SUPPORT.md](PLATFORM_SUPPORT.md) for the support matrix and [../PLAN.md](../PLAN.md) for the product specification.

This document describes the code that exists today, including where it deviates from the original plan. Measured results and open acceptance items are tracked in [../IMPLEMENTATION_LOG.md](../IMPLEMENTATION_LOG.md).

## Crate map

| Crate or path | Responsibility | Key dependencies |
| --- | --- | --- |
| `crates/voice2type-core` | Platform-neutral logic: language-pack catalog, config schema 3 and migration, one-off and continuous state machines, energy gate, insertion rules, IPC message model, microphone position rules, shortcut model and validation, text assembly, embedded interface-language catalogs (`i18n`) | `serde`, `toml`, build-time `serde_json` |
| `crates/voice2type-asr` | TinyASR engine wrapper, WAV decode and resampling to 16 kHz, model store and registry, download client with Range resume and SHA-256 verification, gzip decompression | vendored `tinyasr`, `ureq`, `rustls`, `sha2`, `flate2`, `serde` |
| `crates/voice2type-platform` | Global shortcut registration, autostart, shared clipboard/injection orchestration, and per-OS modules: Windows (clipboard snapshot/restore, Unicode and paste injection, target and password-field inspection, layered overlay host, WTS/power/device watcher, window and monitor helpers) and partial Linux/macOS implementations | `global-hotkey`, `clipboard-rs`, `auto-launch`, `egui`, Windows: `egui_glow`, `glow`, `windows`; Linux/macOS: `enigo` |
| `crates/voice2type-ui` | egui presentation: Aegean light/dark palette tokens and System/Light/Dark themes, runtime system-font discovery, official logo textures and line icons, onboarding steps, four-page sidebar settings (General, Shortcuts, Languages, Appearance; Interface language lives in General), shortcut capture, floating microphone and bubble layout/painting, snapshot view models | `egui`, `voice2type-core` |
| `crates/voice2type-app` | Executables and orchestration: CLI, single-instance lock, IPC client/server, controller, audio/ASR/download/injector threads, logging, localized tray, eframe host, Windows resource script (`app.rc`) for the exe icon/version | all workspace crates, `eframe`, `cpal`, `rubato`, `tray-icon`, `interprocess`, `fs4`, `crossbeam-channel` |
| `tools/xtask` | `cargo xtask lint-comments`, a token-aware check that rejects Rust comments outside `vendor/` and build directories | standard library only |
| `tools/i18n` | Development-only localization tooling (`i18n.py`) and NSIS language generator (`gen_nsis_langs.py`) | Python 3.12+ |
| `tools/brand` | `generate_logo.py` copies the supplied official logo into `assets/brand/` and derives PNG sizes, `.ico` and `.icns` by high-quality resampling only | Python 3.12+, Pillow |
| `packaging/` | `windows/` NSIS installer script and generated language includes, `linux/` build, install and uninstall scripts plus desktop entry, `macos/` build, install and uninstall scripts plus Info.plist | NSIS 3, bash, dpkg-deb, hdiutil |
| `locales/` | `languages.json` (249 interface languages) and `ui/*.json` translation catalogs (225 keys), plus `*-keys.txt` extra extraction keys | committed data |
| `assets/brand/` and `assets/logo/` | Official logo source copied byte-for-byte, derived PNG sizes, `.ico` and `.icns` | generated |
| `vendor/tinyasr` | Upstream TinyASR source pinned at commit `ded454fb883c967cbb970a866170ada4b7f85fc9`, excluded from the workspace and consumed as a path dependency | none |

Dependency direction:

```text
voice2type-app ──> voice2type-core
      │        ├──> voice2type-asr ──> voice2type-core
      │        ├──> voice2type-platform ──> voice2type-core, voice2type-ui
      │        └──> voice2type-ui ──> voice2type-core
      └──> cpal, rubato, eframe, tray-icon, interprocess, fs4, ...
```

`voice2type-app` also defines two diagnostic binaries used for M0 evidence: `voice2type-poc` (`src/bin/poc.rs`) and `voice2type-platform-probe` (`src/bin/platform_probe.rs`). They are not used by the resident application.

## Process and lifecycle

A single resident process serves each user profile. The process starts from `crates/voice2type-app/src/main.rs`:

1. Parse CLI arguments with `cli::parse_args`.
2. Handle immediate commands (`--version`, `--help`, `--diagnose`, `--autostart-status`, usage errors) without starting the GUI.
3. For `--quit`, `--settings`, `--action` and `--trigger`, try to forward a fixed IPC command to a running instance. If none is found, `--quit` exits successfully, while the other commands take the single-instance lock and launch the app with a pending command.
4. A plain start opens Settings if another instance is running; otherwise it starts resident. `--autostart` stays quiet when another instance is running, and launches a resident instance when the lock is free.
5. `launch` enables per-monitor DPI awareness, initializes file logging, loads and migrates configuration, sets the interface language, installs runtime fonts, creates one eframe root viewport with the app icon, and constructs `UiHost`.

The profile root remains `%APPDATA%\voice2type\Voice2Type\` (from `directories::ProjectDirs`), so existing user data from earlier Voice2Type builds keeps working after the rename. Config schema 3 adds `interface_language`, a default `Ctrl+Alt+L` switch-language shortcut and the `theme` preference (`system` by default). Loading migrates schema 1/2 in memory (dropping obsolete `overlay*` keys, filling a missing or empty `switch_language_shortcut` with `Ctrl+Alt+L`, filling `interface_language` from the OS language and defaulting `theme` to `system`), normalizes ranges (including clearing `resume_continuous` when autostart is off), and preserves an unparseable file by renaming it to `config.toml.invalid`. Saving writes schema 3 atomically.

The lock is an advisory file lock on `data/voice2type.lock` via `fs4`. The local IPC endpoint name is derived from a hash of the config directory (`voice2type-<16 hex>`), so different user profiles do not share an endpoint. The listener runs on a dedicated `voice2type-ipc` thread and accepts only the seven fixed `IpcCommand` names in `voice2type-core/src/ipc.rs`: `OpenSettings`, `Talk`, `TogglePauseContinuous`, `ToggleMicVisibility`, `NextLanguage`, `Quit` and `Ping`. Messages are UTF-8, capped at 64 bytes, framed with a trailing newline, and answered with `OK` or `ERR`. Clients use an 800 ms connect timeout; a newly started instance retries forwarding briefly.

No arbitrary text, configuration, shortcut chords or file paths cross IPC. If the IPC listener cannot start, the app logs the error and continues running without forwarding; the lock still prevents a second instance.

## UI thread and controller

`UiHost` implements the eframe `App` and owns the `Controller` directly on the UI thread. It is an event-driven state holder, not an actor.

- `UiHost::logic` runs before each frame. It applies any pending startup command, calls `Controller::tick`, drains hotkey, tray and overlay events, handles controller UI requests, updates the overlay and tray state, and intercepts root-window close requests. It has no periodic hidden or visible-idle repaint timer: `Controller::needs_fast_tick` covers an active microphone meter, startup resume, transient messages/errors, in-flight work, non-idle one-off or continuous states and active language rows, and requests a 50 ms `ACTIVE_TICK` only while one of those applies. After fast-tick work stops, a 250 ms settle window (`settle_until`) lets transient UI state finish, after which the app arms `request_repaint_after` only for real deadlines returned by `Controller::next_idle_deadline` (pending-insertion expiry and idle model unload). Hotkeys, IPC, tray, overlay and input events wake the event loop directly.
- `UiHost::ui` returns immediately when the root viewport is hidden (`root_visible == false`) so egui does no layout or painting for the hidden settings/setup window. When visible it renders onboarding or settings and translates the returned `OnboardingAction` or `SettingsAction` values. UI actions mutate `Config`, call `voice2type_core::config::save_to`, and update live subsystems such as interface language, fonts, hotkeys, autostart, overlay placement and the controller.
- One eframe root viewport is reused for Setup (`Voice2Type Setup`) and Settings (`Voice2Type Settings`). It is visible during first-run setup and when Settings is open; after onboarding it is normally hidden. The floating microphone is not an eframe viewport.
- Changing the interface language calls `i18n::set_ui_language`, persists `interface_language`, reinstalls script fonts for the new language, updates the root window title, tray menu/tooltip and overlay model, and repaints. It does not restart the process.

The controller is the coordination point for dictation. Its state includes the loaded model identity, one-off and continuous state machines, audio pre-roll buffers, pending/last transcript, insertion tracking, download status rows, microphone devices and meter level, tray/overlay availability, and the single-instance lock.

## Concurrency and ownership

| Thread or subsystem | Started by | Responsibility |
| --- | --- | --- |
| UI/main thread | eframe | egui rendering, `UiHost`, `Controller::tick`, config persistence, tray state sync, hotkey registration |
| `voice2type-audio` | `controller::Controller::start` via `audio::spawn_audio_service` | Opens the selected or default input device (with fallback), converts audio to 16 kHz mono 20 ms frames, runs the energy gate and meter, forwards frames to the controller over bounded channels |
| `voice2type-asr` | `Controller::start` via `asr_worker::spawn_asr_worker` | Owns the loaded TinyASR model and active session; handles load, begin session with pre-roll, push audio, finish, cancel and unload |
| `voice2type-download` | `Controller::start` via `download_worker::spawn_download_worker` | Serializes pack downloads and local imports, verifies checksums, updates the model store and registry, reports status rows |
| `voice2type-injector` | `Controller::start` via `injector::spawn_injector` | Rechecks the target window and inserts final text on request, so blocking waits and input simulation do not stall rendering |
| `voice2type-ipc` | `Controller::start` via `instance::IpcServer::start` | Accepts local socket connections, parses fixed commands and forwards them to the controller over a channel |
| System watcher thread | `voice2type_platform::SystemWatcher::start` | Windows message-only window for session lock/unlock, suspend/resume, device changes and session ending |
| Overlay host thread | `voice2type_platform::spawn_overlay` | Creates the layered, no-activate, tool-window, topmost overlay host and OpenGL helper window; renders mic/bubble/menu; reads input and emits overlay events |
| Tray | `tray_icon` via `UiHost::setup_tray` | Localized tray icon, tooltip and menu items; events are bridged into the egui context and drained by the UI thread |

The overlay thread's render loop is event-driven. While hidden it blocks on its command channel with no periodic polling. While visible and idle it polls input at 40 ms and renders only when the model is dirty or animating; listening/processing animation renders at 20 fps (`ANIMATION_FRAME_MS = 50`) with a reusable scratch pixel buffer instead of reallocating and scalar-copying every frame. Drag polling is 8 ms.

Shutdown is cooperative. `UiHost::shutdown` tells the controller to stop active capture/session work, then sends shutdown commands to the audio, ASR, injector and download handles and joins their threads through their `Drop` implementations. The overlay handle is consumed and joined, the tray icon is dropped, hotkey handlers are unregistered, the watcher is stopped, and the IPC listener and lock are released when the controller is dropped. The controller logs `Voice2Type stopped` before exit.

## Audio and recognition flow

1. `audio.rs` opens the configured `cpal` input device, falling back to the default device when the chosen one is unavailable. Raw blocks pass through a bounded queue to the audio thread. Recoverable stream notifications (`ErrorKind::Xrun`, `RealtimeDenied`, `DeviceChanged`) are ignored; real failures emit `StreamError`.
2. A `rubato` FFT resampler converts the device rate to 16 kHz mono when needed. Samples are grouped into fixed 20 ms frames (`FRAME_SAMPLES = 320`).
3. `voice2type_core::gate::EnergyGate` classifies each frame as speech or silence using RMS dBFS thresholds and timing windows. `AudioFrame` carries the PCM frame, the RMS value, the gate signal and trailing silence duration.
4. For one-off dictation, the controller starts a session when speech is detected (or immediately when appropriate), streams frames to the ASR worker, stops on the configured silence boundary or explicit stop, and waits for the final transcript before inserting. Partial hypotheses are shown in the live bubble only when live text is enabled.
5. For continuous listening, a small pre-roll ring buffer captures audio before speech onset. Each phrase uses a fresh TinyASR session; a phrase separator is inserted between phrases when `space_between_phrases` is enabled. Phrase boundaries use the configured pause threshold. Target window information is captured at phrase onset and rechecked before insertion.
6. The ASR worker owns the `LoadedModel` and `AsrSession`. The controller chooses the installed pack covering the active language and builds an `EngineConfig` with at most two threads by default and `low_cpu` enabled on machines reporting four or fewer logical processors. Models are unloaded after the configured idle time when nothing is in flight or capturing.

The one-off and continuous rules live in `voice2type-core/src/state.rs` as explicit state machines (`OneOffMachine`, `ContinuousMachine`, `AutoPauseReasons`) so they can be unit-tested without audio hardware or a GUI. They cover push-to-talk versus toggle, minimum hold time, pending transcript capacity/expiry, continuous arming, user and automatic pauses, and retry/error transitions.

## Text insertion and target checks

Final text is sent to the injector thread with the captured `TargetSnapshot`, insertion mode and paste chord.

- `voice2type_core::insertion::choose_method` implements the mode rules: `Direct` always uses Unicode key events, `Clipboard` always uses clipboard paste, and `Auto` uses direct Unicode for ASCII text on Windows and macOS and clipboard paste otherwise. On Windows, a direct Unicode attempt failure in Auto mode can fall back to clipboard paste, and clipboard paste can fall back to direct Unicode when a safe clipboard snapshot is impossible and the mode permits it.
- Before typing or pasting, the injector waits for shortcut modifiers to be released (`MODIFIER_WAIT_MS`), rechecks the target, and rejects targets that are running elevated while Voice2Type is not elevated, or targets in states such as protected/password fields.
- `voice2type-platform` sends `KEYEVENTF_UNICODE` text or the paste chord. Clipboard paste snapshots all clipboard formats up to 64 MiB, writes the transcript as Unicode text, sends Ctrl+V (or the configured alternative), waits for the paste to settle, and restores the snapshot only if the clipboard sequence number still matches the value written by Voice2Type. If another application changed the clipboard in between, restore is skipped. Clipboard formats that cannot be snapshotted safely (for example owner-display formats or an oversized clipboard) cause fallback or failure depending on mode.
- Target inspection on Windows uses Win32 window information plus UI Automation to classify the focused control. Password-field polling during continuous capture and lock/suspend/device events from the system watcher feed automatic pause reasons. Controller messages are stored as English templates and translated for display via `i18n::translate_error`, so blocked/insertion feedback follows the interface language.

## Model catalog, downloads and storage

- `voice2type-core/src/catalog.rs` lists 38 language packs plus the shared Silero VAD. Each entry pins a file name, compressed size and compressed SHA-256. The release-gated packs also pin the uncompressed SHA-256. URLs are built from `MODEL_BASE_URL`, pinned to Hugging Face repository revision `0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239`.
- `voice2type-asr/src/download.rs` downloads with `ureq` over HTTPS (`rustls`). Partial files live under `data/models/partial/` as `<file>.part` with `<file>.part.json` metadata (validator and progress). Resume sends `Range` and `If-Range`; if the server ignores or mismatches the range, the partial is restarted. Downloads check expected size and SHA-256, decompress with `flate2`, verify a pinned uncompressed hash when available, and perform a model-load check before final install.
- Installed files are moved into `data/models/<pack-id>/model.tzf` and `data/models/_shared/silero_vad.onnx`. `installed.json` records pack metadata, source, byte sizes, verification flag and hashes. Registry writes are atomic via a temporary file and rename.
- The download worker queues requested packs, allows cancel (checked during chunked reads), resume after failure or restart, remove, clear partials, and manual import of local `.tzf` or catalog `.tzf.gz` files. Unknown compressed packs must be extracted and imported as `.tzf`, which is registered as a local unverified model after a load check. Download progress is reported to the controller at a bounded rate, with status rows per catalog entry.
- Configuration lives separately in `config/config.toml` with schema 3. See [Process and lifecycle](#process-and-lifecycle) for migration and atomic-save behavior.
- Interface-language data is not stored as files at runtime: `crates/voice2type-core/build.rs` embeds sorted catalogs and the language list in the binary from `locales/languages.json` and `locales/ui/*.json`. See [LOCALIZATION.md](LOCALIZATION.md).

## Platform layer

`voice2type-platform` exports `global-hotkey`-based `HotkeyManager`, `Autostart`, shared clipboard/injection orchestration (`inject.rs`) and a target-OS backend selected with `cfg(target_os = ...)`.

Windows modules live under `src/windows/`:

- `clipboard.rs`: snapshot, Unicode write/read, guarded restore.
- `input.rs`: held-modifier inspection and Unicode/paste key synthesis. Shared insertion orchestration lives in `src/inject.rs` for all platforms.
- `overlay.rs`: Win32 overlay host window (`Voice2TypeOverlayHost`), OpenGL helper window (`Voice2TypeOverlayGL`), egui_glow painter, DIB/layered presentation, mouse capture and drag, right-click language submenu, hit testing and event emission. The host is `WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST`, shows without activation, and switches `WS_EX_TRANSPARENT` for click-through regions.
- `target.rs`: foreground window capture, process executable lookup, elevation checks, UI Automation focus/control-type inspection and password classification, target recheck.
- `watcher.rs`: message-only window for WTS session notifications, power broadcasts and device change notifications.
- `window.rs`: DPI awareness, cursor and monitor enumeration, window rectangles and DPI scale.

Linux and macOS modules live under `src/linux/` and `src/macos/` with the same exported API surface so the workspace compiles and packages in CI:

- Shared/working pieces: clipboard snapshot through `clipboard-rs`, text and paste injection through `enigo` (Cmd+V on macOS, Ctrl+V on Linux), `global-hotkey`, `auto-launch`, and config/UI/core layers.
- Partial or placeholder pieces on those targets: `overlay.rs` returns an error for `spawn_overlay` (the app falls back to tray-only), `target.rs` reports unknown/unavailable accessibility state, `watcher.rs` does not emit system lock/power events, `window.rs` returns fallback monitor geometry, and `input.rs` does not inspect held modifiers. There is no Wayland portal/layer-shell integration.
- These targets are not runtime-verified. Packaging scripts and CI workflows exist under `packaging/linux`, `packaging/macos` and `.github/workflows`; the tag-triggered release workflow attaches the resulting `.deb`/`.tar.gz` and `.dmg`/`.zip` packages to GitHub Releases as unverified preview assets alongside the Windows installer and source archives.

## UI layer

`voice2type-ui` contains no native window management. It exposes snapshot-driven egui functions:

- `theme.rs` defines the Aegean light/dark palette tokens and the System, Light and Dark theme preference applied through `apply_theme_preference`, radius/spacing tokens, WCAG contrast tests, script font discovery using system fonts only (no bundled font files) and complex-script shaping tests (Bengali conjuncts, Devanagari conjuncts, Arabic RTL).
- `onboarding.rs` renders the three steps: language/downloads, shortcut and microphone, startup options.
- `settings.rs` renders the native-title-bar window with a 240 px sidebar (General, Shortcuts, Languages, Appearance), 32 px page padding, the interface-language picker inside General, the Languages search and compact rows with Installed/Active badges and in-row progress, and the Appearance theme and microphone controls.
- `shortcut_input.rs` turns key presses into `voice2type_core::shortcut` chords; validation and conflict display rules live in core.
- `overlay.rs` computes layout and paints the floating microphone, live bubble, language badge, right-click menu and language submenu; both the UI snapshot and native overlay host use the same layout model.
- `icons.rs` embeds the official logo rasters for the window, sidebar and tray and paints the state glyphs (outlined idle, waveform listening, pause bars, warning triangle); static `.ico`/`.icns`/PNG assets in `assets/logo` are derived from `assets/brand/voice2type-logo.webp` by `tools/brand/generate_logo.py`.

The UI renders whatever the controller snapshot reports; it does not read audio, models or clipboard data directly. All visible strings go through `voice2type_core::i18n` helpers.

## Tests and tooling

Workspace unit tests cover the core state machines and pure rules, config migration, i18n lookup/fallback/placeholder rendering and error template matching, ASR audio conversion and download/store behavior (including synthetic loopback HTTP servers), hotkey round trips, CLI parsing, path/IPC naming, UI theme contrast and script shaping, and the comment linter itself. Platform probes and the POC binary produce the M0 evidence JSON files under `docs/reports/`. See [TESTING.md](TESTING.md) for commands, coverage and known gaps.

`cargo xtask lint-comments` is a workspace rule: delivered Rust code must not contain line, doc or block comments. Explain behavior with names, types and Markdown documentation instead.
