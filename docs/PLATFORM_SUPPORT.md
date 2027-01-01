# Platform support

Voice2Type plans to run on Windows, macOS and Linux. The **Windows backend is the only implemented and verified runtime**. macOS and Linux have a partial, unverified platform scaffold, shared clipboard/input/hotkey/autostart modules, CI build-and-package workflows and documentation, but no tested native overlay, target inspection or desktop runtime yet. This page states what actually exists so users and contributors are not misled by the plan.

## Support matrix

| Platform | Build status | Runtime status | Notes |
| --- | --- | --- | --- |
| Windows 11 x86-64 | Builds with `1.95.0-x86_64-pc-windows-gnu` (MSYS2 MinGW-w64); verified locally | **Implemented and verified** for the checks in [TESTING.md](TESTING.md) and [../IMPLEMENTATION_LOG.md](../IMPLEMENTATION_LOG.md) | Full M1/M2 acceptance matrix and 30-minute audits remain open |
| Windows 10 x86-64 | Not tested | Not tested | No Windows-10-specific verification has been run |
| Windows on ARM64 | Not tested | Not implemented or tested | No ARM64 artifacts or verification |
| macOS arm64 / x86-64 | Partial scaffold; CI workflow builds, runs gates and packages | **Not a supported runtime; not runtime-verified** | Shared clipboard, enigo injection, global-hotkey, autostart, eframe UI and localization are wired; overlay, Accessibility target/password checks, system watcher and monitor geometry are incomplete or placeholders |
| Linux X11 | Partial scaffold; CI workflow builds, runs gates and packages `.deb`/`.tar.gz` | **Not a supported runtime; not runtime-verified** | Shared clipboard (clipboard-rs with Wayland feature), enigo injection, global-hotkey, autostart, eframe UI and localization are wired; no X11 overlay, target inspection or system watcher |
| Linux Wayland | Same partial scaffold as Linux | **Not a supported runtime; not runtime-verified** | No portals, layer-shell overlay host, capability tiers or compositor tests exist |

The macOS and Linux code paths have not been run on those operating systems by the maintainers. Their CI workflows compile, lint, test and package the workspace to keep the porting boundary honest; a green build there is not a claim that dictation, overlay or target checks work.

## Windows backend scope

| Feature | Implementation state | Verification state |
| --- | --- | --- |
| One-off dictation from Talk shortcut or mic click | Implemented in controller, audio, ASR worker and injector | Unit-tested state machine; live end-to-end dictation into third-party apps not scripted |
| Continuous listening with phrase sessions, pre-roll and phrase separator | Implemented in controller and `ContinuousMachine` | Unit-tested state machine; full edge-case matrix (device loss, focus changes, user pause across lock/sleep) not scripted |
| Floating circular microphone, live bubble, right-click menu and language submenu | Native layered Win32 overlay host with 20 fps animation, hidden-idle blocking and a reused scratch buffer | M0 probe verified no-activate/focus preservation, click-through, menu, language callback and drag (80 px) at 1.5 DPI; current design refreshed and hidden-idle CPU measured in the benchmark record |
| Tray icon, state icons and tray menu | Implemented with `tray-icon`; localized labels, active speech language in tooltip and menu | Launch, menu event bridge and quit path exercised by smoke tests; full visual state matrix not exhaustively reviewed |
| Hidden-microphone mode with tray-only indicator | Implemented; continuous enable is refused without a live indicator | Unit/state logic present; manual acceptance not scripted |
| Global shortcuts for Talk, Pause/Resume, Toggle mic, Switch language, Open settings | Implemented with `global-hotkey`; recorder, disable, reset and conflict handling in UI; Switch language defaults to `Ctrl+Alt+L` and works while the mic is listening | M0 hotkey probe verified registration, duplicate conflict, press/release; language-switch shortcut exercised by unit tests and live controller path; conflicting third-party apps not exhaustively tested |
| Clipboard snapshot/restore and paste insertion | Implemented in `voice2type-platform/src/windows` | M0 probe verified Bengali clipboard paste, English direct Unicode and English clipboard paste into a probe Edit control; full app insertion into real editors/browsers/terminals not scripted |
| Direct Unicode typing | Implemented via `KEYEVENTF_UNICODE` | M0 probe verified English direct insertion; fallback and failure paths unit-tested |
| Target capture, focus recheck, elevated-target block | Implemented with Win32 and UI Automation | Core rules unit-tested; real-app behavior only partly probed |
| Password-field detection and automatic pause | Implemented via UI Automation polling plus WTS/power watcher | Logic present; live behavior across applications not scripted |
| Autostart | Implemented with `auto-launch`; `--autostart` and `--autostart-status` | Status command and `--autostart` resident launch smoke-tested; sign-in behavior across actual Windows logon not tested |
| Language-pack catalog, downloads, checksum verification, resume/cancel/remove/import | Implemented in `voice2type-asr` and download worker | Store/download unit tests with synthetic HTTP servers; live Hugging Face download not performed in the verification session |
| Onboarding and four-page Settings | Implemented with egui; Aegean System/Light/Dark themes, official logo, runtime system fonts, 249 interface languages, RTL layout and local validation | First-run completion, settings window presence, naming, IPC open/close, localization validation, theme/script shaping tests and both-theme screenshots performed; full screenshot-by-screenshot review of every translated language not done |
| Interface localization | 225 English keys across 249 locales embedded at build time; tray, overlay, setup, settings, controller messages, errors and the 60-language NSIS installer use catalogs | `python tools/i18n/i18n.py validate` passes with placeholder checks; machine translations need native-speaker review for quality |
| Installer | NSIS 3 per-user installer with 60 languages, desktop shortcut checked by default, Start Menu folder with app and Uninstall entries, registered in Installed apps and Programs and Features, uninstaller that closes the app and removes files, shortcuts, autostart and registry entries and asks whether to delete models/settings, no bundled models | Built locally and verified for clean install, upgrade-over-install and uninstall with both keep-data and delete-data paths; unsigned |
| Single-instance lock and CLI command forwarding | Implemented | CLI and IPC smoke-tested on debug and release builds |
| No console window in release builds | Implemented with `windows_subsystem = "windows"` and parent-console attach for CLI output | Release PE header verified as Windows GUI subsystem (2); CLI output verified with redirected stdout/stderr |
| Bounded operational log without audio/transcripts | Implemented at 1 MiB rotation | No dedicated logging test; log call sites reviewed for privacy behavior |

## Windows known limitations and caveats

- **Microphone stream discontinuities.** Some Windows capture drivers, including Intel Smart Sound Technology, flag the first WASAPI packet or packets with `AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY`. `cpal` reports this as a non-fatal `Xrun`; Voice2Type ignores recoverable notifications and closes the capture stream on a real failure.
- **Elevation boundary.** Voice2Type blocks insertion into a target running as administrator when Voice2Type itself is not elevated. Running Voice2Type elevated to type into elevated apps has not been validated.
- **Unverified live model downloads.** Live downloads from Hugging Face, cancel/resume across a process restart, corrupt-payload rejection against the real server and long offline periods have not been exercised in this session. The download code is covered by unit tests only.
- **Installer signing and distribution.** The NSIS installer is unsigned, so Windows SmartScreen may warn. Release v0.1.0 is published on GitHub Releases with the Windows installer, Linux and macOS preview packages, `SHA256SUMS` and source archives, and Actions artifacts keep the latest CI builds. Silent install, in-place upgrade with the running app, keep-data uninstall and `/DELETE_DATA=1` uninstall were verified on Windows 11, but interactive wizard pages were not clicked through; there is no MSI, code-signing certificate or SBOM yet.
- **Translation quality.** Interface translations are machine-generated at development time. Native-speaker corrections are welcome and documented in [LOCALIZATION.md](LOCALIZATION.md).
- **Toolchain.** The verified build uses `x86_64-pc-windows-gnu` because the verification machine had no MSVC build tools. MSVC builds are not verified.
- **Runtime profile data.** The test profile at `%APPDATA%\voice2type\Voice2Type\` is local runtime data and is not part of the repository.

## Non-Windows scaffold status

For macOS and Linux the workspace currently provides:

- Shared `voice2type-core`, `voice2type-asr`, `voice2type-ui` and app controller/UI code.
- `voice2type-platform/src/autostart.rs` via `auto-launch`.
- `voice2type-platform/src/inject.rs` shared insertion orchestration.
- `voice2type-platform/src/linux/` and `src/macos/`: clipboard snapshot through `clipboard-rs`, text/paste injection through `enigo` (Cmd+V on macOS, Ctrl+V on Linux), target capture returning `Unknown`/unavailable, a no-op system watcher, a single 1920x1080 fallback monitor, and an overlay spawn that returns an error so the app falls back to tray-only.
- Packaging scripts under `packaging/linux` (`build.sh`, `install.sh`, `uninstall.sh`) and `packaging/macos` (`build.sh`, `install.sh`, `uninstall.sh`) and workflows `.github/workflows/linux.yml` and `macos.yml`. The uninstall scripts close the app, remove program files, desktop entries and autostart files, and offer to delete models and settings (or accept `--delete-data`/`--keep-data`). The scripts are syntax-checked and compile-tested in CI but have not been run on those operating systems by the maintainers.

Not yet implemented on macOS/Linux: non-activating floating overlay host, accessibility target and focus inspection, password-field detection, lock/suspend/device notifications, real monitor/work-area enumeration, held-modifier inspection, Wayland portals/layer-shell tiers, runtime testing and signing/notarization.

## Future platform work

- **macOS:** AppKit status item and non-activating overlay panel, Accessibility API target/password checks, CGEvent modifier inspection, display enumeration, permission flow, universal packaging and notarization.
- **Linux X11 / Wayland:** X11 overlay/target inspection and Wayland capability tiers via portals and layer-shell where the compositor supports it; compositor keybinding integration via `voice2type --action talk|pause|toggle-mic|next-language|settings`; documented limits for password detection and focus checks.
- **Windows release hardening:** code signing, MSI or portable ZIP if needed, interactive installer and broader clean-machine upgrade/uninstall verification, SBOM and complete acceptance/performance matrices.

If you want to contribute a platform backend, open an issue first so the abstraction boundary and scope can be agreed; see [../CONTRIBUTING.md](../CONTRIBUTING.md).
