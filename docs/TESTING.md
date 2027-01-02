# Testing and verification

This page explains how to run the automated gates, what the unit tests cover, and which manual checks and known gaps exist. Windows is the only runtime verified by the maintainers; see [PLATFORM_SUPPORT.md](PLATFORM_SUPPORT.md). For recorded results from the last verification session, see [../IMPLEMENTATION_LOG.md](../IMPLEMENTATION_LOG.md) and [benchmarks/](benchmarks/).

## Automated gates

From the repository root on Windows with Rust `1.95.0-x86_64-pc-windows-gnu`, an MSYS2 MinGW-w64 linker and `cargo-deny` 0.22.x on `PATH`:

```powershell
cargo fmt --all -- --check
cargo xtask lint-comments
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
python tools\i18n\i18n.py validate
```

or run the script:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\check-gates.ps1
```

`scripts/check-gates.ps1` stops at the first failure and throws if `cargo-deny` is missing instead of silently skipping it.

GitHub Actions runs four workflows:

- `.github/workflows/windows.yml` runs formatting, comment lint, clippy, tests and `cargo deny check` (installed with `taiki-e/install-action`) on `windows-latest` with MSYS2 MinGW-w64, builds the release executable and NSIS installer, and uploads `Voice2Type-Windows`.
- `.github/workflows/linux.yml` installs GTK3, AppIndicator, ALSA, xdo, pkg-config, `rpm` and Noto fonts, sets `RUSTUP_TOOLCHAIN=1.95.0` to override the Windows-only `rust-toolchain.toml`, runs formatting, comment lint, clippy and the full test suite (including the 249-language native-name glyph check) on Ubuntu 24.04 for x86-64 and arm64, then packages `.deb`, `.rpm` and `.tar.gz` artifacts. For the 0.1.0 revision this workflow passed on both architectures; it is build and test coverage only, not Linux runtime verification.
- `.github/workflows/macos.yml` sets `RUSTUP_TOOLCHAIN=1.95.0` to override the Windows-only `rust-toolchain.toml`, runs formatting, comment lint, clippy and the full test suite on `macos-latest`, then packages the universal `.dmg` and `.zip` artifacts. For the 0.1.0 revision this workflow passed; it is build and test coverage only, not macOS runtime verification.
- `.github/workflows/release.yml` runs on `v*` tag pushes, builds the Windows installer, Linux `.deb`/`.rpm`/`.tar.gz` for x86-64 and arm64 and the macOS universal `.dmg`/`.zip` on their native runners, generates `SHA256SUMS`, and uploads or replaces them on the GitHub Release together with GitHub's source-code archives. Release notes live in `docs/releases/<version>.md`.

### What each gate enforces

| Gate | Purpose |
| --- | --- |
| `cargo fmt --all -- --check` | Canonical Rust formatting |
| `cargo xtask lint-comments` | No line, doc or block comments in Rust files outside `vendor/` and build directories; comment markers inside string, byte-string, C-string, raw-string and character literals are ignored |
| `cargo clippy --workspace --all-targets -- -D warnings` | Workspace lints including tests and binary targets; the vendored TinyASR crate is excluded from the workspace, so its own dead-code warning does not fail this gate |
| `cargo test --workspace` | Unit tests across all workspace crates |
| `cargo deny check` | Advisory, licence, duplicate-version, wildcard and source policy from `deny.toml` |
| `python tools/i18n/i18n.py validate` | Source keys match `locales/ui/en.json`; every locale has the same keys, non-empty values and identical placeholder sets |

`deny.toml` allows the licence identifiers present in the resolved graph, denies wildcard dependencies and unknown registries or git sources, and treats multiple versions as warnings. `cargo deny check` requires network access to refresh the RustSec advisory database unless it is cached. `tools/i18n/i18n.py` and `tools/brand/generate_logo.py` are development tools; `validate` runs offline.

## Unit test coverage

At the 2027-01-01 verification run, `cargo test --workspace` passed **152 tests**: 16 in the `voice2type` binary, 27 in `voice2type-asr`, 97 in `voice2type-core`, 2 in `voice2type-platform`, 6 in `voice2type-ui` and 4 in `xtask`. The `voice2type-poc` and `voice2type-platform-probe` diagnostic binaries have no automated tests of their own.

- **`voice2type-core`**: catalog and coverage rules; config schema 3 defaults, round-trip, schema 1/2 migration, invalid-config preservation and normalization; energy gate and RMS behavior; insertion method/paste chord rules and terminal matching; IPC encoding/parsing and size limits; microphone position clamping; shortcut parsing, rendering, validation, reserved chords and defaults (including `Ctrl+Alt+L` switch language); one-off and continuous state machines, pending capacity/expiry, pause/resume and language switching; text assembly and phrase separators; interface language table, key/placeholder parity, tag normalization, lookup fallback and OS-to-speech mapping.
- **`voice2type-asr`**: WAV parsing/encoding and resampling; model store registry, SHA-256 helpers and atomic writes; download client behavior against local synthetic HTTP servers, including Range/If-Range resume, server-ignoring-range reset, size mismatch, checksum rejection, cancellation, gzip decompression and install flows; engine wrappers where testable without real model files.
- **`voice2type-platform`**: global shortcut representation round-trips; Windows-only OS behavior is mostly covered by the probes below rather than unit tests.
- **`voice2type-ui`**: Aegean token values match the brand specification; text pairs meet WCAG AA contrast; state glyphs meet contrast on every state color; idle/listening/paused/error state colors differ; complex scripts shape with runtime system fonts (Bengali and Devanagari conjuncts); Arabic words are placed in visual RTL order.
- **`voice2type-app`**: CLI argument parsing and help text, path and IPC endpoint naming, download worker row initialization and ID sanitization, plus controller-local tests in the binary target.
- **`xtask`**: the comment linter's tokenizer rules, including comment markers inside literals and nested block comments.

Add tests next to the behavior you change. Pure rules belong in `voice2type-core`; download/store behavior can use loopback test servers; Windows probes and manual steps are for behavior that needs a desktop session. Locale changes are checked with `python tools/i18n/i18n.py validate` and, when installer strings change, `python tools/i18n/gen_nsis_langs.py`.

## Installer verification

Built with NSIS 3.13 using `makensis /V2 packaging\windows\voice2type.nsi` from the repository root after `cargo build --release`. The installer is written to `dist\windows\Voice2Type-Setup-0.1.0.exe` and is ignored by git. The latest verification (2027-01-02 second UI pass; artifact sizes and wizard details below supersede the 2027-01-01 pass) covered:

- **Artifact:** 8,360,285 bytes (8.36 MB, well under the 20 MB target); the embedded release executable is 19,269,120 bytes (19.27 MB). Previously 7,994,288 and 18,267,136 bytes. A 7z listing shows only the NSIS plugin payload under `$PLUGINSDIR`, `voice2type.exe` and `uninstall.exe` - no speech models or other data.
- **Silent install** (`Voice2Type-Setup-0.1.0.exe /S`): exit code 0. Installed `%LOCALAPPDATA%\Programs\Voice2Type\voice2type.exe` and `uninstall.exe`; created the Start Menu folder `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Voice2Type` with `Voice2Type.lnk` and `Uninstall Voice2Type.lnk` (both targeting the installed binaries and embedding the official logo icon), and the desktop shortcut `Voice2Type.lnk` from the default-checked "Create desktop shortcut" section. Wrote `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Voice2Type` values (`DisplayName`=Voice2Type, `DisplayVersion`=0.1.0, `Publisher`=Voice2Type contributors, `EstimatedSize`=18033 KiB, `DisplayIcon`, `InstallLocation`, `UninstallString`, `QuietUninstallString`, `URLInfoAbout`, `HelpLink`, `NoModify`=1, `NoRepair`=1) and `HKCU\Software\Voice2Type\InstallDir`. No administrator rights were needed.
- **Installed binary:** `voice2type.exe --version` printed `Voice2Type 0.1.0` and `--diagnose` exited 0 with 19 lines of path, language, overlay and instance diagnostics (captured via stream redirection because the release binary is GUI-subsystem).
- **Upgrade in place with the app running:** launched the installed app, then ran setup `/S` again. Exit code 0; setup closed the running process (no `voice2type` process remained), replaced the files and registry values, and left exactly one desktop shortcut, two Start Menu shortcuts, one Start Menu folder and one uninstall key. A sentinel file in `%APPDATA%\voice2type\Voice2Type\data` was preserved.
- **Silent uninstall keeping data** (`uninstall.exe /S`): exit code 0. Removed the install directory, desktop shortcut, Start Menu folder, uninstall registry key, `HKCU\Software\Voice2Type`, and the legacy `Run`/`StartupApproved` value names when present. The user profile and sentinel file were preserved.
- **Silent uninstall deleting data** (`uninstall.exe /S /DELETE_DATA=1` after a reinstall): exit code 0. Removed the install directory, shortcuts, registry keys, `%APPDATA%\voice2type\Voice2Type`, its empty parent `%APPDATA%\voice2type`, and any leftover `%LOCALAPPDATA%\com.guchang233.voice2type` from the earlier WebView2-based build.
- **Interactive wizard (2027-01-02):** MUI2 pages Welcome, Directory, Shortcuts (one "Create a desktop shortcut" checkbox, checked by default), InstFiles and Finish; no components page and no language popup (60 translated NSIS languages are embedded and the Windows display language is selected automatically), PerMonitorV2 manifest and high-resolution Welcome/header bitmaps. Welcome, Directory and Shortcuts were captured non-interactively with `PrintWindow` at 150% scaling and inspected (no horizontal scroll, full checkbox label); the Finish page was captured in an earlier run. The rebuilt installer was re-verified after the final executable build with silent install/uninstall: exit 0, Desktop shortcut in the OneDrive-redirected Desktop, two Start Menu shortcuts, registry `DisplayVersion` 0.1.0, and clean removal of install directory, shortcuts, Start Menu folder and registry key. The uninstaller's yes/no "delete downloaded models and settings" prompt and the `/DELETE_DATA=1` branch were exercised in earlier passes; full interactive click-through and 100%/200% scaling were not exercised. The Start Menu and Programs and Features entry icon is the official logo embedded in the exe resource.
- **Earlier-pass checks retained:** schema 2 config preservation on install and in-memory migration to schema 3; per-user registration without elevation.

The installer is unsigned. Windows SmartScreen may warn when running a downloaded copy; verify the source or build it yourself.

## Manual Windows smoke checks

The debug build is a console-subsystem binary, so CLI output appears directly in a terminal. The release build is a GUI-subsystem binary; in PowerShell, redirect stdout/stderr and use `Start-Process -Wait` when capturing CLI output, or run it from `cmd.exe` or a console host.

### CLI checks (debug build)

```powershell
cargo build -p voice2type-app --bin voice2type
.\target\debug\voice2type.exe --version
.\target\debug\voice2type.exe --help
.\target\debug\voice2type.exe --diagnose
.\target\debug\voice2type.exe --autostart-status
.\target\debug\voice2type.exe --bogus
```

Expected results:

- `--version` prints `Voice2Type 0.1.0` and exits 0.
- `--help` prints usage, including `--autostart-status`, and exits 0.
- `--diagnose` prints paths, onboarding state, active speech language, model registry metadata, instance lock state and autostart state, ending with `A diagnostic report contains no audio and no transcripts.` and exits 0.
- `--autostart-status` prints whether autostart is enabled, disabled or unavailable, and exits 0.
- An unknown argument prints an error and usage and exits 2.

### GUI and IPC lifecycle

Use a desktop session, not a headless service session. Start the debug binary in a separate process, then exercise forwarding:

```powershell
$app = Start-Process -FilePath .\target\debug\voice2type.exe -ArgumentList '--settings' -PassThru
Start-Sleep -Seconds 5
.\target\debug\voice2type.exe --settings
.\target\debug\voice2type.exe --action talk
.\target\debug\voice2type.exe --quit
$app.WaitForExit(10000)
```

What to check:

- The settings window is visible and titled `Voice2Type Settings` (on first run it is setup titled `Voice2Type Setup` until onboarding completes).
- Forwarded `--settings` and `--action talk` exit 0 while the instance is running.
- `--quit` exits 0, the app exits with code 0, the log ends with `Voice2Type stopped`, and no `voice2type` process remains.
- A second `--quit` with no running instance exits 0.
- With setup already complete, `voice2type --autostart` with no running instance starts a resident hidden app (tray plus overlay host). It is expected to keep running until `--quit` or tray/menu Quit.

Window enumeration note: the process has several top-level windows. The overlay host class `Voice2TypeOverlayHost` is titled `Voice2Type`; the eframe settings window is titled `Voice2Type Settings`. `Get-Process`'s `MainWindowTitle` can show the overlay title rather than the settings title.

### Release checks

```powershell
cargo build --release -p voice2type-app --bin voice2type
```

Then verify the PE subsystem is Windows GUI (2), and capture CLI output with redirection, for example:

```powershell
$exe = (Resolve-Path .\target\release\voice2type.exe).Path
$out = Join-Path $env:TEMP 'v2t-out.txt'
$err = Join-Path $env:TEMP 'v2t-err.txt'
$p = Start-Process -FilePath $exe -ArgumentList '--version' -RedirectStandardOutput $out -RedirectStandardError $err -Wait -PassThru -WindowStyle Hidden
"exit=$($p.ExitCode) out=$(Get-Content $out -Raw)"
Remove-Item $out, $err -ErrorAction SilentlyContinue
```

Repeat for `--help` and `--diagnose`; confirm `--bogus` exits 2. Launch the release build with `--settings`, confirm the window appears without a console window, forward `--action talk`, and stop it with `--quit`.

### Performance harness

The 2027-01-01 process-level before/after numbers in [benchmarks/2027-01-01-windows-x86_64.md](benchmarks/2027-01-01-windows-x86_64.md) were collected with temporary PowerShell/Python harnesses (`%TEMP%\v2t-bench.ps1` and ad-hoc scripts, not committed). They launch a resident or `--settings` instance, wait for the target window, sample `TotalProcessorTime`, working set, private bytes and thread count, and stop the app with `--quit`. Scenarios cover warm startup-to-window, hidden idle with mic visible or hidden, settings visible idle, continuous silence (`--autostart` with `resume_continuous = true`) and one-off silence (`--trigger`). The final visible-idle samples discarded any window in which the physical pointer moved, because pointer movement generates input events; see the benchmark record.

The synthetic Settings UI frame benchmark is committed as `crates/voice2type-ui/examples/ui_bench.rs`:

```powershell
cargo run --release -p voice2type-ui --example ui_bench
```

It measures `ctx.run_ui` plus tessellation for idle General rendering, scrolling the Languages list, clicking all four sidebar pages, resizing the Languages page and opening its secondary menu, printing mean/p50/p95/max frame CPU. Set `V2T_BENCH_REPAINT=1` to print egui's requested repaint delay per frame. It does not measure GPU presentation or display frame pacing. Neither harness is a substitute for a committed `tools/bench` runner with 60-second p50/p95 process runs.

## M0 probe binaries

The two diagnostic binaries reproduce the evidence in `docs/reports/`. Build them with:

```powershell
cargo build -p voice2type-app --bins
```

### Speech recognition POC (`voice2type-poc`)

`voice2type-poc` needs extracted TinyASR model files and the shared VAD file; it does not download them itself. See `tests/fixtures/README.md` for fixture attribution and reference transcripts. Show usage with:

```powershell
cargo run -p voice2type-app --bin voice2type-poc -- help
```

The commands are:

- `transcribe --asr PATH --vad PATH --wav PATH --lang CODE [--expected TEXT] [--report PATH]`
- `sessions --asr PATH --vad PATH --wav PATH --wav2 PATH --lang CODE [--gap-ms N] [--expected1 TEXT] [--expected2 TEXT]`

`--report PATH` appends machine-readable results to a JSON report. Keep report output paths outside committed source or under ignored `artifacts/` unless you intend to update `docs/reports/`. Expected text is not required; without it, only measurements and the observed transcript are emitted. M0 runs are single-run measurements, not p50/p95 benchmarks.

### Platform probe (`voice2type-platform-probe`)

Show subcommands with `cargo run -p voice2type-app --bin voice2type-platform-probe -- help`. The probe targets Windows and drives real windows, global hotkeys, clipboard contents and input events:

- `hotkey`: registers Talk and Pause shortcuts, tries a conflicting duplicate, and reports events.
- `spy-target --title T --log L`: opens a separate probe window to observe focus.
- `clipboard-insert --spy PATH --text-file FILE --mode auto|clipboard|direct --log L`: inserts text into the probe target, checks the text, snapshots and restores the clipboard, including a custom format, and verifies restoration.
- `overlay-focus --spy PATH --log L`: exercises the layered overlay host, rendering, focus spy, menu/submenu, click-through, drag and shutdown.
- `target-info`: prints foreground target details.

Run these interactively on a desktop session. They create windows and temporarily modify the clipboard and global hotkeys; close other work and avoid running them on a machine where clipboard contents are sensitive. The clipboard probe restores the snapshot, but a clipboard manager may still record intermediate contents.

## What is not covered yet

The following are known verification gaps rather than passing tests:

- Live model downloads from Hugging Face: catalog search, multi-select queue, live progress, cancel and resume across restart, corrupt checksum rejection against a real server, removal, and manual import.
- End-to-end dictation into real editors, browsers and terminals, including focus recheck, pending transcript handling and automatic pause in password fields.
- Full focus-spy test of the actual app overlay across show, menu, submenu, drag and bubble while another window holds focus, and visual screenshot review of every translated language; the four-page settings window and onboarding were reviewed in Light and Dark themes on Windows and the sidebar, Languages list, General, Shortcuts and Appearance pages, floating microphone states and tray menu were exercised.
- Tray icon state variants and hidden-microphone invariant checks.
- Continuous-listening edge cases: device loss and hot-plug, lock/suspend and resume, user pause survival, no-indicator refusal.
- Committed performance harness, 60-second p50/p95 runs, wakeups, battery, latency and 30-minute network audits from PLAN section 10. Current single-machine measurements are in `docs/benchmarks/`.
- Interactive installer/uninstaller wizard click-through (silent install, upgrade-in-place, keep-data and delete-data uninstall were exercised programmatically), code signing and notarization, and the interactive microphone-meter/theme/interface-language controls inside the real window beyond the screenshot review.
- macOS, Linux X11 and Wayland runtime behavior. CI compiles, tests and packages the scaffold on Ubuntu 24.04 (x86-64 and arm64) and macOS, but nothing there is runtime-verified.

See [../IMPLEMENTATION_LOG.md](../IMPLEMENTATION_LOG.md) for the current open-issue list.
