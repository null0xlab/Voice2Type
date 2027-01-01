# Voice2Type

Voice2Type is an open-source, local-only voice typing application written in Rust. The planned product provides offline, system-wide dictation on Windows, macOS and Linux: one-off dictation and optional continuous listening, a floating circular microphone or tray-only indicator, a TinyASR language-pack manager, configurable global shortcuts and a four-tab settings window. There is no telemetry and no network access except model downloads the user explicitly starts.

> **Project status:** pre-release, version `0.1.0`. **Only the Windows backend is implemented and verified.** macOS, Linux X11 and Wayland are not implemented, and non-Windows targets are not expected to compile from this tree. There is no packaged installer or signed release yet. See [Platform support](docs/PLATFORM_SUPPORT.md) and [Implementation log](IMPLEMENTATION_LOG.md) for exactly what is built, tested and still open.

## Documentation

- [PLAN.md](PLAN.md) - authoritative product, architecture, privacy and milestone specification
- [IMPLEMENTATION_LOG.md](IMPLEMENTATION_LOG.md) - what exists, what was measured, deviations and remaining work
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) - crates, threads, data flow and storage
- [docs/PRIVACY.md](docs/PRIVACY.md) - local data, logs, clipboard behavior and network access
- [docs/PLATFORM_SUPPORT.md](docs/PLATFORM_SUPPORT.md) - platform matrix and Windows limitations
- [docs/TESTING.md](docs/TESTING.md) - gates, unit tests, manual smoke checks and M0 probes
- [docs/benchmarks/](docs/benchmarks/) and [docs/reports/](docs/reports/) - measurements and M0 evidence
- [CHANGELOG.md](CHANGELOG.md) - notable changes

## Platform status

| Platform | Status in this tree |
| --- | --- |
| Windows 11 x86-64 | Implemented; unit tests and CLI/IPC/GUI smoke checks pass; full M1/M2 acceptance matrix still in progress |
| Windows 10 x86-64 | Untested |
| macOS (arm64 / x86-64) | Not implemented |
| Linux X11 | Not implemented |
| Linux Wayland | Not implemented |

Only the Windows backend exists under `crates/voice2type-platform/src/windows`. See [docs/PLATFORM_SUPPORT.md](docs/PLATFORM_SUPPORT.md) before planning work on another platform.

## Requirements

- Windows 11 x86-64 (Windows 10 is untested)
- Rust `1.95.0` as pinned by `rust-toolchain.toml`; the verified toolchain is `1.95.0-x86_64-pc-windows-gnu`
- An MSYS2 MinGW-w64 GNU toolchain for linking on Windows
- Optional: `cargo-deny` 0.22.x on `PATH` to run the dependency gate locally (CI uses `EmbarkStudios/cargo-deny-action`)

## Build and run

```powershell
cargo build -p voice2type-app --bin voice2type
.\target\debug\voice2type.exe
```

The first launch opens the three-step setup window: language and downloads, shortcut and microphone, then startup options. Finishing setup registers autostart unless you uncheck the option, marks onboarding complete, hides the window and leaves the app resident in the tray with the floating microphone. Settings can be reopened from the tray, the microphone menu, the Open settings shortcut or `voice2type --settings`.

A language pack and the shared speech detector must be installed from the Languages tab or imported locally before dictation can run. Downloaded packs are verified against pinned SHA-256 hashes; see [docs/PRIVACY.md](docs/PRIVACY.md) for the network and storage behavior.

### CLI options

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

With no running instance, `--autostart` launches the resident app and stays running until `--quit` (or the tray/menu Quit item). With an instance already running, it exits 0 immediately. Exit codes are 0 for success, 1 for a runtime failure and 2 for a usage error.

The release build is a Windows GUI-subsystem executable with no console window. In PowerShell, capture its CLI output with `Start-Process -Wait` and redirected stdout/stderr, or run it from `cmd.exe`/a console host; see [docs/TESTING.md](docs/TESTING.md).

## Privacy

- Speech recognition runs locally with TinyASR and downloaded model packs. Voice2Type does not write audio or transcripts to disk or logs.
- Network access happens only for model downloads the user starts, against the pinned Hugging Face revision `0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239` over HTTPS. Compressed and, where pinned, uncompressed SHA-256 hashes are verified before install.
- There is no telemetry, analytics, crash upload or automatic update check.
- `voice2type --diagnose` prints configuration, paths and pack metadata only; it contains no audio and no transcripts.
- Clipboard paste mode briefly places the transcript on the system clipboard so it can be pasted into the focused app, then restores the previous clipboard if it was not changed. Clipboard history tools can observe it during that window; Direct and ASCII Auto modes avoid the clipboard.

The full data-flow and retention details, including local files and log content, are in [docs/PRIVACY.md](docs/PRIVACY.md).

## Local data

Runtime state lives per user under `%APPDATA%\voice2type\Voice2Type\`:

- `config\config.toml` - settings (schema 2)
- `data\models\` - installed packs, shared VAD, partial downloads and `installed.json`
- `data\logs\voice2type.log` - operational log, rotated at 1 MiB to `voice2type.log.old`
- `data\voice2type.lock` - single-instance lock

These files and downloaded models are local runtime data and are ignored by `.gitignore`. Do not include them in issues or pull requests.

## Gates

```powershell
cargo fmt --all -- --check
cargo xtask lint-comments
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
```

`scripts/check-gates.ps1` runs the same sequence on Windows and requires `cargo-deny` on `PATH`. The GitHub Actions workflow in [.github/workflows/windows.yml](.github/workflows/windows.yml) is configured to run the gates on `windows-latest` with MSYS2 MinGW-w64; it has not been executed in GitHub Actions yet.

The workspace enforces a no-inline-Rust-comments rule through `cargo xtask lint-comments`. Contributed Rust must be formatted and clippy-clean; see [CONTRIBUTING.md](CONTRIBUTING.md).

## Tests, fixtures and measurements

`tests/fixtures` contains four 16 kHz mono WAV files from the Google FLEURS `dev` split under CC-BY-4.0, with attribution and reference transcripts in [tests/fixtures/README.md](tests/fixtures/README.md) and `manifest.json`. M0 probe evidence is in [docs/reports/](docs/reports/). The measurement record for 2027-01-01 is in [docs/benchmarks/2027-01-01-windows-x86_64.md](docs/benchmarks/2027-01-01-windows-x86_64.md); metrics that have not been measured are listed explicitly rather than estimated.

Known open verification items include live Hugging Face download testing, end-to-end insertion into real target applications, the full continuous-listening edge-case matrix, and performance/memory/battery/network measurements. Details are in [IMPLEMENTATION_LOG.md](IMPLEMENTATION_LOG.md).

## Contributing and community

Contributions are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) before opening a pull request, follow the [Code of Conduct](CODE_OF_CONDUCT.md), and use the issue forms for bugs and feature requests. Do not post audio, transcripts, clipboard contents or personal paths in issues; report security vulnerabilities privately as described in [SECURITY.md](SECURITY.md).

## Licence

Voice2Type application code is licensed under **MIT OR Apache-2.0**:

- [LICENSE-MIT](LICENSE-MIT)
- [LICENSE-APACHE](LICENSE-APACHE)

Bundled fonts, test fixtures, vendored TinyASR source and third-party dependencies retain their own licences and attribution; see [NOTICE](NOTICE), [assets/fonts/OFL.txt](assets/fonts/OFL.txt), [vendor/tinyasr/LICENSE](vendor/tinyasr/LICENSE), [tests/fixtures/README.md](tests/fixtures/README.md) and `deny.toml`.
