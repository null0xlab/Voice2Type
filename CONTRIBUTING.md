# Contributing to Voice2Type

Thanks for your interest in Voice2Type. This project aims to be an offline, local-only voice typing tool with honest platform documentation. Contributions of code, tests, documentation, translation corrections and issue triage are welcome.

## Read this first

- [PLAN.md](PLAN.md) is the product and architecture specification. If a change conflicts with the plan, open an issue to discuss the plan change before writing a large patch.
- [IMPLEMENTATION_LOG.md](IMPLEMENTATION_LOG.md) records what is implemented, what was actually verified and what remains open. Keep it accurate when your change affects milestones, gates, measurements or deviations.
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) describes the current crate layout and runtime flow.
- [docs/PRIVACY.md](docs/PRIVACY.md) describes the privacy guarantees that every change must preserve.
- [docs/LOCALIZATION.md](docs/LOCALIZATION.md) explains the interface translation catalogs and how to correct them.
- [docs/BRAND_GUIDE.md](docs/BRAND_GUIDE.md) defines the official Voice2Type logo, Aegean palette and theme tokens.
- [docs/PLATFORM_SUPPORT.md](docs/PLATFORM_SUPPORT.md) and [docs/TESTING.md](docs/TESTING.md) describe verified platform scope, gates and manual checks.

Project conventions: `.editorconfig` sets UTF-8 and LF line endings for text files. Do not commit editor settings, local runtime profiles, downloaded models or signing material; `.gitignore` covers the common cases.

## Project principles

1. **Local and private by default.** Audio, partial transcripts and final transcripts must never be written to disk or logs. Do not add telemetry, analytics, crash reporting, update checks or runtime translation/font downloads. Network access is allowed only for a model download the user explicitly starts, against the pinned catalog URL and checksums.
2. **No placeholders or fake success.** A feature is done only when it works end to end. Do not add dummy buttons, stubbed success paths or fabricated test results.
3. **Document limitations honestly.** Only claim platforms, acceptance criteria and measurements that were actually verified. If something is unimplemented or untested, say so in the docs and `IMPLEMENTATION_LOG.md`. macOS and Linux scaffolds are not supported runtimes until their native backends and runtime verification exist.
4. **No inline Rust comments.** Delivered Rust files must not contain `//`, `///`, `//!` or `/* */`, including commented-out code. Explain behavior through clear names, types, structure and documentation in Markdown. `cargo xtask lint-comments` enforces this.
5. **All user-visible text goes through localization.** Use `t("Key")` / `tf("Template {name}", ...)` or display-time error translation; add `locales/*-keys.txt` entries for dynamically composed messages and keep the catalogs validated. Do not hard-code new English strings in UI, tray, installer or controller messages.
6. **Keep unsafe code contained.** Prefer safe Rust. Win32, AppKit, X11 and Wayland unsafe code belongs in `voice2type-platform`; if platform code must live elsewhere, keep it behind `cfg(target_os = ...)` and explain the safety contract in the pull request and architecture docs, not in Rust comments.

## Development environment

The only runtime-verified backend is Windows 11 x86-64. macOS and Linux have partial port scaffolds with CI workflows; contributors there can run the same gates and help complete native modules, but should document what was not runtime-tested.

Requirements on Windows:

- Windows 11 x86-64 (Windows 10 is untested)
- Rust `1.95.0` via rustup (`rust-toolchain.toml` selects `1.95.0-x86_64-pc-windows-gnu`)
- MSYS2 MinGW-w64 GNU toolchain, used with the `x86_64-pc-windows-gnu` toolchain (including `windres`)
- Optional: NSIS 3 (`makensis`) to build the installer
- `cargo-deny` 0.22.x on `PATH` for the dependency gate
- Python 3.12+ for localization/brand tooling (only needed when editing locales or logo assets)

Install the pinned toolchain with:

```powershell
rustup toolchain install 1.95.0-x86_64-pc-windows-gnu --component rustfmt,clippy
```

For the dependency gate, install `cargo-deny` 0.22.x, for example with `cargo install cargo-deny --locked --version 0.22.3` or from the official release binaries, and make sure it is on `PATH`. The Windows CI workflow installs it with `taiki-e/install-action` and runs `cargo deny check`.

On Ubuntu/Debian Linux, CI installs `libgtk-3-dev libayatana-appindicator3-dev libasound2-dev libxdo-dev pkg-config`; on macOS the standard Xcode command line tools are used. Those jobs compile and package the structural port only.

## Build and test

```powershell
cargo build -p voice2type-app --bin voice2type
cargo test --workspace
python tools\i18n\i18n.py validate
```

Run the full gate sequence before opening a pull request:

```powershell
cargo fmt --all -- --check
cargo xtask lint-comments
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
python tools\i18n\i18n.py validate
```

`scripts/check-gates.ps1` runs the five Rust gates on Windows and requires `cargo-deny` on `PATH`; also run the localization validation when locale files change.

The workspace unit tests cover config migration, state machines, text assembly, gate, insertion rules, audio conversion, downloader/store, CLI parsing, localization lookup/validation and UI contrast/script shaping. Manual checks and known gaps are listed in [docs/TESTING.md](docs/TESTING.md) and [IMPLEMENTATION_LOG.md](IMPLEMENTATION_LOG.md). If you change behavior, add or update tests and describe what you ran in the pull request.

Build the Windows installer after a release build:

```powershell
cargo build --release
powershell -NoProfile -ExecutionPolicy Bypass -File packaging\windows\build.ps1
```

## Localization and brand contributions

- Translations live in `locales/ui/<code>.json`; English source strings are the keys. Edit only the target language file for a language correction, preserve every `{placeholder}`, run `python tools\i18n\i18n.py validate` and `python tools\i18n\gen_nsis_langs.py`, and commit the regenerated NSIS includes with the locale change.
- When adding or changing English UI strings, run `python tools\i18n\i18n.py extract`, then `python tools\i18n\i18n.py translate` (needs network; development-time only), validate, and commit all locale files with the code change. See [docs/LOCALIZATION.md](docs/LOCALIZATION.md).
- Logo/icon changes must start from the official artwork (`assets/brand/voice2type-logo.webp`) and `tools/brand/generate_logo.py`; regenerate every derived file in `assets/logo/` and never redraw, recolour, crop or reinterpret the supplied artwork. Follow [docs/BRAND_GUIDE.md](docs/BRAND_GUIDE.md).

## Pull request process

1. Open an issue for significant features, platform backends or design changes so the approach can be agreed first.
2. Keep pull requests focused. Separate refactoring from behavior changes when practical.
3. Run the gates and include the commands and results in the pull request description.
4. State the platform and build type you tested (for example Windows 11, debug or release, GNU toolchain). Do not describe CI compilation on macOS/Linux as runtime support.
5. Update documentation when you change user-visible behavior, configuration, CLI flags, privacy behavior, localization, branding or platform support.
6. Never include downloaded models, build output, signing secrets, user audio, transcripts or personal data from your own profile.

Maintainers may ask for changes before merging. By submitting a pull request you confirm you have the right to contribute the code and that it is your own work or compatibly licensed.

## Reporting bugs and security issues

- Use the GitHub issue forms for reproducible bugs and feature requests. Remove transcripts, audio, paths with personal names and other private data from logs and screenshots before posting.
- Do not report security vulnerabilities in a public issue. Follow [SECURITY.md](SECURITY.md).
- Community expectations are described in [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).

## Licensing

By contributing, you agree that your contributions are licensed under the MIT License, the same licence as the project, unless you explicitly state otherwise. No separate contributor licence agreement is required.

Third-party assets need a compatible licence and attribution. WAV fixtures must be documented in `tests/fixtures/manifest.json` and `tests/fixtures/README.md` with source and licence. Vendored TinyASR remains under Apache-2.0.
