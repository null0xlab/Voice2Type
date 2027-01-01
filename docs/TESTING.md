# Testing and verification

This page explains how to run the automated gates, what the unit tests cover, and which manual checks and known gaps exist. Only Windows is implemented; see [PLATFORM_SUPPORT.md](PLATFORM_SUPPORT.md). For recorded results from the last verification session, see [../IMPLEMENTATION_LOG.md](../IMPLEMENTATION_LOG.md).

## Automated gates

From the repository root on Windows with Rust `1.95.0-x86_64-pc-windows-gnu`, an MSYS2 MinGW-w64 linker and `cargo-deny` 0.22.x on `PATH`:

```powershell
cargo fmt --all -- --check
cargo xtask lint-comments
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
```

or run the script:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\check-gates.ps1
```

`scripts/check-gates.ps1` stops at the first failure and throws if `cargo-deny` is missing instead of silently skipping it. The GitHub Actions workflow in `.github/workflows/windows.yml` runs formatting, comment lint, clippy and tests on `windows-latest` with MSYS2 MinGW-w64, and runs `cargo-deny-action` separately.

### What each gate enforces

| Gate | Purpose |
| --- | --- |
| `cargo fmt --all -- --check` | Canonical Rust formatting |
| `cargo xtask lint-comments` | No line, doc or block comments in Rust files outside `vendor/` and build directories; comment markers inside string, byte-string, C-string, raw-string and character literals are ignored |
| `cargo clippy --workspace --all-targets -- -D warnings` | Workspace lints including tests and binary targets; the vendored TinyASR crate is excluded from the workspace, so its own dead-code warning does not fail this gate |
| `cargo test --workspace` | Unit tests across all workspace crates |
| `cargo deny check` | Advisory, licence, duplicate-version, wildcard and source policy from `deny.toml` |

`deny.toml` allows the licence identifiers present in the resolved graph, denies wildcard dependencies and unknown registries or git sources, and treats multiple versions as warnings. `cargo deny check` requires network access to refresh the RustSec advisory database unless it is cached.

## Unit test coverage

At the 2027-01-01 verification run, `cargo test --workspace` passed 138 tests: 15 in the `voice2type` binary, 27 in `voice2type-asr`, 90 in `voice2type-core`, 2 in `voice2type-platform`, and 4 in `xtask`. The UI crate, `voice2type-poc` and `voice2type-platform-probe` have no automated tests of their own.

- **`voice2type-core`**: config round-trip, schema 1 to 2 migration, invalid-config handling, normalization; one-off and continuous state machines, pending phrase capacity/expiry, auto-pause reasons, gate classification and RMS; insertion method/paste chord rules and known-terminal matching; IPC encoding/parsing and size limits; microphone position clamping and defaults; shortcut parsing, rendering, validation, reserved chords and default bindings; text assembly, phrase separators and non-BMP scalars.
- **`voice2type-asr`**: WAV parsing/encoding and resampling; model store registry, SHA-256 helpers and atomic writes; download client behavior against local synthetic HTTP servers, including Range/If-Range resume, server-ignoring-range reset, size mismatch, checksum rejection, cancellation, gzip decompression and install flows; engine wrappers where testable without real model files.
- **`voice2type-platform`**: global shortcut representation round-trips; Windows-only OS behavior is mostly covered by the probes below rather than unit tests.
- **`voice2type-app`**: CLI argument parsing and help text, path and IPC endpoint naming, download worker row initialization and ID sanitization, plus any controller-local tests in the binary target.
- **`xtask`**: the comment linter's tokenizer rules, including comment markers inside literals and nested block comments.

Add tests next to the behavior you change. Pure rules belong in `voice2type-core`; download/store behavior can use loopback test servers; Windows probes and manual steps are for behavior that needs a desktop session.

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
- `--diagnose` prints paths, onboarding state, active language, model registry metadata, instance lock state and autostart state, ending with `A diagnostic report contains no audio and no transcripts.` and exits 0.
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
- With the setup already complete, `voice2type --autostart` with no running instance starts a resident hidden app (tray plus overlay host). It is expected to keep running until `--quit` or tray/menu Quit.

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
- Full focus-spy test of the actual app overlay across show, menu, submenu, drag and bubble while another window holds focus.
- Tray icon state variants and hidden-microphone invariant checks.
- Continuous-listening edge cases: device loss and hot-plug, lock/suspend and resume, user pause survival, no-indicator refusal.
- Latency, memory, CPU, wakeup, idle-unload and battery measurements from PLAN section 10, including p50/p95 runs and 30-minute network audits. The current measurement record is in `docs/benchmarks/`.
- Visual review of onboarding and settings against planned wireframes, light/dark themes and Bengali text.
- macOS, Linux X11 and Wayland: not implemented and not testable from this tree.
- Release packaging, signing, upgrade/uninstall and clean-machine verification.

See [../IMPLEMENTATION_LOG.md](../IMPLEMENTATION_LOG.md) for the current open-issue list.
