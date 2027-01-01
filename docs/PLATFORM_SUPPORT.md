# Platform support

Voice2Type's plan targets Windows, macOS and Linux, including a reduced-capability Wayland mode. The current source tree implements **Windows only**. This page states what is actually present and tested, so users and contributors are not misled by the plan.

## Support matrix

| Platform | Build status | Runtime status | Notes |
| --- | --- | --- | --- |
| Windows 11 x86-64 | Builds with `1.95.0-x86_64-pc-windows-gnu` (MSYS2 MinGW-w64) | Implemented; verified by unit tests and CLI/IPC/GUI smoke tests on Windows 11 build 26300 | Full M1/M2 acceptance matrix is still open; see [../IMPLEMENTATION_LOG.md](../IMPLEMENTATION_LOG.md) |
| Windows 10 x86-64 | Not tested | Not tested | No Windows-10-specific verification has been run |
| Windows on ARM64 | Not tested | Not implemented or tested | No ARM64 artifacts or verification |
| macOS arm64 / x86-64 | Not supported by this tree | Not implemented | No AppKit, Accessibility, CoreGraphics, AVFoundation or permission modules exist |
| Linux X11 | Not supported by this tree | Not implemented | No X11 backend exists |
| Linux Wayland | Not supported by this tree | Not implemented | No portals, layer-shell host, capability tiers or compositor tests exist |

Non-Windows targets are not expected to compile from this tree. `voice2type-platform/src/lib.rs` exports Windows-only APIs only under `cfg(target_os = "windows")`, and `voice2type-app` references those APIs unconditionally. Adding a platform means implementing a backend and the target-specific wiring, not just changing a flag.

## Windows backend scope

| Feature | Implementation state | Verification state |
| --- | --- | --- |
| One-off dictation from Talk shortcut or mic click | Implemented in controller, audio, ASR worker and injector | Unit-tested state machine; live end-to-end dictation into third-party apps not yet scripted |
| Continuous listening with phrase sessions, pre-roll and phrase separator | Implemented in controller and `ContinuousMachine` | Unit-tested state machine; full edge-case matrix (device loss, focus changes, user pause across lock/sleep) not yet scripted |
| Floating circular microphone, live bubble, right-click menu and language submenu | Implemented as a native layered Win32 overlay host | M0 probe verified no-activate/focus preservation, click-through, menu, language callback and drag (80 px) at 1.5 DPI; full app focus-spy and visual review still open |
| Tray icon, state icons and tray menu | Implemented with `tray-icon` | Launch, menu event bridge and quit path exercised by smoke tests; visual state matrix not fully verified |
| Hidden-microphone mode with tray-only indicator | Implemented; continuous enable is refused without a live indicator | Unit/state logic present; manual acceptance not scripted |
| Global shortcuts for Talk, Pause/Resume, Toggle mic, Next language, Open settings | Implemented with `global-hotkey`; recorder, disable, reset and conflict handling in UI | M0 hotkey probe verified registration, duplicate conflict, press/release; real conflicting third-party apps not exhaustively tested |
| Clipboard snapshot/restore and paste insertion | Implemented in `voice2type-platform/src/windows` | M0 probe verified Bengali clipboard paste, English direct Unicode and English clipboard paste into a probe Edit control; full app insertion into real editors/browsers/terminals not yet scripted |
| Direct Unicode typing | Implemented via `KEYEVENTF_UNICODE` | M0 probe verified English direct insertion; fallback and failure paths unit-tested |
| Target capture, focus recheck, elevated-target block | Implemented with Win32 and UI Automation | Core rules unit-tested; real-app behavior only partly probed |
| Password-field detection and automatic pause | Implemented via UI Automation polling plus WTS/power watcher | Logic present; live behavior across applications not yet scripted |
| Autostart | Implemented with `auto-launch`; `--autostart` and `--autostart-status` | Status command and `--autostart` resident launch smoke-tested; sign-in behavior across actual Windows logon not tested here |
| Language-pack catalog, downloads, checksum verification, resume/cancel/remove/import | Implemented in `voice2type-asr` and download worker | Store/download unit tests with synthetic HTTP servers; no live Hugging Face download was performed in this session |
| Onboarding and four-tab Settings | Implemented with egui; bundled Noto Sans Bengali font; light/dark palette from system theme | First-run completion, settings window presence, title and IPC open/close smoke-tested; visual inspection against planned golden images not done |
| Single-instance lock and CLI command forwarding | Implemented | CLI and IPC smoke-tested on debug and release builds |
| No console window in release builds | Implemented with `windows_subsystem = "windows"` and parent-console attach for CLI output | Release PE header verified as Windows GUI subsystem (2); CLI output verified with redirected stdout/stderr |
| Bounded operational log without audio/transcripts | Implemented at 1 MiB rotation | No dedicated logging test; log call sites reviewed for the privacy behavior described in [PRIVACY.md](PRIVACY.md) |

## Windows known limitations and caveats

- **Microphone stream discontinuities.** Some Windows capture drivers, including Intel Smart Sound Technology, flag the first WASAPI packet or packets around another application opening the microphone with `AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY`. `cpal` reports this as a non-fatal `Xrun`; Voice2Type keeps listening when it receives recoverable notifications and closes the capture stream on a real stream failure. See `IMPLEMENTATION_LOG.md` for the measured evidence.
- **Elevation boundary.** Voice2Type blocks insertion into a target running as administrator when Voice2Type itself is not elevated. Running Voice2Type elevated to type into elevated apps has not been validated.
- **Unverified model downloads.** Live downloads from Hugging Face, cancel/resume across a process restart, corrupt-payload rejection against the real server and long offline periods have not been exercised in this session. The download code is covered by unit tests only.
- **Release packaging.** No installer, MSI, portable ZIP, signing, SBOM or release artifact exists yet. The release executable was built locally with the GNU toolchain and smoke-tested; it is not a distributable package.
- **Toolchain.** The verified build uses `x86_64-pc-windows-gnu` because the verification machine had no MSVC build tools. MSVC builds are not verified.
- **Runtime profile data.** The test profile at `%APPDATA%\voice2type\Voice2Type\` is local runtime data and is not part of the repository.

## Future platform work

- **M3 (macOS and Linux X11):** needs native backends for global shortcuts, text injection and clipboard, overlay and tray, accessibility/target checks, password-field detection, autostart, and packaging. None of that code exists.
- **M4 (Linux Wayland):** needs a capability-tier design, portals, layer-shell or overlay strategy, compositor keybinding integration via `voice2type --action talk|pause|toggle-mic|next-language|settings`, and documented limits for password-field detection and focus checks. The CLI forwarding command surface exists, but no Wayland host or compositor test exists.
- **M5 (release hardening):** packaging, signing, upgrade/uninstall tests, SBOM, complete benchmarks and user documentation. Not started.

If you want to contribute a platform backend, open an issue first so the abstraction boundary and scope can be agreed; see [../CONTRIBUTING.md](../CONTRIBUTING.md).
