# Voice2Type Implementation Log

- Last updated: 2027-01-01 (local machine date; runtime logs written in UTC use 2026-12-31)
- Authoritative specification: [PLAN.md](PLAN.md) (Phase 1, plan date 2026-12-31)
- Application: Voice2Type, executable `voice2type`, bundle id `dev.voice2type.app`, version `0.1.0`
- Licence: MIT OR Apache-2.0

This log records what was actually built, what was measured, which gates were run and what remains open. It deliberately does not claim results for platforms or acceptance checks that were not executed.

## 1. Status at a glance

| Area | State | Evidence |
| --- | --- | --- |
| Workspace and pinned inputs | Built | 5 workspace crates plus `xtask`; Rust 1.95.0; TinyASR vendored at `ded454fb883c967cbb970a866170ada4b7f85fc9`; model revision `0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239` |
| Windows build and gates | Passing | `cargo fmt`, `cargo xtask lint-comments`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo deny check` all exited 0 on 2027-01-01 |
| M0 proof of concept | Partially accepted on Windows only | `docs/reports/m0-*.json`; see section 5 for the Bengali reference-text gap and the platform coverage gap |
| M1 Windows core alpha | Implemented in the Windows tree; acceptance matrix not fully executed | Code and unit tests exist; see section 6 for verified versus unverified items |
| M2 continuous listening, full settings, lifecycle | Implemented in the Windows tree; acceptance matrix not fully executed | Code and unit tests exist; see section 7 |
| M3 macOS / Linux X11 | Not implemented | No `src/macos` or `src/linux` backends exist; non-Windows builds are not supported by this tree |
| M4 Linux Wayland | Not implemented | No capability tiers, portals, layer-shell host, or `--action` compositor testing |
| M5 release hardening and packaging | Not started | No installers, signing, SBOM, release docs or performance report |
| M6 post-0.1 candidates | Not started | Out of scope for 0.1 |

## 2. Environment used for verification

- OS: Microsoft Windows 11 Pro, version 10.0.26300, build 26300 (x86-64)
- CPU: Intel Core i5-10310U, 4 cores / 8 logical processors
- RAM: 15.73 GB reported by the OS
- GPU: Intel UHD Graphics, driver 31.0.101.2137
- Rust: `rustc 1.95.0 (59807616e 2026-04-14)`, LLVM 22.1.2, host `x86_64-pc-windows-gnu`; `cargo 1.95.0 (f2d3ce0bd 2026-03-21)`
- Rustup toolchain: `1.95.0-x86_64-pc-windows-gnu` (active and default)
- C toolchain: MSYS2 MinGW-w64 GNU toolchain, not MSVC (see deviations in section 4)
- `cargo-deny`: 0.22.3, official `x86_64-pc-windows-msvc` release archive downloaded to a temporary directory; the archive SHA-256 (`244ce1116e926a0c16dec32fffcaac92f6580c14768c8609c3be6861291d724c`) matched the published `.sha256` file, and the extracted `cargo-deny.exe` has SHA-256 `634edbb3b40146edad493c73167f40d39f83635488282b2ee16ce122119b2552`; it is not installed globally on this machine

No macOS or Linux machine was available. Nothing in this log was measured on macOS, Linux X11 or Wayland.

## 3. Workspace and files added

- `Cargo.toml` / `Cargo.lock`: workspace `resolver = "3"`, edition 2024, `rust-version = "1.95"`, pinned TinyASR path dependency, pinned crate versions.
- `crates/voice2type-core`: catalog, config schema 2 and migration, state machines, gate, insertion rules, IPC encoding, position, shortcut model, text assembly.
- `crates/voice2type-asr`: TinyASR wrapper, audio decoding/resampling, download and checksum verification, model store.
- `crates/voice2type-platform`: hotkey manager and Windows backends (autostart, clipboard, injection, input, overlay host, target/UIA inspection, WTS/power/device watcher, window utilities).
- `crates/voice2type-ui`: theme and fonts, onboarding, four-tab settings, shortcut recorder, overlay widget/layout, icons, snapshot views.
- `crates/voice2type-app`: `voice2type` binary with CLI, IPC, single-instance lock, controller, audio thread, ASR worker, download worker, injector, logging, tray, eframe host; plus `poc` and `platform_probe` binaries used for M0 evidence.
- `tools/xtask`: token-aware `cargo xtask lint-comments` checking all workspace Rust files for `//`, `///`, `//!` and `/* */` (including inside nested block comments), while ignoring comment markers inside string, byte-string, C-string, raw-string and character literals.
- `deny.toml`: advisory, licence, ban and source policy.
- `.cargo/config.toml`: `cargo xtask` alias.
- `.gitignore`: ignores build output, downloaded models, packaging output, logs and generated archives.
- `scripts/check-gates.ps1`: runs the full local gate sequence.
- `.github/workflows/windows.yml`: Windows GNU CI workflow running the gates on `windows-latest` with MSYS2 MinGW-w64 and `cargo-deny-action`. Not executed in this session because the directory is not a git repository and has no remote.
- `assets/fonts/NotoSansBengali-Regular.ttf` with `OFL.txt`; icons are generated in code by `voice2type-ui`.
- `tests/fixtures`: four CC-BY-4.0 FLEURS WAV files, `manifest.json`, `README.md`.
- `docs/reports`: M0 evidence JSON files.
- `docs/benchmarks/2027-01-01-windows-x86_64.md`: record of the measurements that exist so far, with missing metrics listed explicitly.
- Open-source project files: `LICENSE-MIT`, `LICENSE-APACHE` (the standard Apache License 2.0 text, copied from the local Cargo registry copy of `serde` and SHA-256 checked against it), `NOTICE`, `README.md`, `CONTRIBUTING.md`, `SECURITY.md`, `CODE_OF_CONDUCT.md` (Contributor Covenant 2.1), `CHANGELOG.md`, and `.editorconfig`.
- Open-source documentation: `docs/README.md` (index), `docs/ARCHITECTURE.md`, `docs/PRIVACY.md`, `docs/PLATFORM_SUPPORT.md`, `docs/TESTING.md`.
- GitHub collaboration templates and automation: `.github/ISSUE_TEMPLATE/bug_report.yml`, `.github/ISSUE_TEMPLATE/feature_request.yml`, `.github/ISSUE_TEMPLATE/config.yml`, `.github/pull_request_template.md`, `.github/dependabot.yml`; `.github/workflows/windows.yml` now also has `workflow_dispatch`, a concurrency group and a 60-minute job timeout.
- No personal contact address, maintainer identity, repository URL or funding link is invented in these files. `SECURITY.md` and `CODE_OF_CONDUCT.md` point to GitHub's private vulnerability reporting and repository profile once a hosting repository exists.

## 4. Deviations from PLAN.md

1. **GNU instead of MSVC toolchain.** The machine has no MSVC build tools, so the workspace is built with `1.95.0-x86_64-pc-windows-gnu` via MSYS2 MinGW-w64. Release artifacts are therefore GNU-linked; M5 packaging must either validate this target or switch to MSVC in CI with the same code and gates.
2. **TinyASR vendored as a workspace-excluded path dependency.** PLAN allowed `cargo vendor` or a mirrored checkout for reproducible offline builds. The pinned commit is copied to `vendor/tinyasr`, excluded from the workspace, and referenced as `tinyasr = { path = "vendor/tinyasr", version = "0.1.0" }`. The version field was added because `cargo deny` rejects path/workspace dependencies without a version as wildcard dependencies.
3. **Controller is synchronous and owned by the eframe `App`.** PLAN described a controller actor. The implementation keeps a `Controller` struct inside `UiHost`, driven by `Controller::tick` at 50 ms and by IPC/hotkey/tray/overlay events; audio, ASR, download and injection work run on their own threads and communicate with the controller over channels.
4. **One eframe root viewport serves both onboarding and settings.** Instead of separate setup and settings windows, a single viewport is hidden or shown and retitled with `ViewportCommand` (`Voice2Type Setup` / `Voice2Type Settings`). The floating microphone and live bubble use a separate native Win32 layered overlay host (`Voice2TypeOverlayHost`), not the eframe viewport.
5. **Raw Win32 modules instead of third-party clipboard/tray helpers where needed.** Clipboard snapshot/restore and the layered no-activate overlay are implemented directly against Win32 in `voice2type-platform/src/windows`. The parent-console attach for CLI output in the GUI-subsystem release binary also uses `windows-sys` directly from `voice2type-app/src/main.rs` under `cfg(target_os = "windows")`, so unsafe Win32 usage is not strictly confined to `voice2type-platform`.
6. **IPC framing and timing.** Commands are encoded as UTF-8 lines; the client appends `\n`, connects with an 800 ms timeout and retries when starting a new instance. The server accepts an optional trailing newline. `Controller::start` now logs `IPC listener unavailable` instead of silently ignoring listener failure. Without the newline and connect timeout the previous client/server pair deadlocked on Windows named pipes.
7. **Hotkey conflict mapping.** `HotkeyManager::register` tries the new hotkey before unregistering the old one; an identical already-registered hotkey for the same action succeeds, while a duplicate chord for another action or a `RegisterHotKey` failure becomes `PlatformError::Conflict`. The UI host maps `PlatformError::Unsupported(reason)` to `ShortcutError::Reserved`.
8. **`--quit` is a distinct CLI variant.** It sends `Quit` when an instance is running and exits 0 when no instance exists; it never launches the app. `--action talk|pause|toggle-mic|next-language|settings` and `--trigger` still start the app with a pending command when needed. `--autostart` with no running instance launches the resident app in-process (it stays running until quit); with the lock already held it exits 0 immediately.
9. **Startup resume scheduling.** `schedule_startup_resume` resets the startup timer so resumed continuous listening starts 2 seconds after launch, including the autostart launch.
10. **Cargo-deny policy.** `deny.toml` allows the licence set actually present in the resolved graph (0BSD, Apache-2.0, Apache-2.0 WITH LLVM-exception, BSD-2-Clause, BSD-3-Clause, BSL-1.0, CC0-1.0, CDLA-Permissive-2.0, ISC, MIT, MIT-0, MPL-2.0, OFL-1.1, Ubuntu-font-1.0, Unicode-3.0, Unlicense, Zlib), denies wildcard dependencies and unknown registries/git sources, and treats duplicate versions as warnings. There are 36 crates with more than one resolved version; this is reported as warnings and should be reviewed at release time.
11. **Workspace metadata.** The placeholder `repository = "https://example.invalid/voice2type"` was removed from `Cargo.toml`; add the real repository URL when one exists. Crate path dependencies now carry `version = "0.1.0"`.
12. **Comment lint is implemented in `xtask` rather than a standalone tool.** `cargo xtask lint-comments` checks all `.rs` files except `target`, `vendor`, `.git`, `node_modules`, `dist` and `artifacts`. It passes on 50 Rust files.
13. **No git repository.** The working directory is not a git repository. No commit, tag, push or publish was performed.
14. **`--autostart-status` added to CLI help.** The argument already existed in the parser and is used by smoke tests; the help text was updated to list it.

## 5. M0 results (Windows x86-64 only)

All numbers come from the checked-in JSON files under `docs/reports/`. They were produced by the `voice2type-poc` and `voice2type-platform-probe` binaries on this machine. They are single-run measurements, not p50/p95 statistics.

### 5.1 Transcribe WAV (`docs/reports/m0-asr-report.json`)

Pinned uncompressed SHA-256 values recorded in the catalog and reports:

| Artifact | Uncompressed SHA-256 | Bytes |
| --- | --- | ---: |
| Bengali pack (`bn.tzf.gz`) | `4ffebaba81f6b29ea4a17e36c7027469b582ef53bd813c640176db3418bb8d04` | 40,115,488 |
| English pack (`en-ru-uk.tzf.gz`) | `78ab8bfdf294829dcc804ec9403283bb9ce4e69483ea59812c49ea5934b7ee69` | 38,257,705 |
| Shared VAD (`silero_vad.onnx.gz`) | `f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31` | 2,204,103 |

These three uncompressed hashes are pinned in `crates/voice2type-core/src/catalog.rs`. The other 36 catalog packs have compressed hashes only (`uncompressed_sha256: None`) and are installed after compressed verification and a model-load check; their uncompressed hash is recorded from the decompressed file at install time.

| Run | Audio s | Load ms | Transcribe ms | RTF | Exact match | Whitespace-normalised match |
| --- | ---: | ---: | ---: | ---: | --- | --- |
| `bn_short` | 6.60 | 400.8 | 1540.1 | 0.2333 | false | false |
| `bn_second` | 13.08 | 393.3 | 3242.1 | 0.2479 | false | false |
| `en_short` | 6.54 | 391.1 | 478.5 | 0.0732 | true | true |
| `en_second` | 7.92 | 388.0 | 672.5 | 0.0849 | false | false |

Observed text differences:

- `bn_short`: expected `বাঁধের উপর 100 ফুট চওড়া একটি জায়গা থেকে জল ছিটকে বেরোচ্ছে।`; output `বাঁধের উপর একশ ফুট চওড়া একটি জায়গা থেকে জল ছিটকে বেরোচ্ছে।`. The output spells out `একশ` instead of the digits `100`, uses a different nukta form in `জায়গা`/`জায়গা`, and ends with a different danda sequence.
- `bn_second`: expected `... কাতালানে নির্দেশ করে কারণ এটি আইন এর মাধ্যমে প্রথম দাপ্তরিক ভাষা হিসাবে প্রতিষ্ঠিত হয়।`; output `... কাতালানের নির্দেশ করে কারণ এটি আইনের মাধ্যমে প্রথম দাপ্তরিক ভাষা হিসেবে প্রতিষ্ঠিত হয়।`. Differences are case endings, spacing around `আইনের`, `হিসেবে`/`হিসাবে`, and final punctuation.
- `en_short`: exact match, including the trailing period.
- `en_second`: expected `The U.N. also hopes ...`; output `The UN also hopes ...`. Only the abbreviation punctuation differs.

**Acceptance gap:** PLAN M0 item 1 asks for a match to the expected Unicode text for the short fixture and correct Bengali conjuncts byte-for-byte. The English short fixture matches exactly. The Bengali short fixture does not exact-match or whitespace-normalise to the FLEURS reference (spelled-out numerals and nukta/punctuation differences), and the saved report does not contain a character-similarity field for transcribe runs. The session-pair report records character-bigram similarity of 0.857 and 0.938 for the two Bengali phrases with no cross-phrase bleed. This is recorded as an open acceptance item, not as a pass. No human review of conjunct correctness beyond the recorded strings was performed in this session.

### 5.2 Per-phrase sessions (`docs/reports/m0-sessions-report.json`)

Configuration: 2000 ms gap, 300 ms pre-roll (16 frames), 900 ms boundary; two fresh sessions per language.

| Pair | Phrase | Session create ms | Finalize ms | Audio ms | Similarity to reference | Similarity to other phrase |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `bn_pair` | 0 | 0.922 | 1723.0 | 6940 | 0.8571 | 0.0597 |
| `bn_pair` | 1 | 1.6364 | 3843.0 | 13880 | 0.9379 | 0.1045 |
| `en_pair` | 0 | 1.6181 | 385.0 | 5500 | 1.0000 | 0.3087 |
| `en_pair` | 1 | 2.1937 | 456.9 | 7900 | 1.0000 | 0.3087 |

- `no_cross_phrase_bleed: true` for both `bn_pair` and `en_pair`.
- Total pair time: 22,100.1 ms Bengali, 13,342.7 ms English.
- Observed performance note: Bengali finalization took 1.7 s and 3.8 s on this machine, above the 450 ms stop-to-finalization target in PLAN section 10.1. That target is a milestone-10 gate, not an M0 gate, but the gap is real and must be measured and remediated before M2 acceptance.

### 5.3 Global shortcut (`docs/reports/m0-platform-hotkey.json`)

- Registered default Talk (`Ctrl+Alt+Space`) and Pause (`Ctrl+Alt+P`); both registrations succeeded.
- A second registration attempt was rejected with `shortcut conflict: Ctrl+Alt+Space is already assigned to Talk`.
- Press and release events were both received. `ok: true`.

### 5.4 Bengali insertion (`docs/reports/m0-platform-clipboard.json`)

The target was the probe's own separate Win32 window (`V2TSpyTargetWindow`, an Edit control), not a third-party editor, browser or terminal.

| Run | Mode | Method | Inserted | Exact text match | Clipboard snapshot complete | Clipboard restored | Custom format restored |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `bn_auto` | auto | ClipboardPaste | yes | yes (60/60 chars) | yes | yes | yes |
| `en_auto` | auto | DirectUnicode | yes | yes (80/80 chars) | yes | yes | yes |
| `en_clipboard` | clipboard | ClipboardPaste | yes | yes (80/80 chars) | yes | yes | yes |

The probe prefilled the target, verified focused-window state before inserting, and rechecked the clipboard after restore. `ok: true`.

### 5.5 Floating microphone focus probe (`docs/reports/m0-platform-overlay.json`)

This probe uses the dedicated Win32 overlay host (`Voice2TypeOverlayHost` + `Voice2TypeOverlayGL`), not an eframe viewport.

- Created layered, no-activate (`WS_EX_NOACTIVATE`), tool-window (`WS_EX_TOOLWINDOW`), topmost, ownerless host: all style checks true.
- Mic pixel and bubble pixel rendered with expected colours; `render_errors: 0`; bubble passed clicks through to the target.
- Focus spy: foreground never changed across show, menu open/close, language selection, bubble click and drag; `foreground_never_changed: true`; `focus_preserved_final: true`.
- Right-click menu and language submenu worked; `language_selected: true`; events were `MenuToggled(true)`, `SelectLanguage("en")`, `MenuToggled(false)`, `DragCommitted`, `LeftClick`.
- Drag moved the window by 80 px; `drag_committed: true`; DPI scale 1.5.
- Overlay disappeared after shutdown. `ok: true`.

### 5.6 No console window (M0 item 4)

- Debug builds keep the console subsystem so CLI output works in a terminal.
- Release builds use `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`. The release binary built on 2027-01-01 has PE subsystem `2` (Windows GUI), not `3` (Console), and GUI launch creates no console window. CLI output still works when stdout is redirected or captured; see section 8.3.

## 6. M1 Windows core alpha: implementation and verification

Implemented in the Windows tree:

- Controller one-off state machine with energy gate, cpal capture, rubato resampling to 16 kHz, streaming TinyASR session, final-only insertion, pending/last transcript, clipboard/direct insertion modes and guarded restore; unit tests cover the state machine, text assembly, gate, config migration and insertion rules.
- Model catalog for 38 packs plus shared VAD, compressed and uncompressed checksum verification, download queue worker with `.part.json` metadata, Range resume, cancel, remove, clear partials, manual import, single-flight queueing and per-row status.
- Tray icon with state variants, menu for continuous/pause/dictation/language/visibility/copy/insert/settings/quit.
- Global shortcuts for all five actions with recording, disabling, reset, candidate validation (including reserved Win-key and F12 rejection) and conflict reporting that keeps the previous registration.
- Floating mic host with 32/40/52 sizes, drag position memory, click behaviour, right-click language submenu, hide option, live bubble, and tray fallback when the host fails.
- Single-instance lock and IPC command channel, CLI forwarding, `--settings`, `--quit`, `--action`, `--trigger`, `--diagnose`, `--autostart-status`, `--version`, `--help`.
- Config schema 2 with atomic saves and invalid-config preservation, autostart management, parent-console attach for release CLI output.

Verified in this session: unit tests, CLI and IPC smoke tests on the debug binary, first-run onboarding completion via the UI, settings window open/close/quit lifecycle, resident autostart launch, clean exit with log line `Voice2Type stopped` and lock release (section 8).

Not verified / not complete for M1 acceptance:

- End-to-end audio-to-insertion flow in a native editor, browser and Windows Terminal.
- Focus spy for the actual app floating mic across click, drag, right-click, menu and bubble.
- Tray state visual/wireframe match to mic state and hidden-mic mode.
- Live Languages-tab download against Hugging Face (search, multi-select queue, visible progress, cancel/resume across restart, corrupt checksum rejection, removal). Download code is unit-tested with synthetic responses only; no network download was run in this session.
- 30-minute offline/no-network operation check after model install.
- Shortcut modifier-held test and per-shortcut registration against real conflicting applications.
- One-off latency and memory record on the reference device (PLAN 10.1 and 10.3); no benchmark binary (`tools/bench`) exists yet.
- A packaged release installer/MSI/ZIP, launch on a clean machine, and signing. The unpackaged release binary itself was built and smoke-tested (section 8.3).

## 7. M2 continuous listening, settings and lifecycle: implementation and verification

Implemented in the Windows tree:

- Continuous mode state machine (`Off`, `Arming`, `Active`, `Paused(user)`, `Paused(auto)`, `Error`), per-phrase sessions with pre-roll, energy gate and phrase separator, target capture at phrase onset with focus recheck before insertion, automatic pause for lock/suspend/password field via the Win32 watcher and UIA probe.
- Four-tab settings window (General, Shortcuts, Languages, Appearance), three-step onboarding (Language, Shortcut and microphone, Startup), immediate saves, live system light/dark palette, bundled Noto Sans Bengali font.
- All five shortcut actions configurable, disableable and resettable; default Talk/Pause bindings; conflict UI; reserved chord rejection.
- Full tray menu, hidden-mic mode with live indicator invariant, idle model unload, audio device hot-plug fallback, startup resume scheduling, `--action` forwarding, bounded log rotation with no audio/transcript logging in the controller paths.

Verified: workspace unit tests (state machine coverage in `voice2type-core`, UI compilation, CLI parsing), IPC smoke tests, config file presence and `--diagnose` output on this machine.

Not verified / not complete for M2 acceptance:

- Scripted execution of all PLAN section 8 edge cases, including user-pause survival across lock/sleep, focus-change pending behaviour, no-indicator continuous refusal and device-loss paths.
- Timing measurements for pause/stop (150 ms), auto-pause (300 ms) and phrase finalization targets.
- 30-minute idle and silent continuous network audits showing zero connections.
- Continuous CPU, memory, wakeup and battery measurements on the reference device; no `docs/benchmarks` full record yet.
- A visually inspected golden-image or screenshot review of the four settings tabs and onboarding steps; only functional window presence and title were checked in this session.

## 8. Gates, builds and smoke tests (2027-01-01)

### 8.1 Gates

Run from `E:\Voice2Type` with `cargo` from `%USERPROFILE%\.cargo\bin` and `CARGO_BUILD_JOBS=2`:

| Gate | Command | Result |
| --- | --- | --- |
| Formatting | `cargo fmt --all -- --check` | exit 0 |
| Comment lint | `cargo xtask lint-comments` | exit 0, `comment lint passed: 50 Rust files checked` |
| Lints | `cargo clippy --workspace --all-targets -- -D warnings` | exit 0; the only warning is the vendored `tinyasr` dead-code warning for field `code0`, which is a dependency and does not fail the workspace lint |
| Tests | `cargo test --workspace` | exit 0; 16 `voice2type` bin tests, 27 `voice2type-asr`, 90 `voice2type-core`, 2 `voice2type-platform`, 4 `xtask`; 0 tests in `voice2type-ui`, `poc` and `platform_probe`; 0 failed |
| Dependencies | `cargo deny check` with `cargo-deny 0.22.3` | exit 0; `advisories ok, bans ok, licenses ok, sources ok`; duplicate-version messages are warnings (36 crates with more than one version) |

`scripts/check-gates.ps1` runs all five steps in order and exits 0 when `cargo-deny` is on `PATH`. Without `cargo-deny` on `PATH` the script fails with an explicit install message rather than skipping the check. The five gates were rerun after adding the open-source documentation and templates on 2027-01-01 (138 tests passed), and again after the microphone stream fix in section 8.4: formatting and comment lint passed on 50 Rust files, clippy exited 0, 139 tests passed (16 + 27 + 90 + 2 + 4), and `cargo deny check` reported `advisories ok, bans ok, licenses ok, sources ok`.

### 8.2 CLI and IPC smoke tests (debug binary)

- `voice2type --version` printed `Voice2Type 0.1.0`.
- `voice2type --help` exited 0; `voice2type --bogus` printed usage and exited 2.
- `voice2type --autostart-status` printed `Autostart is disabled` on this machine.
- `voice2type --diagnose` printed platform, config, data and log paths, onboarding state, active language, mic settings, insertion mode, installed pack count, shared VAD state, instance lock state and autostart entry, ending with `A diagnostic report contains no audio and no transcripts.`
- Launching `voice2type --settings` started the app; a second `--settings` exited 0; `voice2type` with no arguments while running exited 0; `voice2type --autostart` while running exited 0; `voice2type --action talk` exited 0; `voice2type --quit` exited 0 and the app exited with code 0 after logging `Voice2Type stopped`; a second `--quit` with no instance exited 0.
- `voice2type --autostart` with no running instance started a resident process that stayed hidden after completed onboarding and exited cleanly on `--quit` with code 0. `--settings` surfaced the settings window; Win32 window enumeration showed `Voice2Type Settings` (class `Window Class`) while the tray and overlay hosts were also present. (`Get-Process` `MainWindowTitle` reports the overlay host title `Voice2Type` because that is the first visible titled window in the process; the settings window itself is titled correctly.)
- First-run setup was completed during earlier GUI smoke testing on this machine; the test profile under `%APPDATA%\voice2type\Voice2Type\` has `onboarding_complete = true` and `active_language = "bn"`. That profile is user data and is not part of the repository.
- Observed issue: the runtime log showed repeated `Microphone stream error: A buffer underrun or overrun occurred.` entries during debug-build sessions where autostart startup resume was enabled (`resume_continuous = true`), and again in the release-binary smoke test right after a forwarded `--action talk` one-off start followed by quit. The stream stayed usable and shutdown was clean. The cause was identified and fixed in section 8.4.

### 8.3 Release build

`cargo build --release -p voice2type-app --bin voice2type` completed with exit 0 in 13m 24s on 2027-01-01 (the only warning was the same vendored `tinyasr` `code0` dead-code warning). Output: `target\release\voice2type.exe`; after the microphone fix in section 8.4 it was rebuilt incrementally with exit 0 in 2m 32s and is 14,209,024 bytes.

Verified on the release binary:

- PE header: optional-header magic `0x20B` (PE32+), subsystem `2` (Windows GUI). M0 item 4's Windows release no-console requirement is met at the binary level.
- CLI commands via `Start-Process -Wait` with redirected stdout/stderr:
  - `--version`: exit 0, output `Voice2Type 0.1.0`.
  - `--help`: exit 0, usage text present and includes `--autostart-status`.
  - `--bogus`: exit 2, stderr `unknown argument "--bogus"` followed by usage text.
  - `--autostart-status`: exit 0, `Autostart is disabled`.
  - `--diagnose`: exit 0, `Voice2Type 0.1.0`, `Onboarding complete: yes`, `Instance lock: not held`, and the no-audio/no-transcripts footer.
- GUI smoke test with the release binary: launched with `--settings`; the process stayed running; Win32 window enumeration showed the visible settings window (`class=[Window Class] title=[Voice2Type Settings]`) and the overlay host (`class=[Voice2TypeOverlayHost] title=[Voice2Type]`). Forwarded `--settings` exited 0, forwarded `--action talk` exited 0, `--quit` exited 0, the app exited with code 0 and logged `Voice2Type stopped`, and no `voice2type` process remained.
- Note on PowerShell: this build is a GUI-subsystem binary, so directly assigning `& voice2type.exe --version` to a variable in PowerShell does not wait for it and captures nothing; use `Start-Process -Wait` with redirection, or run from a console or via `cmd /c`, for scripted CLI checks. The debug build is a console-subsystem binary and does not have this quirk.
- The runtime log again recorded `Microphone stream error: A buffer underrun or overrun occurred.` several times right after a forwarded `--action talk` one-off start and quit. This was root-caused and fixed in section 8.4.

### 8.4 Microphone disconnect root cause and fix (2027-01-01)

Symptoms: the release app showed `Microphone disconnected` after starting one-off or continuous dictation on this machine, and the runtime log recorded `Microphone stream error: A buffer underrun or overrun occurred.` Windows Voice Typing also failed until Windows Settings -> Privacy & security -> Speech -> Online speech recognition was enabled (that system setting was changed separately from the repository).

System checks found no fault in the Windows audio stack: `Audiosrv` and `AudioEndpointBuilder` were running; the default capture endpoint was `Microphone Array (Intel(R) Smart Sound Technology (Intel(R) SST))` with state ACTIVE and no device problem code; microphone privacy consent was Allow; the capture endpoint was not muted and was at volume 0.43; MME `waveIn` captured continuously for 12 seconds without stalls.

Direct WASAPI shared-mode capture of the default endpoint showed that the first packet after `IAudioClient::Start` carried `AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY` (`flags=0x1`) with a nonzero device position (`devPos=584640`), while subsequent packets had `flags=0x0`. `cpal 0.18.2` skips that flag only when `device_position == 0`, so it reported the first packet as `ErrorKind::Xrun`, whose message is `A buffer underrun or overrun occurred.`. `voice2type` treated every error callback as fatal, cancelled the dictation and displayed `Microphone disconnected`; in continuous mode it also left the stream open. This was reproduced on the release binary by starting one-off dictation with `--trigger` against a focused WinForms text field and observing the same log line immediately.

Fix implemented:

- `crates/voice2type-app/src/audio.rs`: the stream error callback ignores recoverable notifications (`ErrorKind::Xrun`, `ErrorKind::RealtimeDenied`, `ErrorKind::DeviceChanged`) instead of turning them into `StreamError`; real failures still emit `StreamError`. Added unit test `recoverable_stream_errors_do_not_disconnect`.
- `crates/voice2type-app/src/controller.rs`: when continuous mode receives a real stream failure, it now closes the capture stream before showing `Microphone disconnected`, releasing the microphone.

Verification after rebuilding debug and release binaries: launched the release app, focused a WinForms text field, sent `--trigger`, and waited 19 seconds; the app stayed running and the log had no new microphone error (only `Floating microphone host started`). With the same stream active, `Win+H` opened Windows Voice Typing with `Listening...` and no microphone error. `--quit` logged `Voice2Type stopped`, no `voice2type` process remained, and the temporary test window and screenshots were removed. Not covered: speaking a phrase and verifying insertion in this same step, and automated integration testing of real stream start/restart and device loss.

## 9. Remaining work before release

1. Resolve the Bengali short-fixture match gap (numeric/punctuation surface form) and decide whether the FLEURS reference or the product gate needs a documented normalisation rule; record the decision in PLAN.md.
2. Complete the M1 and M2 acceptance matrices on Windows with scripted tests: real target apps, focus spy, tray/mic state checks, live model downloads including cancel/resume/corrupt checksum, edge cases, timing and offline/no-network audits.
3. Measure and remediate performance targets from PLAN section 10, including Bengali finalization latency, memory, CPU, wakeups and battery; add `tools/bench` or `--diagnose --bench` and complete `docs/benchmarks` records with p50/p95.
4. Add Windows integration coverage for microphone stream start, recoverable `Xrun` handling and real device-loss closure; only unit-level classification and manual smoke testing exist now.
5. Implement M3 (macOS and Linux X11) and M4 (Linux Wayland capability tiers); only Windows exists in this tree. Add `src/macos`, `src/linux` and shared traits or document any change to the platform abstraction.
6. Complete M5: Windows MSI and portable ZIP with signing, macOS universal DMG, Linux deb/rpm/tar packages, SBOM/licence report, privacy audit, user documentation (install, permissions, privacy, continuous listening rules, shortcut reference, Wayland tiers, recovery, troubleshooting), upgrade/uninstall and crash/restart tests.
7. Review cargo-deny duplicate versions and licence allowlist, replace the removed workspace repository placeholder when a real URL exists, and run the GitHub Actions workflow once a repository remote exists.
8. Validate or replace the GNU release target for signing and packaging; test the release binary's CLI output and absence of a console window on a clean machine.
9. Add integration test harnesses under `tests/integration` and packaging scaffolding under `packaging/` as described in PLAN section 5.12 once the corresponding platform and M5 work starts.
10. Publish the repository: initialize git, add the real `repository`/`homepage` metadata in `Cargo.toml` and package metadata when the hosting URL is chosen, configure GitHub private vulnerability reporting, enable the issue forms, confirm the GitHub Actions workflow passes remotely, and add a maintainer contact channel to `SECURITY.md`/`CODE_OF_CONDUCT.md` if the repository profile does not provide one. No git repository, commit, tag, push or publication has been created in this session.

## 10. Privacy note

- The runtime app performs network requests only for user-started model downloads; no telemetry or automatic update checks exist in the code.
- The runtime log contains operational messages (startup/shutdown, microphone, model load and download messages, shortcut conflicts) and does not log audio, partial transcripts or final transcripts. Diagnostic output prints configuration and pack metadata only.
- Test profile config, logs and downloaded models under `%APPDATA%\voice2type\Voice2Type\` are local runtime data and must not be committed.
