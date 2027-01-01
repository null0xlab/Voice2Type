# Voice2Type Implementation Plan

> Status note: this document is the original Phase 1 implementation plan and remains the authoritative specification. Current implementation status, deviations, verification evidence and open items are tracked in [IMPLEMENTATION_LOG.md](IMPLEMENTATION_LOG.md). Only the Windows backend is implemented so far; see [docs/PLATFORM_SUPPORT.md](docs/PLATFORM_SUPPORT.md).

Offline, system-wide voice typing for Windows, macOS and Linux: one-off dictation and optional continuous listening, a floating circular microphone (or tray-only indicator), a manager for all TinyASR language packs, fully configurable shortcuts, startup defaults and a four-tab settings window. No network access except model downloads the user explicitly starts.

- Plan date: 2026-12-31
- Phase: 1 (research and decision complete; no application code, toolchain install or model download has been performed)
- Application name: **Voice2Type**
- Application bundle id: `dev.voice2type.app`
- Application license (default): MIT OR Apache-2.0

## Evidence tags

Every non-trivial claim below is marked so Phase 2 knows what still has to be proved.

- **[V]** Verified during Phase 1 against current documentation or source, fetched 2026-12-31.
- **[U]** Unverified: an estimate, a secondary report, or a behaviour that has not been tested on our target machines. It needs a spike, test or measurement in the milestone named.
- **[X]** Blocked or impossible on that platform without an OS-level extension or a different product promise.

## 1. Decision summary

**Voice2Type will be implemented entirely in Rust.** No Blood code will be written or mixed in.

Blood was the first choice and was evaluated at tag **v0.0.28**, commit `c3b7430d145ebedb7248e0b92a86780d14c8c211`. It fails the platform and feature gate on documented facts:

1. **Intel macOS is not a supported Blood application target.** Blood lists `macos-x64` as cross-compile only, with no `staticlib` and no CI; its desktop UI documentation is built around macOS 15 on Apple Silicon. **[V]**
2. **Blood has no built-in system-integration layer for this app.** Its package list has no global shortcut, tray/menu bar, microphone capture, text injection or general clipboard package. Those features would all need C FFI shims to platform APIs. At that point most of the risky code is C shims around a pre-alpha compiler. **[V]**
3. **Blood's `ui` package cannot guarantee the required floating microphone or the low-end memory target.** `ui` is a GPU window toolkit; a clickable, draggable, no-activation circular floating button, a click-through live-text bubble and layer-shell surfaces are not documented. On Linux it needs Vulkan, Clang 19+, `wgpu-native` v29 and development packages, and the official `wgpu-native` builds reserve GPU memory in 128 MiB blocks. **[V]**
4. **Windows support is explicitly experimental.** The Windows guide says desktop apps with `pkg/ui`, the full test suites and the C ABI proofs passed on an earlier compiler and had not been rerun since the compiler store was rewritten. **[V]**
5. **The language and toolchain are very new.** Blood's repository was created on 2026-12-12, had 4,120 open issues at review time, and its README warns of breakage with no backward compatibility before 1.0, ownership-checker gaps and unaudited cryptography/TLS. **[V]**
6. **TinyASR is already a zero-dependency Rust crate.** Using it as a Rust dependency is simpler and more robust than building it as a C static library and binding it through Blood's C ABI. **[V]**

This satisfies the fallback rule already at the documentation stage. **This document is the updated Rust plan.** The first implementation milestone, M0, is a Rust proof of concept that demonstrates transcribe a WAV, register a global shortcut, insert Bengali text into another application, run without a console window, draw a non-focus floating microphone with a click-through bubble, and run two phrases as separate TinyASR sessions (section 13, M0). If M0 fails a core check in Rust, work stops and the plan is revised; there is no silent fallback to Blood. A timeboxed Blood prototype is not on the critical path because the documented platform gaps are already decisive.

### Pinned inputs

| Input | Exact pin | Notes |
| --- | --- | --- |
| TinyASR source | commit `ded454fb883c967cbb970a866170ada4b7f85fc9` | 2026-12-29, Apache-2.0 licence update. At or after the required `ded454f`. Current HEAD `c2e03f26442ab2e4b9e14c3919a85eede2f86d84` differs only in `README.md`, so the minimum permitted commit is pinned. **[V]** |
| TinyASR dependency source | Git dependency with `rev = "ded454fb883c967cbb970a866170ada4b7f85fc9"` | Never the older crates.io/GPL release. Commit `Cargo.lock`; use `cargo vendor` or a mirrored checkout for reproducible offline builds. **[V]** |
| TinyASR model repository | Hugging Face `TelegramMessenger/TinyASR` revision `0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239` | Apache-2.0 model card/licence. **[V]** |
| Blood evaluation pin | tag `v0.0.28`, commit `c3b7430d145ebedb7248e0b92a86780d14c8c211` | Evaluated only; not a build dependency. **[V]** |
| Rust toolchain | `1.95.0` minimum, pinned in `rust-toolchain.toml` | `egui`/`eframe` 0.38.1 declare MSRV 1.95; `tray-icon` 0.29.0 needs 1.92. **[V]** |
| UI toolkit | `egui`/`eframe` 0.38.1 with `glow` on Windows/Linux and Metal (`wgpu`) on macOS | See dependency rationale. **[V]/[U]** |

## 2. TinyASR facts and integration contract

TinyASR is a quantized INT4 streaming speech recogniser with an optional second full-context pass, Silero VAD, end-of-turn detection and word timestamps. The README reports roughly 30-38 MiB per compressed model and about 100-120 MiB resident memory for a loaded model; those are upstream figures, not our measurements. **[V]**

### 2.1 Rust API to use

The library at the pinned revision has no Cargo dependencies and exposes a Rust API directly. **[V]**

- `tinyasr::SAMPLE_RATE = 16_000`; input is mono `f32` in `[-1, 1]`.
- `Models::load_file(asr_path, vad_path)` streams the uncompressed `.tzf` from disk and loads `silero_vad.onnx`. `Models::load(Files { asr, vad })` is available for in-memory tests.
- `Models::langs()` lists the exact language codes the model supports. `Models::one_lang` accepts one language only; it rejects empty values and lists. The app always passes one explicit code.
- `Models::set_threads(n)` uses internal worker threads; `set_parallel_for` allows a host pool. `set_threads` must be called before sessions are created.
- `Models::set_para_file` is optional; v1 does not load `tinypar`.
- `Session::new(&models, lang, Options { clock, decode_rtf, beam, low_cpu })` creates a live session.
- `Session::push(&pcm)` and `Session::finish()` yield `Event::Commit(Vec<Word>)`, `Event::Replace(Vec<Word>)`, `Event::Partial { open, tail }`, and `Event::Eou { at, p }`.
- `Word { text, start, end, join }`: `join = true` means the word is written without a space before it.
- `Transcription` is the file-oriented API, used by benchmarks and the WAV proof.
- The C API/header at the same source revision reports API/model version 10: one language per recognition, 16 kHz mono float PCM, JSON events, `tinyasr_load_file`, `tinyasr_session_*`, `tinyasr_file_*`, and internal thread control. It is documented for the feasibility analysis but is not used by the selected Rust implementation. **[V]**

### 2.2 Behaviour the app relies on

1. **Streaming and final pass.** `Session::push` produces live partials; `finish` completes the full-context pass. The app accumulates commits but inserts text only after the user ends a one-off dictation or a continuous phrase and `finish()` returns. Partials are never inserted. **[V]**
2. **One language per session.** The app selects the language and an installed pack whose `Models::langs()` contains it. A multi-language pack such as `en-ru-uk` can serve English, Russian and Ukrainian, but each session still runs one explicit language. v1 does not run language identification; `tinylid` is not downloaded. This avoids mis-detection and an extra model. **[V]**
3. **Silero VAD inside TinyASR.** TinyASR uses VAD and its end-of-turn head for recognition boundaries. Voice2Type separately uses a small deterministic energy gate to decide when a microphone starts/stops for one-off dictation and where each continuous phrase starts and ends; whether the captured audio contains speech still comes from TinyASR (section 5.6). **[V]/[U]**
4. **No text normalisation by us.** Engine output is treated as opaque UTF-8. Voice2Type does not apply Unicode normalisation, transliteration or punctuation rewriting. Junction is controlled only by `Word.join`. This preserves Bengali conjunct sequences and ZWJ/ZWNJ characters exactly as produced. **[V design]**
5. **Model corruption is reported, not fatal.** TinyASR checks model files when loading; a corrupt or wrong-version model returns an error. The downloader nevertheless verifies checksums before install. **[V]**
6. **Packs may cover several languages.** The model repository contains single-language and multi-language packs. The Languages manager lists every pack with the language codes it covers, makes multi-language coverage explicit before install, and exposes every covered language in the active-language selector, microphone menu, tray menu and Switch language action once that pack is installed. **[V listing / design]**

### 2.3 Pinned model artifacts

All URLs are under `https://huggingface.co/TelegramMessenger/TinyASR/resolve/0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239/`.

| Artifact | Bytes | SHA-256 (compressed file) | Purpose |
| --- | ---: | --- | --- |
| `models/bn.tzf.gz` | 35,834,382 | `acf676cdf33b97072f83224a5af7af105f1a4d86d7e448b6a4afc5d387cba791` | Bengali pack. Upstream README lists 34.2 MiB, FLEURS WER/CER 14.4/4.6, Common Voice 17 9.9/2.6. **[V]** |
| `models/en-ru-uk.tzf.gz` | 33,400,935 | `5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53` | Primary English pack (also contains Russian and Ukrainian). Upstream README lists 31.9 MiB, FLEURS 7.8/3.4, Common Voice 17 13.5/6.6. **[V]** |
| `models/silero_vad.onnx.gz` | 1,936,861 | `4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13` | Shared Silero VAD ONNX file, required with every ASR pack. **[V]** |
| `models/tinypar.tpar.gz` | 714,826 | `cc84c450dd4e4fd84932e09f1e4154cced22ce2026a2e949d26ceeca072a4d50` | Optional paragraph model; not used in v1. **[V]** |
| `models/gu-bn-pa-si-or-as.tzf.gz` | 38,290,793 | `5199fb8981ed019731d7baa1b078043607814b9c10ee76f0ef741a4583d9c83d` | Alternative multi-language pack containing Bengali; catalogued but not the default Bengali choice. **[V]** |

The catalog in the app is generated from the Hugging Face file listing at that revision (38 ASR packs, plus VAD). Bengali and English are release-gated; other packs are offered as additional languages and are only enabled after the same checksum and load checks. Every catalog entry carries its covered language codes from the file naming and, once downloaded, from `Models::langs()`; each row in the Languages tab states its coverage in words, for example "1 pack covers 3 languages: English, Russian, Ukrainian". **[V listing / design]**

**Uncompressed hashes:** the site lists compressed LFS hashes, while TinyASR needs the uncompressed `.tzf`/`.onnx`. Phase 1 attempted to stream and hash the decompressed files in memory, but the downloads timed out. **M0 must compute and pin the uncompressed SHA-256 of the Bengali pack, English pack and VAD in the catalog.** Manual import of an uncompressed file verifies that hash; downloads verify the compressed hash before decompression and the uncompressed hash after. **[U until M0]**

## 3. Feasibility analysis

### 3.1 By operating system

| Target | Native Blood | Blood + C FFI shims | Rust (selected) |
| --- | --- | --- | --- |
| Windows 10/11 x86-64 | **Blocked for the full product.** Compiler/std are built in CI, but Windows is experimental and `pkg/ui` plus ABI proofs were not rerun after the store rewrite. No tray, audio capture, global hotkey, clipboard, injection or floating-button packages. **[V]** | **Technically possible, high risk.** TinyASR C ABI and Win32 APIs are reachable through `extern service`, but almost every feature needs a C shim and full validation on an experimental compiler. **[U]** | **Feasible.** `cpal` WASAPI, `global-hotkey` RegisterHotKey, native no-activate floating mic, `SendInput`/clipboard injection, `clipboard-rs`, `tray-icon`, `auto-launch`, Windows session/power/UIA APIs, `egui`. **[V crates / U integration]** |
| Linux x86-64, X11 | **Not viable for the product.** No audio capture, tray, hotkey, injection or clipboard text integration. `ui` on Linux needs Vulkan, Clang 19+, `wgpu-native` v29 and reserves GPU memory in 128 MiB blocks. **[V]** | **Possible, large shim surface.** X11/XTEST, ALSA/PulseAudio, XDG autostart, StatusNotifierItem and AT-SPI would each need C-side integration. **[U]** | **Feasible.** `global-hotkey` X11, `enigo` XTEST, `clipboard-rs`, `tray-icon`/`ksni`, `auto-launch`, override-redirect floating mic, `atspi` best-effort password detection, `zbus` logind events, `egui`. **[V crates / U native floating window]** |
| Linux arm64, X11/Wayland | **Not viable for the product.** Release CI cross-builds and QEMU-smokes Linux arm64, but the same missing system-integration packages and GPU UI requirements apply. **[V]** | **Possible, same shim problem as x86-64**, with less available arm64 validation of third-party C libraries. **[U]** | **Feasible.** All selected crates support aarch64 Linux; native/container build and a Raspberry Pi 5 test device are planned. Wayland limits in 3.3 and 7.5 apply equally. **[V crates / U hardware test]** |
| Linux Wayland (both architectures) | **Blocked for guaranteed floating mic/shortcut/continuous indicators.** Native UI has no layer-shell, GlobalShortcuts portal, no-focus floating controls or tray integration. **[V absence / X for guarantee]** | **Possible with portal/libei shims; compositor fragmentation remains.** **[U]** | **Feasible only as a capability-tiered product.** Portal shortcuts, manual action bindings, portal paste, clipboard where exposed, and a layer-shell floating mic only where the compositor implements layer-shell. GNOME/KDE limits are explicit in 3.3 and 7.5. **[U spikes]** |
| macOS 15+ Apple Silicon | **Possible only as a partial app.** Compiler and `ui` are tested here, but there is no tray/hotkey/audio/injection/clipboard package; C/Objective-C shims would be required. **[V]** | **Technically possible, high risk.** Mostly shims on a three-week-old compiler. **[U]** | **Feasible.** `cpal` CoreAudio, `global-hotkey` Carbon, `enigo`/CoreGraphics, `clipboard-rs`, `tray-icon`, `auto-launch` SMAppService, non-activating floating `NSPanel`, AX secure-field checks, `egui` Metal. **[V crates / U TCC and panel behaviour]** |
| macOS x86-64 (Intel) | **Blocked.** Blood lists `macos-x64` as cross-compile only with no `staticlib` and no CI; desktop UI is not a supported/tested target. **[V/X]** | **Blocked for reliable delivery.** No native build/test path and no static library output for Blood packages on that target. **[V/X]** | **Supported.** Rust target `x86_64-apple-darwin`; cpal 0.18.2 CoreAudio requires macOS 14.2+, so the app floor is macOS 14.2 on both architectures. **[V cpal OS floor; U Intel test availability]** |

### 3.2 By feature

Legend for Blood columns: **Native** = possible in Blood with documented packages; **C FFI** = needs C/Objective-C shims through Blood FFI; **Blocked/unknown** = no documented path or unacceptable risk.

| Feature | Native Blood | Blood + C FFI | Rust implementation | Verdict |
| --- | --- | --- | --- | --- |
| Microphone capture, device enumeration, resampling | No capture package documented. **[V absence]** | ALSA/PulseAudio/CoreAudio/WASAPI via C libraries. **[U]** | `cpal` 0.18.2 + `rubato` 5.2.0 | Rust direct |
| Speech recognition | No TinyASR binding. **[V]** | TinyASR C API/staticlib; staticlib supported by Blood on Linux/arm64, not macOS x64. **[V]** | `tinyasr` Rust crate at pinned git revision | Rust direct |
| Global shortcuts for five actions, editable, disable, conflict, reset | No package. **[V]** | RegisterHotKey, Carbon, XGrabKey, portals through shims. **[U]** | `global-hotkey` 0.11.0 registrations managed by controller; `ashpd`/`zbus` GlobalShortcuts portal on Wayland; manual `--action` fallback | Rust direct; hold on Wayland portal needs backend test |
| Floating circular mic: click, drag, position memory, no focus steal, right-click menu, live bubble | `ui` draws GPU windows but documents no no-activate clickable floating button, layer-shell surface or click-through bubble. **[V absence; X guarantee]** | Native per-OS windows through shims. **[U]** | `egui` 0.38.1 painted in a native no-activate host window per OS; platform hit-testing; Noto Sans Bengali for bubble | Rust direct on Windows/macOS/X11; Wayland only where layer-shell exists |
| Continuous listening with per-phrase insertion | No audio or streaming integration; would need shims. **[U]** | Capture, VAD, insertion and state machine through C/ObjC shims. **[U]** | TinyASR per-phrase sessions + energy gate + controller state machine | Rust direct; Wayland indicator limits apply |
| Auto-pause on screen lock, sleep, password field | No packages. **[V absence]** | Platform session/power/accessibility shims. **[U]** | Win32 WTS/power + UIA, NSWorkspace/distributed notifications + AX/secure input, logind + AT-SPI | Rust direct; password detection best effort and absent on Wayland |
| Unicode text insertion | No package. **[V]** | SendInput / CGEvent / XTEST / libei. **[U]** | Native Unicode injection + clipboard paste; `enigo` for X11 chords | Rust direct |
| Clipboard snapshot and restore | `ui.desktop` covers files/PNG clipboard, Linux returns Unsupported. **[V README]** | Platform clipboard APIs. **[U]** | `clipboard-rs` (Win/mac/X11), `wl-clipboard-rs`/portal clipboard where available | Rust direct |
| Tray / menu bar with state | No documented package. **[V absence]** | Shell_NotifyIcon, NSStatusItem, AppIndicator/SNI. **[U]** | `tray-icon` 0.29.0 (ksni feature on Linux) | Rust direct |
| Autostart, on by default after first-run setup | Blood std can write files; platform integration not documented. **[U]** | Not needed. | `auto-launch` 0.6.1 (XDG autostart, SMAppService/LaunchAgent, Windows startup), enabled by the app at onboarding completion | Rust direct |
| Settings window and text shaping | `ui` can draw windows; Bengali shaping across its renderer not verified. Windows experimental, Linux heavy dependencies. **[U]** | Native toolkits via shims. **[U]** | `egui`/`eframe` 0.38.1; epaint uses `harfrust` shaping; `ThemePreference::System`; bundled Noto Sans Bengali | Rust direct, golden test |
| Multi-pack language manager: search, multi-select, install/remove, progress, cancel/resume, checksums | No package. **[U]** | HTTPS, checksum and archive shims. **[U]** | `ureq` 3.6.1 + rustls, `sha2` 0.11.3, `flate2` 1.2.0, local file store | Rust direct |
| Single instance and local IPC/actions | Not documented. **[U]** | Named pipes/Unix sockets via shims. **[U]** | `interprocess` 2.4.11 + `fs4` lock | Rust direct |
| Sleep/resume and device hot-plug | No documented API. **[V absence]** | Platform power notifications via shims. **[U]** | Win32 power/session callbacks, NSWorkspace notifications, logind D-Bus | Rust direct |

**Conclusion:** Choosing Blood would mean writing and validating C/Objective-C platform shims for nearly the whole product while accepting an experimental Windows compiler and no reliable Intel macOS target. Rust has maintained crates for every layer and lets TinyASR be used as designed.

### 3.3 New-requirement feasibility by operating system

This is the release-feasibility matrix for the requirements added in this revision. "Feasible" still requires the milestone test named in section 13; native window and portal behaviours are unverified until then. **[U unless marked V]**

| Requirement | Windows | macOS | Linux X11 | Linux Wayland |
| --- | --- | --- | --- | --- |
| **1. Languages tab:** all packs, search, size, installed state, multi-select install/remove, progress, cancel/resume, checksums, multi-language coverage shown | **Feasible.** Pure app UI, HTTPS download, full-file checksum after resume. | **Feasible.** Same. SMAppService irrelevant here. | **Feasible.** Same. | **Feasible.** Same; network use is identical and starts only on user action. |
| **2a. Circular floating mic:** 32/40/52 px, click, drag, position memory, right-click menu, optional live bubble, never takes keyboard focus, always on top | **Feasible.** Topmost layered ownerless window with `WS_EX_NOACTIVATE|WS_EX_TOOLWINDOW`, `SW_SHOWNOACTIVATE`, `WM_MOUSEACTIVATE -> MA_NOACTIVATE`, custom hit-test; per-monitor DPI; drag via `SetWindowPos`; remembered work-area position. **[U M0/M1]** | **Feasible.** Borderless non-activating `NSPanel` at status-bar/floating level, joins all Spaces, hit-test passes through bubble area, mouse events drive click/drag, `setFrameOrigin`; no Dock icon (`LSUIElement`). **[U M0/M3]** | **Feasible with compositor.** Override-redirect window stacked above, transparent visual or XShape circle, custom input shape so bubble passes clicks, drag via `XMoveWindow`; compositor needed for true transparency, shaped fallback otherwise. **[U M0/M3]** | **Limited.** Layer-shell (`zwlr_layer_shell_v1`) with `keyboard_interactivity = none`, input region limited to the circle, and pointer/margin dragging works on compositors that expose layer-shell (KDE KWin, Sway, Hyprland, Niri, River reported). GNOME Mutter does not implement layer-shell, so there is no non-focus clickable floating mic; a normal toplevel can take focus and cannot choose its position. No guarantee on wlroots compositors without layer-shell. **[V GNOME absence secondary / U M4]** |
| **2b. Hide mic completely; tray shows state** | **Feasible.** Tray icon has idle/listening/processing/paused/error variants and tooltip. | **Feasible.** Template/colored status-bar icons and tooltip. | **Feasible if an SNI tray host exists** (KDE, XFCE with plugin, GNOME with AppIndicator extension). No tray host means hide-mic is disallowed in continuous mode. | **Limited.** Requires StatusNotifierItem host. GNOME without the AppIndicator extension has no tray; with neither tray nor floating mic, continuous listening cannot be enabled because a live indicator cannot be guaranteed. |
| **3. Custom shortcuts:** five actions, edit/disable/conflict/reset, Win/Super/Command combos where allowed | **Feasible for Ctrl/Alt/Shift combos.** Windows-key chords are reserved for the OS by documented `RegisterHotKey` rules, including Win+H (Windows voice typing); recorder rejects them as reserved. F12 is also reserved. Conflict from `RegisterHotKey` failure. **[V docs]** | **Feasible for non-reserved chords.** Carbon hotkeys for all actions; command/option/control chords accepted unless reserved by macOS/system apps (for example Cmd+Space, Cmd+Tab, Cmd+H). Recorder attempts real registration and reports conflict. **[U reserved-list testing]** | **Feasible via `XGrabKey`.** Super/Win chords can work, but the desktop environment may already own them; registration failure is a conflict. CapsLock/NumLock/ScrollLock masks handled by the crate. **[V crate source / U DE conflicts]** | **Limited/portal-driven.** GlobalShortcuts portal v2 documents `Activated` and `Deactivated` signals and `BindShortcuts`; the user approves/edits bindings in a compositor dialog. Editing is therefore done through the portal, not a passive grab. Hold-to-talk works only if the backend emits `Deactivated` on key release; otherwise talk is toggle-only. Manual `--action` bindings support toggle actions only. **[V portal docs / U backend behaviour]** |
| **4. Continuous listening:** off by default, per-phrase insertion, instant pause/stop by shortcut/tray/mic, always-live indicator | **Feasible.** Stream stays open in Active; phrase sessions; tray and mic show state; pause/stop closes stream. | **Feasible.** Same; Accessibility is required for insertion and focus checks. | **Feasible.** Same; tray availability rule applies when mic hidden. | **Limited.** Audio capture and phrase recognition are local and work. Insertion needs RemoteDesktop/libei paste and clipboard; focus-change and password detection are unavailable; if mic is hidden there must be a tray host or continuous mode is disabled with an explanation. |
| **5. Start with system after setup by default; separate resume-continuous setting** | **Feasible.** `auto-launch` writes HKCU Run. First-run setup registers it unless the user unchecks the visible option. | **Feasible.** `SMAppService` from the installed `.app`; if launched from a DMG/translocated path, registration fails and setup shows a move-to-Applications warning. | **Feasible.** XDG autostart `.desktop` entry written by the app. | **Feasible.** Same XDG mechanism; works whether or not a tray host exists. |
| **6. Auto-pause on lock/sleep/password field** | **Lock/sleep feasible.** WTS session lock/unlock notifications and power suspend/resume. **Password: best effort.** UI Automation `IsPassword` polling, misses elevated/protected windows. **[V WTS docs / U UIA]** | **Lock/sleep feasible with unverified lock signal.** NSWorkspace sleep/wake is public; screen-lock distributed notifications (`com.apple.screenIsLocked`) are undocumented and must be verified. **Password: feasible.** AX secure-text role plus `IsSecureEventInputEnabled`. **[U]** | **Lock/sleep feasible.** logind D-Bus `Lock`/`Unlock` and `PrepareForSleep`. **Password: best effort.** AT-SPI `PASSWORD_TEXT` only for apps exposing accessibility; not universal. **[U]** | **Lock/sleep feasible via logind** (same as X11). **Password detection: unavailable.** No generic focused-field or secure-field API. This is a documented limitation, not a hidden guarantee. |
| **7. Four-tab settings window, system light/dark theme, simple design** | **Feasible.** egui `ThemePreference::System`, ordinary eframe window; onboarding is a separate first-run window. | **Feasible.** Same; system appearance change events update theme. | **Feasible.** Same. | **Feasible.** Same; standard xdg_toplevel is appropriate for settings. |

### 3.4 Verified limits that shape the design

- **Windows-key combinations on Windows are reserved.** Microsoft's `RegisterHotKey` documentation states: "Keyboard shortcuts that involve the WINDOWS key are reserved for use by the operating system." It also reserves F12. Microsoft Support states that pressing **Windows logo key + H** opens the dictation toolbar (Windows voice typing). Therefore the shortcut editor rejects Win-key chords and F12 as reserved, and no default uses them. **[V]**
- **Wayland GlobalShortcuts has both press and release signals in the specification.** The portal documentation (interface version 2) says `Activated` and `Deactivated` are emitted "whenever a shortcut is activated and deactivated", and that bindings are created with `BindShortcuts()`. Whether a given compositor emits `Deactivated` on physical release, and how it resolves conflicts, still has to be tested. **[V spec / U backends]**
- **Wayland RemoteDesktop supports EIS keyboard input and a clipboard request.** The portal documents `ConnectToEIS()` as the recommended input route, `Clipboard.RequestClipboard()` for clipboard sharing, and `persist_mode`/`restore_token` for session persistence. Backend availability and reliability remain unverified. **[V spec / U backends]**
- **Wayland layer-shell is not universal.** Secondary reports list KDE KWin, Sway, Hyprland, Niri and River as supporting `wlr-layer-shell-unstable-v1`, while GNOME Mutter does not. The design uses the protocol only for the floating mic when advertised and treats GNOME as having no floating mic. **[V protocol exists / U support list, verified in M4]**
- **Windows lock detection has a documented API.** `WM_WTSSESSION_CHANGE` reports `WTS_SESSION_LOCK` and `WTS_SESSION_UNLOCK`. **[V]**
- **macOS screen-lock notification is not documented public API.** `com.apple.screenIsLocked`/`screenIsUnlocked` are used by other projects but are leads only; sleep/wake uses documented NSWorkspace notifications. Verify in M3 or fall back to display-sleep notifications with a documented gap. **[U]**

## 4. Product behaviour and configuration

### 4.1 Defaults

| Setting | Default | Allowed values / notes |
| --- | --- | --- |
| First-run setup | Required before normal use | Separate setup window, not the settings window. On completion the app becomes resident in the tray. The final step enables autostart by default unless the user unchecks it. |
| Start with system (autostart) | **On after first-run setup**; off before setup completes | General tab checkbox. Turning it off removes the login entry; turning it on registers it. The installer never registers autostart itself. |
| Resume continuous listening after startup | **Off** | Separate General tab checkbox. When on and onboarding is complete, every launch (including login autostart) enters continuous listening 2 s after start. Pause is never persisted, so a previous session's pause does not carry over. If no model for the active language is installed, the microphone is not opened and the mic/tray show Error. Independent of autostart. |
| Continuous listening | **Off**, session state (not persisted) | Turning it on starts continuous mode for the current session. Turning it off, or clicking the mic while Active, stops it. Every launch starts with continuous mode off unless "Resume continuous listening after startup" is on. Pause is also runtime state and is not persisted. |
| Active language | First run preselects Bengali (`bn`) if the OS locale starts with `bn`, otherwise English (`en`) | Any language covered by an installed pack. Changing language pauses continuous listening while the new pack loads, then resumes if it was active. The previous session's unfinished phrase is discarded. |
| Talk shortcut | Windows/Linux `Ctrl+Alt+Space`; macOS `Ctrl+Option+Space`; enabled | Editable, disableable, resetable. Talk behavior is Push-to-talk (hold, default) or Toggle (press to start, press to stop). Talk shortcut is inactive while continuous listening is on; mic click and Pause shortcut control continuous mode. |
| Pause/Resume continuous listening shortcut | Windows/Linux `Ctrl+Alt+P`; macOS `Ctrl+Option+P`; enabled | Acts only while continuous listening is on. When continuous mode is off it shows a hint and does not start always-listening. |
| Show/Hide microphone shortcut | Disabled; suggested `Ctrl+Alt+H` (macOS `Ctrl+Option+H`) | Editable and enableable. Hiding is refused in continuous mode when neither the mic nor a tray indicator can show that the microphone is live. |
| Switch language shortcut | Disabled; suggested `Ctrl+Alt+L` (macOS `Ctrl+Option+L`) | Cycles through languages covered by installed packs; a toast shows the new language. |
| Open settings shortcut | Disabled; suggested `Ctrl+Alt+Comma` (macOS `Ctrl+Option+Comma`) | Opens/focuses Settings. |
| Shortcut reset | Talk and Pause/Resume return to their defaults and enabled state; the other three return to disabled with their suggested chords | Conflicts are reported before a binding is saved. Windows-key chords and F12 are rejected on Windows as reserved. |
| Insertion mode | Auto | Auto, Direct Unicode, Clipboard paste. Auto = clipboard for non-ASCII/complex text on Windows/macOS; direct Unicode for ASCII/Latin on Windows/macOS; clipboard on X11 and Wayland. |
| Microphone | System default | Stable device id or `default`. Missing selected device falls back to system default with a visible warning. |
| One-off auto-stop on silence | On | Default 1.2 s silence after speech; configurable 0.6-3.0 s. Pre-speech timeout 8 s; hard maximum utterance 120 s. |
| Continuous phrase pause | 0.9 s | Configurable 0.6-1.5 s. Silence after a phrase before it is finalized and typed. A high end-of-turn signal may shorten it (5.6). No pre-speech timeout in continuous mode; hard maximum phrase 120 s. |
| Idle model unload | 10 minutes | 0 = unload immediately when inactive; otherwise 1-240 minutes. Applies when continuous listening is off or paused, never while it is Active. |
| Microphone button visible | On | Appearance tab. When hidden, tray icon and tooltip show state. On desktops with no tray host, hide is blocked in continuous mode. |
| Microphone button size | Medium 40 px | Small 32, Medium 40, Large 52 logical px, scaled by display DPI. |
| Microphone button opacity | 100% | 30-100%, applies to the button and its live bubble. Text remains legible in every state; the right-click menu uses full opacity. |
| Microphone button position | Bottom-right of the primary monitor work area, 24 px margin | Dragged positions remembered per display as logical coordinates relative to the work area and clamped back on screen when layouts change. Reset position restores the default. |
| Live text bubble | On when the mic is visible | Small bubble above the mic with up to two lines of shaped partial text or a short status. Hidden with the mic. |
| Theme | Follow system; no manual override | Light/dark follows OS changes live through egui `ThemePreference::System`. |
| Terminal paste chord | Auto | Auto, Ctrl+V, Ctrl+Shift+V. Auto switches to Ctrl+Shift+V for known terminals on X11; Ctrl+V on Windows/macOS. |
| Debug logs | Errors only, no transcript | Local rolling log; no audio, no recognised text, no telemetry, no automatic update check. |

### 4.2 Persisted configuration

A single versioned TOML file in the OS config directory. Schema 2 replaces the overlay-era schema; schema 1 files are migrated (overlay keys dropped, autostart kept only if onboarding had completed). Example:

```toml
schema = 2
onboarding_complete = false
active_language = "bn"
talk_shortcut = "Ctrl+Alt+Space"
talk_behavior = "push_to_talk"
pause_shortcut = "Ctrl+Alt+P"
toggle_mic_shortcut = ""
switch_language_shortcut = ""
open_settings_shortcut = ""
insertion_mode = "auto"
microphone = "default"
auto_stop = true
silence_ms = 1200
phrase_pause_ms = 900
idle_unload_minutes = 10
autostart = false
resume_continuous = false
mic_visible = true
mic_size = "medium"
mic_opacity = 1.0
live_text = true
paste_chord = "auto"
```

- macOS defaults use `Ctrl+Option+...`; shortcut strings are stored in canonical portable form and rendered with platform names.
- `mic_position` is an optional table (`display`, `x`, `y` in logical work-area coordinates); absence means the default bottom-right position.
- Onboarding completion sets `onboarding_complete = true` and writes `autostart = true` unless the user unchecked the visible setup option.
- `autostart` and `resume_continuous` are the only persisted startup-related booleans. Continuous listening on/off and pause are runtime state.
- Writes are atomic (temporary file in the same directory, flush, rename). Invalid configuration is preserved as `config.toml.invalid`, safe defaults are loaded with autostart off until setup is completed again, and General shows an error.
- Portal restore tokens are stored as non-secret state beside the config. The last transcript is **never** in this file.

### 4.3 Model store and Languages tab behaviour

- **Catalog:** generated from the pinned Hugging Face revision (38 ASR packs plus shared VAD). Each entry stores pack id, file name, compressed size, compressed SHA-256, uncompressed SHA-256 (pinned in M0), and the list of language codes it covers. Search matches pack id, file name, language code and language display name.
- **Clear coverage:** each pack row shows its languages as text and chips (for example "English - Russian - Ukrainian" and "1 pack - 3 languages"). Selecting a pack that covers several languages makes clear that installing it adds all of those languages. A language already covered by another installed pack is marked as such.
- **Selection and actions:** packs can be checked individually or several at a time. "Install selected (N)" queues them. Installed rows offer Remove; queued/downloading rows offer Cancel; cancelled rows offer Resume; failed rows offer Retry. Nothing is downloaded until the user clicks Install. There is no prefetch, no auto-install and no background catalog refresh that touches the network beyond the pinned catalog bundled with the app.
- **Install layout:** OS data directory: `models/<pack-id>/model.tzf`, `models/_shared/silero_vad.onnx`, `models/installed.json`, `models/partial/<pack-id>.tzf.gz.part` plus `.part.json`.
- **Queue:** one download active at a time, selected extras queued in selection order. Removing a queued or active pack cancels it and deletes its partial file. Installing one or more packs while another download runs simply queues them. A pack can be removed at any time; removal of an installed, active or queued pack is allowed.
- **Progress:** each active/queued row shows state, bytes, percentage, verified size, and Cancel. Download speed is shown as an estimate if available. Installation combines decompression time in the same progress row ("Verifying..." then "Installing...").
- **Resume:** the downloader stores URL, expected total bytes, validator (ETag/Last-Modified) and bytes written in `.part.json`. Cancel stops the request and keeps `.part` and `.part.json`. Resume sends `Range: bytes=<written>-` with `If-Range: <validator>`. If the server answers 206 with matching validator, append; if it answers 200 or the validator changed, truncate and restart from zero. A short/oversized final body or a 416 response deletes the partial and reports an error with Retry.
- **Checksums:** the compressed SHA-256 is computed over the complete `.part` after download. Only on a match is it decompressed to `model.tzf.tmp`, the uncompressed SHA-256 checked, and the result atomically renamed into `models/<pack-id>/model.tzf`. Any mismatch deletes the partial/temporary files and shows the expected and actual short hashes. Shared `silero_vad.onnx` is verified the same way once.
- **Manual import:** accepts `.tzf.gz` or `.tzf`. A known catalog entry must match its pinned compressed or uncompressed hash. Unknown packs may be imported as "local/unverified" only after TinyASR loads them and reports their languages; they are never downloaded and are clearly labelled.
- **Language availability:** the active language selector lists languages covered by installed packs. The mic/tray Language menu lists the same languages with the active one checked. The Switch language shortcut cycles through them in catalog order; with fewer than two languages it shows a hint.
- **Removing the active pack:** if another installed pack covers the active language, that pack becomes the provider silently. If none does, the active language becomes unavailable: continuous listening stops (turning off) without inserting anything, the one-off talk action shows "No model for this language", and the mic/tray enter the error state until the user picks another installed language or installs a pack. Removing a loaded pack unloads it first.
- `tinylid` and `tinypar` are not installed in v1.

## 5. Architecture

### 5.1 Process and thread model

One GUI process with a small number of long-lived threads. No async runtime is required.

| Component | Thread | Responsibility |
| --- | --- | --- |
| Shell loop and UI | Main thread | winit/eframe event loop, settings window, onboarding window, floating mic window and live-text bubble, tray icon, shortcut registrations (required on the main/event-loop thread for Windows and macOS **[V global-hotkey README]**), repaint scheduling. Pointer events on the mic are forwarded to the controller; the mic window never becomes key. |
| Controller actor | Dedicated thread | Owns one-off and continuous state machines, target snapshots, pending/last transcript, pause reasons, timers, language selection, shortcut action routing; all state changes happen here |
| Audio service | Dedicated thread plus cpal callback | Enumerates/opens the selected input, converts channels/sample format, resamples to 16 kHz mono, computes RMS level, runs the energy gate and phrase ring buffer, sends PCM chunks. The stream stays open only while capturing (Active continuous or one-off listening) and is closed on pause/stop/lock/sleep/error. |
| ASR worker | Dedicated thread | Owns loaded `Models` and the active `Session`; loads/unloads/switches packs, runs TinyASR threads via `set_threads`, drains events, finalizes each one-off utterance or continuous phrase |
| Injector | Controller-sequenced worker | Modifier wait, target verification, direct Unicode or clipboard-paste snapshot/restore; serializes insertions so continuous phrases never overlap clipboard work |
| Model download worker | On demand | Blocking `ureq` download queue, Range resume, SHA-256, gzip decompression, atomic install, progress |
| System watcher | Dedicated thread | Lock/unlock, suspend/resume, audio-device changes and, where available, password-field polling |
| IPC listener | Dedicated thread | Fixed action commands from a second process; cannot carry arbitrary text |

Communication uses bounded channels with typed messages. Audio callbacks never block on inference: they push into a bounded queue and a pre-roll ring buffer. While a model is loading, the audio/controller path buffers at most the utterance hard limit (120 s of 16 kHz mono f32 = 7.68 MB) and then feeds the session; if the model cannot load, the buffer is dropped. In continuous mode the pre-roll ring holds 300 ms before speech onset and up to 5 s of next-phrase audio while the previous phrase finalizes and inserts. UI reads snapshots and repaints only on state changes and at 20-30 Hz while the mic is pulsing, showing a spinner, or displaying live text.

### 5.2 State machine

The controller runs two mutually exclusive capture modes. Continuous mode is on only when `continuous_listening` is true; it is off at every launch unless the startup resume setting applies (4.1).

**One-off dictation (continuous mode off)**

```text
Idle --talk start / mic left-click--> Loading(if needed) + Capturing --> Listening
Listening --talk stop / mic click / silence auto-stop / max length--> Finalizing --> Inserting --> Idle
Listening --cancel / sleep / lock / password / mic error--> Idle (audio dropped)
Loading --talk released before ready (push-to-talk)--> Idle (load discarded if unused)
Finalizing or Inserting --focus changed / password / protected target--> PendingResult --> Idle
```

- **Push-to-talk:** talk-key press starts; release finalizes. Key repeat is ignored. A hold shorter than 150 ms is treated as a mis-tap and discarded. Releasing before the model is ready cancels instead of inserting late.
- **Toggle:** talk-key press starts; the next press finalizes if listening, or cancels if still loading. Presses during finalizing/inserting are ignored.
- **Mic left-click:** always click-to-start and click-to-stop for one-off dictation, independent of the talk shortcut behavior. A click during Finalizing/Inserting is ignored.
- **Auto-stop:** when enabled, trailing silence in Listening finalizes the utterance (5.6).
- **Idle unload:** the idle timer starts when continuous mode is off and no session or load is active. A trigger before it fires reuses the loaded model; otherwise loading and capture start in parallel.
- **Errors:** missing model, microphone failure, no editable target or injection failure enter the error state (red) with a short message in the bubble/tray; no audio is inserted.

**Continuous listening (continuous mode on)**

```text
Off --settings/tray "Continuous listening" on--> Arming/Loading --ready--> Active
Active --speech onset--> PhraseCapturing --phrase pause / Eou--> PhraseFinalizing(Processing) --> Inserting --> Active
PhraseFinalizing --empty text / non-speech--> Active
Active --user pause: pause shortcut / right-click Pause / tray--> Paused(user)
Active --auto pause: lock / sleep / password field--> Paused(auto)
Paused(user) --resume shortcut / right-click Resume / tray / mic click--> Active
Paused(auto) --all auto conditions cleared and not user-paused--> Arming --> Active
Active --mic left-click / tray Stop / settings off--> Off
Paused --settings off / tray Stop--> Off
Any continuous state --sleep/lock--> Paused(auto, sleep/lock) (phrase cancelled, stream closed)
Any continuous state --model error / mic error--> Error (stream closed; retry on user action or model install)
```

- **Activating continuous mode:** turning the setting on (or startup resume) requires an installed model for the active language. If loading fails or no model exists, no stream is opened, the state is Error (red) and the toggle reverts to off unless the failure is a temporary load error, which Retry clears.
- **Active:** the microphone stream is open and the energy gate runs continuously; the mic is blue with a soft pulse ring and the tray icon shows the active state. Silent/non-speech audio starts no TinyASR session and produces no text. Each detected utterance becomes one phrase; TinyASR runs in a fresh session from speech onset; after the phrase pause (and optional early Eou) the phrase is finalized and its final text is inserted into the target captured at that phrase's onset. The next phrase starts a new session, with pre-roll audio buffered while the previous phrase finalizes.
- **Pause/stop immediacy:** a user pause or stop changes state immediately, closes the audio stream, and cancels the phrase being captured (not inserted). A phrase already being inserted before the pause is allowed to finish; no later phrase is inserted. A pause while auto-paused or resume while an auto-pause condition remains shows the reason and does nothing.
- **Auto-pause:** lock, suspend and a detected password field set an auto-pause reason and close the stream without inserting. Auto-pause resumes automatically only when every auto reason clears and the pause was not a user pause. User pause is never cleared by unlock or focus change.
- **Talk shortcut during continuous mode:** it is reserved to continuous mode and shows a hint ("Continuous listening is on - use Pause/Resume"); it never starts a second capture. The Pause/Resume shortcut when continuous mode is off also only shows a hint.
- **Mic left-click semantics:** Active -> stop continuous mode (turns the setting off, state Off, grey). Paused(user) -> resume Active. Paused(auto) -> resume request (ignored with reason if still blocked). Off -> starts one-off dictation, not continuous mode. Right-click menu Pause/Resume handles user pause without stopping the mode.
- **Language change:** while continuous mode is on, switching language cancels the unfinished phrase, moves through Processing (spinner) while unloading/loading packs, then returns to Active if it was Active or Paused if it was Paused. If loading fails, state becomes Error and stream closes.
- **Idle unload:** Active continuous listening never unloads the model. Paused, Error and Off start the idle timer; resuming after unload shows Processing while reloading.
- **Cancellation:** mic error, model failure, sleep/lock, stop, exceeding 120 s for the current phrase (finalize what was captured if still Active and target valid), or app quit. No partial text is ever inserted.

### 5.3 Target capture, focus safety and password fields

At one-off trigger time, and at each continuous phrase's speech onset, the controller snapshots a `TargetId`:

- Windows: foreground `HWND`, window thread/process, process integrity level, window rectangle; best-effort UI Automation focused element and `IsPassword` within 150 ms. **[U UIA timing]**
- macOS: frontmost application, focused `AXUIElement`/window when Accessibility is granted, window bounds and screen; `AXSecureTextField` role/subrole and `IsSecureEventInputEnabled`.
- X11: `_NET_ACTIVE_WINDOW`, PID/WM_CLASS, window geometry, screen; best-effort AT-SPI focused accessible role (`PASSWORD_TEXT`).
- Wayland: no generic focused-window or password-field query exists. `TargetId` is unknown, target-change detection and password detection are unavailable, and this is disclosed in the UI. **[X generic query/password detection]**

Rules:

1. A definitively non-editable target (desktop, taskbar, menu, a UIA/AX element with a non-editable role, or a detected password field) does not start a one-off session. The mic/tray briefly shows "No text field focused" or "Password field - not listening". In continuous mode, speech occurring while no editable target is focused or while a password field is detected is ignored: no phrase session is started or its result is discarded, nothing is inserted, and no pending transcript is kept.
2. An unknown target (browsers, canvas apps, custom controls, Wayland) is allowed. There is no universal editable-field test.
3. Before inserting, the target is compared again. If it changed, or the focused control changed where exposed, or it became a password field, **nothing is typed**. One-off: the final text becomes the in-memory pending result and the bubble/tray show that it was kept. Continuous: the phrase becomes pending, continuous listening immediately enters Paused(auto, "focus changed") so no further phrase can land in the wrong field, and the user resumes explicitly after returning to the intended field. Pending text expires after 5 minutes or when a new session starts.
4. Even after a successful insertion, the last transcript stays in memory until the next session or expiry, so tray "Copy last transcript" can recover from a target that silently ignored input. Memory only, never disk.
5. If the target cannot be identified (Wayland, or accessibility APIs denied), insertion proceeds into the current focus with no focus-change protection. This is a documented limitation, not a hidden guarantee. Continuous mode on such a platform warns once before enabling.
6. **Password polling in continuous mode:** while Active, the system watcher checks the focused element every 250 ms where the platform supports it (Windows UIA, macOS AX, X11 AT-SPI best effort; macOS also checks `IsSecureEventInputEnabled`). A positive password signal from the target app triggers `Paused(auto, "password field")` before the next phrase. A timeout or unsupported app is not a positive signal and does not pause. Password fields inside elevated/protected windows on Windows or apps not exposing accessibility on X11 may be missed and are documented limitations. On Wayland this protection is unavailable. Auto-resume happens when detection reports a non-password focus (and no other auto reason remains), or on explicit resume after detection stops reporting the earlier password target.

### 5.4 Audio path

1. On start, enumerate the configured device by stable id; if absent, log a warning, use the system default, and show a non-blocking bubble/tray note. Missing selected device is retried at every stream open.
2. Open an input stream with cpal using the device's default supported input configuration; support `f32`, `i16`, `u16` sample formats and any channel count. **Stream lifetime:** one-off opens only while capturing; continuous Active keeps it open for as long as the state is Active (the OS microphone indicator stays on, and the mic/tray must show it). The stream is closed on pause, stop, auto-pause, sleep, lock, mic error and app quit. Reopening on resume rescans the device list.
3. Downmix channels to mono by averaging, convert to f32, and resample to 16 kHz. Use `rubato` with small fixed input blocks (target <= 20 ms added latency). Bypass resampling when the device is already 16 kHz mono. **[U block size and latency measured in M1]**
4. Compute RMS dBFS per 20 ms frame for the level meter and energy gate. The meter is a smoothed -60..0 dB scale sent to the UI at <= 30 Hz only when the mic or bubble is visible.
5. PCM lives only in bounded in-memory buffers. One-off holds at most 120 s (7.68 MB). Continuous holds a 300 ms pre-roll ring, the current phrase (hard maximum 120 s), and up to 5 s of next-phrase buffering while finalizing/inserting. Drop and overwrite buffers on finalize/cancel/pause/stop/sleep. No WAV or raw audio is ever written by the application. Runtime zeroisation is best-effort; Rust does not guarantee memory erasure.
6. On stream error: one-off cancels and returns to Idle with error; continuous closes the stream, cancels the phrase and enters Error (red) with "Microphone disconnected". A device-return watcher retries opening after the default/selected device reappears; otherwise the user resumes or retries from tray/settings. Nothing captured is inserted.

### 5.5 ASR worker and live text

- Feed 16 kHz mono PCM to `Session::push` in chunks aligned to `Models::chunk_ms()` (the value is read from the model, not hard-coded). Drain events after each push.
- Keep `committed: Vec<Word>` and the latest `partial: open + tail`. On `Commit`, append; on `Partial`, replace the preview; on `Replace`, replace `committed`. In one-off dictation `Eou` is diagnostic only. In continuous mode `Eou` may shorten the phrase pause (5.6).
- Preview text = assemble(`committed + partial.open + partial.tail`). Final text = assemble(committed after draining `finish()`; if a `Replace` event appears, it replaces committed words).
- **One-off:** one `Session` per utterance; insert final text only after `finish()` returns.
- **Continuous:** one fresh `Session` per phrase, created at speech onset and fed the 300 ms pre-roll plus live audio. At the phrase boundary call `finish()`, await the final words and insert once. While that happens, the audio thread keeps the next 5 s in a ring buffer; a new speech onset during that window starts the next phrase with its own pre-roll once the ASR worker is free. If the ring overflows because finalization is exceptionally slow, the oldest buffered audio is dropped and a warning status is shown; the current finalized phrase is still inserted. If a phrase's final text is empty (noise, non-speech, only non-text tokens), nothing is inserted and no error is shown.
- **Phrase separator in continuous mode:** consecutive phrases in the same target are joined naturally: before inserting a second or later phrase, if the previously inserted phrase into the same target does not end in whitespace and the new phrase does not start with whitespace or closing punctuation, insert one ASCII space first. One-off dictation never adds a trailing space. This is the only whitespace Voice2Type adds; it is configurable off in General ("Space between phrases", default on). **[U punctuation tests in M2]**
- Word assembly: for each word, if it is not the first and `!word.join`, insert one ASCII space; append `word.text` verbatim. No trimming of internal whitespace, no Unicode normalisation, no transliteration, no added trailing space. This preserves Bengali conjuncts and ZWJ/ZWNJ exactly.
- TinyASR threads: default `auto = min(2, performance-core physical count)` with at least 1; never oversubscribe low-end machines. `low_cpu = true` automatically on machines with <= 4 physical cores, when "Low CPU mode" is on, and on battery in continuous mode. **[U tuning in M0/M1]**
- Beam width default 4 (TinyASR default). If finalization targets are missed on the reference low-end device, evaluate beam 2/low-CPU mode before changing the default. Accuracy must not be reduced silently.
- Model loading happens on the ASR worker. When the language changes, the unfinished phrase is discarded, the new pack loads on the next session, and the old pack is dropped if no other active language needs it. Idle unload (never during Active continuous) drops `Models` and its VAD buffers. On Linux, optionally call `malloc_trim(0)` after unload; on macOS use `malloc_zone_pressure_relief`; Windows has no equivalent guarantee. Report measured RSS, not just "logical" freed memory. **[U actual reclamation per allocator]**

### 5.6 Energy gate, phrase boundary and auto-stop

This gate controls the microphone and phrase boundaries; TinyASR's own Silero VAD/EOU still decides what is speech and what becomes text.

- Frame: 20 ms at 16 kHz. Noise floor: 10th percentile of frame RMS over the last 1.5 s, initialised at -55 dBFS.
- Speech onset: RMS above `max(noise_floor + 9 dB, -45 dBFS)` for 3 consecutive frames, or one frame above -30 dBFS. In continuous mode onset starts a phrase and includes the preceding 300 ms from the pre-roll ring.
- Trailing silence: after speech, frames below `max(noise_floor + 6 dB, -50 dBFS)` count toward the pause after a 200 ms hangover.
- **One-off:** trailing silence finalizes after `silence_ms` (default 1200 ms) when auto-stop is on. Pre-speech timeout 8 s with no speech cancels. Hard stop 120 s finalizes what was captured. If auto-stop is off, only manual stop and hard stop apply.
- **Continuous phrase boundary:** a phrase ends when trailing silence reaches `phrase_pause_ms` (default 900 ms, range 600-1500 ms), or earlier when TinyASR emits `Eou` with `p >= 0.5` after at least 300 ms of trailing silence. Boundary finalization is `finish()`, then insertion after the target check. No pre-speech timeout applies in continuous mode; while Active with no speech the app stays in gate-only mode with no TinyASR session and no CPU-heavy work. Hard phrase maximum 120 s finalizes and inserts (if valid) then returns to Active.
- **Non-speech:** energy-gate onset on a cough, door or noise may start a phrase; TinyASR VAD produces empty text, or a final text that is only whitespace; nothing is inserted. Short blips under 150 ms above threshold are ignored by onset logic unless they exceed -30 dBFS for one frame; such a frame still requires TinyASR to produce text. No "empty phrase" errors are shown.
- Threshold constants are internal in v1, not user settings. Only auto-stop, one-off silence timeout, phrase pause and the phrase-space toggle are exposed.

### 5.7 Modifier release wait

Shortcut modifiers may still be physically held when text is inserted, especially with toggle mode, mic clicks or continuous phrases ending right after pressing a shortcut.

- Before any injection, poll platform key state (Windows `GetAsyncKeyState` for Shift/Ctrl/Alt/Win; macOS `CGEventSourceFlagsState`; X11 `XQueryKeymap`). Wait until all modifiers are released, polling every 10 ms for up to 600 ms.
- Do not synthesise key-up events for keys the user is physically holding. That changes real keyboard state and can leave modifiers stuck.
- After the wait, re-check the target, then inject. On Wayland no generic modifier query exists; wait 300 ms after the stop trigger or phrase boundary before paste, and document the residual race. **[U]**
- The same rule applies before direct Unicode injection; held Ctrl/Alt can turn text into shortcuts. In continuous mode, if modifiers are still held at phrase boundary and do not clear within 600 ms, keep the phrase pending and enter error/paused state rather than typing with modifiers held.

### 5.8 Insertion pipeline

Selection in Auto mode:

| Platform / text | Method | Reason |
| --- | --- | --- |
| Windows, ASCII/Latin | Direct Unicode `SendInput` with `KEYEVENTF_UNICODE` | Layout/IME independent; clipboard untouched. |
| Windows, any non-ASCII (including Bengali) | Clipboard paste (Ctrl+V) | Most faithful shaping through the target's own text engine, including conjuncts; clipboard restored. |
| macOS, ASCII/Latin | Direct Unicode `CGEventKeyboardSetUnicodeString` | Avoids clipboard churn. |
| macOS, non-ASCII | Clipboard paste (Cmd+V) | Consistent with terminal/browser text input and Bengali shaping. |
| X11, all text | Clipboard paste (Ctrl+V, or Ctrl+Shift+V for detected terminals) | X11 synthetic Unicode through keymap remapping is unreliable across layouts; clipboard is deterministic. |
| Wayland, all text | Clipboard paste where portal/libei and a clipboard route exist | Only viable generic route; otherwise pending/manual copy. |

Direct Unicode implementation:

- Windows: build `INPUT` batches of `KEYEVENTF_UNICODE` events from UTF-16 code units (pairs preserved; batch boundaries never split a surrogate pair). Check `SendInput` return count. No keycode/VK path, so the active keyboard layout and IME do not alter the characters. Do not hold modifiers.
- macOS: post `CGEvent` with `CGEventKeyboardSetUnicodeString` in chunks of at most 20 UTF-16 units, `keycode = 0`, no flags, via `CGEventPost(kCGHIDEventTap)`. Check Accessibility first and refuse direct insertion under secure input (`IsSecureEventInputEnabled`). **[U chunking/per-app behaviour tested in M3]**
- Direct injection APIs report only whether events entered the OS input stream, not whether the target consumed them. That is why the last transcript remains recoverable from the tray.

Clipboard paste implementation:

1. Re-check the target and modifier state.
2. Snapshot the clipboard in memory with `clipboard-rs`: plain text, HTML, RTF, PNG image, file list and available custom formats on Windows/macOS/X11. Cap snapshot size (default 64 MiB); if the snapshot is incomplete or too large, skip the clipboard method and report the limitation rather than silently destroying clipboard contents. Wayland uses `wl-clipboard-rs`/portal clipboard where supported, otherwise no automatic paste.
3. Write UTF-8 text as Unicode text. On Windows use `CF_UNICODETEXT` (BMP Bengali is directly representable; supplementary characters are converted to UTF-16 by the OS). Record the clipboard sequence number/change count after writing.
4. Send the paste chord: Ctrl+V (Ctrl+Shift+V for terminals), Cmd+V on macOS, through the platform injector. On Wayland send Ctrl+V through the RemoteDesktop/libei keyboard device.
5. Wait until the target has had time to request the clipboard: 400 ms default with an upper bound of 1.5 s, or an earlier signal where the platform exposes one. **[U exact timing per OS/app; tune in tests]**
6. Restore the snapshot only if the clipboard is still the text we wrote (sequence number/change count unchanged, or Wayland ownership check). If another app or the user changed it meanwhile, do not overwrite the newer content.
7. If writing the clipboard or sending the chord fails before the chord is sent, restore immediately and fall back to the other method. If pasting appears not to happen, there is no reliable universal detector; the transcript stays recoverable from the tray.

The snapshot is memory-only. A clipboard manager running in the target OS may still record the temporary transcript; that is outside Voice2Type's control and is disclosed in privacy documentation. In continuous mode the injector serializes phrases and finishes clipboard restore before the next phrase uses the clipboard; phrases that finalize meanwhile wait in a bounded two-entry queue, and a third pending phrase forces auto-pause with an error rather than dropping text silently.

### 5.9 Floating microphone, live bubble, tray and settings behaviour

**Rendering split:** the settings window and first-run setup use `eframe`. The floating mic, its right-click popup and the live-text bubble use a dedicated native host per platform that paints the same egui widgets through `egui_glow` (Windows/Linux) or `egui_wgpu` (macOS). The floating circular mic replaces the earlier mouse-passthrough, no-buttons overlay; that overlay is no longer a UI surface. Only the optional live-text bubble passes clicks through, while the circle itself and its open menu receive pointer input without taking keyboard focus. A normal eframe viewport cannot provide the required combination of no activation, clickable regions, shaped input regions, remembered position and layer-shell on Wayland. The M0 probe proves this host; if a platform's host fails the focus-spy gate, that platform does not ship a focus-stealing floating mic.

- **Mic shape and size:** a circular button, 32, 40 (default) or 52 logical px, DPI-scaled, with a subtle shadow for contrast. The circle carries an icon (microphone, spinner, pause bars, exclamation mark) so state is never conveyed by colour alone.
- **Interaction:** pointer down on the circle starts a potential click or drag. Movement under 4 logical px and release is a left click; at or beyond 4 px it becomes a drag that moves the window with the pointer (clamped to the work area), commits the new position on release and persists it after a 300 ms debounce. Right-click opens the in-window popup menu without taking keyboard focus. Clicks on the bubble pass through to the app beneath. The mic and its popup never call focus/activate APIs; the focused target app remains focused.
- **State colours (light/dark variants of the same hues):** grey idle; blue listening with a soft expanding pulse ring (1.6 s loop, disabled under reduced motion); spinner while processing/loading/finalizing; amber paused; red error. The selected opacity applies to the circle and bubble and never below 30%.
- **Right-click menu:** Language submenu (installed languages, active one checked, disabled note when fewer than two), Pause/Resume continuous listening (disabled in one-off/off state), Hide microphone, Settings..., Quit. Labels switch between Pause/Resume based on state. The menu uses full opacity and is large enough for touch/mouse (minimum 28 px rows).
- **Live-text bubble (optional, on by default while the mic is visible):** a rounded, non-interactive bubble anchored above the mic, up to 360 logical px wide and two lines high, showing shaped live partial text while a phrase is captured, or a short status/error ("No text field focused", "Focus changed - paused", "Microphone disconnected"). It flips below the mic when there is no room above and is clamped horizontally to the work area. It is click-through and never receives keyboard focus. Errors and hints hide after 4 s; partial text clears when the phrase is inserted or cancelled.
- **Hidden mic:** the mic and bubble are not shown. A tray icon with the same state colours/glyphs and tooltip is then the minimum live indicator. The state is also shown by the tray icon when the mic is visible, so hiding the mic loses no state information. On a desktop with no tray host and no usable floating mic, the app refuses to hide the mic while continuous listening is on (and refuses to enable continuous listening if neither indicator is available), explaining why in Settings.
- **Tray menu:** Continuous listening (checkable; On starts Active, Off stops); Pause continuous listening/Resume continuous listening (shown only while continuous mode is on); Start dictation/Stop dictation (shown only while continuous mode is off); Language submenu; Show/Hide microphone; Copy last transcript and Insert last transcript (shown only when a transcript is held); Settings...; Quit. On macOS the status item uses state-coloured non-template glyphs inside the menu bar; on Linux it is StatusNotifierItem via `tray-icon`'s `ksni` feature; on Windows a notification-area icon. Systems without a tray host (GNOME without AppIndicator, some tiling compositors) can still open Settings by launching the app again, `--settings`, or the Open settings shortcut.
- **Settings window:** exactly one settings window with four tabs: **General**, **Shortcuts**, **Languages**, **Appearance** (wireframes and states in section 6). It is hidden at startup unless first-run setup is incomplete or the user opens it. There is no separate insertion, startup or model window: those controls live in the four tabs. Settings use `eframe` with `accesskit` where available; all controls have labels and a logical keyboard focus order.
- **First-run setup:** a separate three-step window (Language, Shortcut and microphone, Startup). Its final Finish action marks onboarding complete, registers autostart by default unless the user unchecked it, and hides all windows; the app becomes resident in the tray.
- **Theme:** egui `ThemePreference::System`; light/dark palette follows OS changes live. No custom theme picker. **[V source]** Bengali text uses bundled Noto Sans Bengali (SIL OFL 1.1) so partials and settings render on minimal systems; egui lacks bidi/RTL layout, which Bengali and English do not need. **[V shaping / U Bengali correctness]**

### 5.10 Single instance, IPC and CLI

Use `interprocess` local sockets (Unix domain sockets, Windows named pipes) with a user-private endpoint and an `fs4` exclusive lock on a lock file held for the process lifetime. The endpoint accepts only a fixed command set:

- `OpenSettings`
- `Talk` (same as pressing talk once: starts/stops one-off when continuous mode is off; when continuous mode is on it only shows the hint)
- `TogglePauseContinuous` (same as Pause/Resume shortcut)
- `ToggleMicVisibility` (same as Show/Hide mic shortcut)
- `NextLanguage` (same as Switch language shortcut)
- `Quit`
- `Ping`

No arbitrary text, configuration, shortcut chords or model paths travel over IPC. Definitions:

- `voice2type` with no arguments: if another instance holds the lock, send `OpenSettings` and exit; otherwise start resident in the tray (or open first-run setup if onboarding is incomplete).
- `voice2type --autostart`: start quietly in the tray and never open a window unless onboarding is incomplete. If `resume_continuous` is on and onboarding is complete, continuous listening starts after 2 s.
- `voice2type --action talk|pause|toggle-mic|next-language|settings`: forward the matching fixed command to the running instance or start it and then forward. `--action talk` is the documented compositor-binding command for Wayland; the other actions let manual compositor keybindings cover every shortcut action. Manual bindings are toggle-style only.
- `voice2type --trigger` is kept as an alias for `--action talk`.
- `voice2type --settings`, `--quit`, `--version`, `--diagnose`.
- If the lock is held but IPC does not answer after retries, show "Voice2Type is already running but not responding" and exit; never start a second instance.

### 5.11 Lock, sleep, password-field auto-pause, resume and device changes

- **Event sources:** Windows `WTSRegisterSessionNotification` + `WM_WTSSESSION_CHANGE` (`WTS_SESSION_LOCK`/`WTS_SESSION_UNLOCK`) **[V docs]** and power suspend/resume (`WM_POWERBROADCAST`); macOS `NSWorkspaceWillSleepNotification`/`NSWorkspaceDidWakeNotification` and screen-lock/unlock distributed notifications (`com.apple.screenIsLocked`/`com.apple.screenIsUnlocked`, undocumented, verify in M3; display-sleep notifications are the fallback with a documented gap); Linux `org.freedesktop.login1` session `Lock`/`Unlock` signals and manager `PrepareForSleep(bool)` via `zbus`. **[U desktop behaviour]**
- **On lock or suspend while continuous mode is on:** immediately enter `Paused(auto)` with reason lock or sleep, close the audio stream, cancel any phrase being captured, and insert nothing from it. A phrase already fully inserted before the event stays inserted. If continuous mode is off, cancel any active one-off dictation the same way.
- **On unlock or resume:** if continuous mode is on, not user-paused, and every auto reason has cleared, re-enumerate audio devices, reopen the stream and return to Active. This is automatic and deliberate for lock/sleep auto-pause; it is what makes continuous listening resume after a reboot/sleep cycle when the startup resume setting is on. If the model was unloaded during a long pause, reload first (spinner) and then go Active. Never resume a cancelled one-off dictation.
- **Password-field auto-pause:** while continuous mode is Active, the watcher polls as described in 5.3. A positive detection enters `Paused(auto, "password field")` and closes the stream before the next phrase. It resumes automatically when detection no longer reports a password target and no other auto reason remains. On macOS a secure event input state also pauses. Password detection is unavailable on Wayland and best effort on Windows/X11; this limitation is shown in General ("Password-field pause: not available on this desktop").
- **Resume after reboot:** `resume_continuous` (off by default) combined with completed onboarding and an installed active-language model starts continuous listening 2 s after launch, including on the autostart launch. If the model is missing or fails, the mic is not opened and tray/mic show Error (red); installing the pack or switching language recovers without a restart.
- **Device changes:** audio device added/removed while idle or paused is picked up at the next stream open and when Settings shows the microphone list. A stream error during Active enters Error and the watcher retries when a device returns. A short unexpected callback gap is never a reason to insert partial text.

### 5.12 Workspace folder structure

```text
E:\Voice2Type\
  PLAN.md
  Cargo.toml
  Cargo.lock
  rust-toolchain.toml
  deny.toml
  crates\
    voice2type-core\        domain types, config schema/migration, one-off + continuous state machines,
                            text assembly, phrase separator, shortcut model, model catalog
    voice2type-asr\         TinyASR wrapper, per-phrase session driver, resampling adapter,
                            download queue/resume/verifier/store, fixtures
    voice2type-platform\    traits and cfg-gated backends:
      src\windows\          multiple hotkeys/tray, no-activate floating mic host, SendInput, UIA,
                            clipboard, WTS lock + power, password watcher
      src\macos\            CoreGraphics/AppKit, non-activating NSPanel mic host, Accessibility,
                            secure input, lock/sleep notifications, power
      src\linux\x11\        X11 target query, override-redirect mic host, enigo chords, clipboard-rs,
                            AT-SPI password watcher, logind
      src\linux\wayland\    layer-shell mic host, ashpd/zbus portals, reis/libei keyboard, clipboard
                            routes, logind, manual action fallback
      src\common\           modifier state, focus types, trait definitions
    voice2type-app\         binary crate, composition root, controller actor, audio service,
                            ASR worker, injector, download queue, IPC, CLI, logging
    voice2type-ui\          egui widgets: onboarding, four-tab settings, floating mic states,
                            live bubble, tray icon set, theme tokens, snapshot rendering
  assets\
    icons\                  app icons; tray state icons (idle, active, processing, paused, error)
    fonts\NotoSansBengali-Regular.ttf + OFL.txt
  tests\
    fixtures\               licensed WAV samples (bn, en), expected transcripts, manifests
    integration\            harnesses and target-app scripts, focus-spy helpers
  packaging\
    windows\                WiX manifest, installer assets
    macos\                  Info.plist, entitlements, bundling/sign/notarize scripts
    linux\                  .desktop, deb/rpm metadata, icons, AppStream metadata
  scripts\                  build, package, privacy-audit, benchmark helpers
  docs\                     architecture, privacy, platform support matrix, design notes, test instructions
  tools\                    benchmark and comment-lint helper crates
```

### 5.13 Delivery rules for Phase 2

- **No inline code comments** in delivered implementation files: no `//`, `///`, `//!`, `/* */` in Rust; use README/PLAN for explanations. A token-aware `cargo xtask lint-comments` check runs in CI. No commented-out code.
- **Complete files only.** Every write/edit delivers a whole usable file; no snippets with "rest unchanged", no ellipses in place of code.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `cargo deny check`, and the comment lint must pass before a milestone is accepted.
- Never commit generated models, build output, signing secrets or audio captured from users. Committed WAV fixtures require a licence and attribution.

## 6. Design

### 6.1 Principles and visual language

- **Very simple and clean.** Standard OS window decorations for Settings and Setup, generous spacing, system UI font, one accent colour for active state, no illustrations, no custom title bar and no decorative motion. The only animation is the listening pulse and the processing spinner.
- **System light/dark.** The palette follows the OS appearance live and is never user-selectable. Light: near-white surfaces, dark text, blue accent. Dark: dark neutral surfaces, light text, same accent hues lightened for contrast. Contrast targets WCAG AA for text and controls.
- **State language.** Grey = idle/off; blue = listening/active with a soft pulse ring; spinner = processing/loading/finalizing; amber = paused; red = error. Every state also has an icon, label or tooltip, so colour is never the only signal.
- **One settings window, four tabs:** General, Shortcuts, Languages, Appearance, always in that order. Changes save immediately; there is no OK/Cancel. Recording a shortcut commits only after successful registration. First-run setup is a separate three-step window and closes into the tray.
- **Text.** Bundled Noto Sans Bengali renders Bengali partials, settings and wireframe examples; system fallback covers other scripts. English UI labels in v1. Bengali is LTR; egui's missing bidi/RTL support is not exercised.

### 6.2 First-run setup

A compact 560 px-wide window with three steps and no other windows behind it. Microphone permission is requested only when the user first tests or uses the microphone; model download happens only when the user clicks the install button.

```text
+--------------------------------------------------------------+
|  Voice2Type setup                                   Step 1/3 |
|                                                              |
|  Choose language packs                                       |
|  Pick one or more. One pack can cover several languages.      |
|                                                              |
|  [x] Bengali (bn)                          35.8 MB           |
|      Bengali only                                            |
|  [ ] English (en)                          33.4 MB           |
|      English - Russian - Ukrainian                           |
|  Search packs [.......................................]      |
|                                                              |
|  1 pack selected - 35.8 MB                                   |
|                                                              |
|                      [ Skip for now ]  [ Install and continue ]|
+--------------------------------------------------------------+
```

```text
+--------------------------------------------------------------+
|  Shortcut and microphone                             Step 2/3 |
|                                                              |
|  Talk shortcut   [ Ctrl + Alt + Space ]                     |
|                  (.) Hold to talk   ( ) Tap to start/stop    |
|                                                              |
|  Microphone      [ System default        v ]                 |
|  Level           [ ||||||................ ]          [ Test ] |
|                                                              |
|  You can change both later in Settings.                      |
|                                                              |
|                                  [ Back ]  [ Continue ]      |
+--------------------------------------------------------------+
```

```text
+--------------------------------------------------------------+
|  Startup                                             Step 3/3 |
|                                                              |
|  [x] Start Voice2Type when I sign in                         |
|      Runs quietly in the background with a tray icon.        |
|                                                              |
|  [ ] Resume continuous listening after startup               |
|      Off: Voice2Type starts idle. Turn continuous listening  |
|      on whenever you need it.                                |
|                                                              |
|                                  [ Back ]  [ Finish ]        |
+--------------------------------------------------------------+
```

- Install and continue shows per-row progress and Cancel; Continue remains available while downloads finish only if at least one pack is installed; Skip for now enters the app with no model and a clear "No language installed" state.
- Finish writes `onboarding_complete = true`, registers autostart when the pre-checked box is on (the default), hides the setup window and starts resident in the tray. If `resume_continuous` is on, continuous listening starts after 2 s when a model for the active language is installed; if no such model is installed, nothing is captured and the mic/tray show Error "Model not installed" until a covering pack is installed or another installed language is chosen. With `resume_continuous` off the app stays idle (grey).
- On macOS launched from a mounted DMG/translocated path, Setup disables the autostart checkbox with "Move Voice2Type to Applications to start with your Mac" and leaves it off until the next launch from Applications. The user can still finish setup.

### 6.3 Settings window

A single window, default 780 x 620 logical px, minimum 680 x 520, resizable, ordinary OS decorations. Tabs are a fixed row under the title. Every tab scrolls vertically if needed.

```text
+--------------------------------------------------------------------------+
| Voice2Type                                                               |
| [ General ]   Shortcuts   Languages   Appearance                        |
|--------------------------------------------------------------------------|
| tab content                                                              |
+--------------------------------------------------------------------------+
```

**General tab**

```text
+--------------------------------------------------------------------------+
| [ General ]   Shortcuts   Languages   Appearance                        |
|--------------------------------------------------------------------------|
| Startup                                                                  |
|   [x] Start Voice2Type when I sign in                                    |
|   [ ] Resume continuous listening after startup                          |
|       Starts continuous listening 2 s after launch if a model is ready.  |
|                                                                          |
| Continuous listening                                                     |
|   [ ] Listen continuously and type each phrase after a pause             |
|       State: Off        Pause/Resume shortcut: Ctrl+Alt+P                |
|       Requires a language pack. [ Open Languages ]  (when none installed)|
|                                                                          |
| Microphone                                                               |
|   Microphone [ System default             v ]          [ Test ]            |
|   [ x ] Auto-stop after silence  [ 1.2 s v ]  (one-off dictation)        |
|   Continuous phrase pause        [ 0.9 s v ]                            |
|   [x] Space between phrases in continuous mode                           |
|                                                                          |
| Model and insertion                                                      |
|   Idle unload  [ 10 minutes v ]   Insertion  [ Auto v ]                  |
|   Terminal paste [ Auto v ]                                              |
|                                                                          |
| System                                                                   |
|   Microphone: Ready   Accessibility: Ready   Model: Bengali (bn) ready   |
|   Password-field pause: Available / Not available on this desktop        |
+--------------------------------------------------------------------------+
```

- Changing the continuous checkbox on starts continuous listening immediately (or shows the inline "needs a language pack" warning and does not turn on). Off stops it.
- "Pause/Resume shortcut" line is informational text, not a second binding control.
- Status rows are read-only diagnostics with short explanation tooltips; no telemetry.
- Auto-stop fields are disabled when auto-stop is off. Idle unload is 0-240 minutes; 0 shows "immediately". Phrase pause range is 0.6-1.5 s.

**Shortcuts tab**

```text
+--------------------------------------------------------------------------+
| General   [ Shortcuts ]   Languages   Appearance                        |
|--------------------------------------------------------------------------|
| Action                 Shortcut                On    Mode               |
| Talk                   [ Ctrl+Alt+Space ]      [x]   (.) Hold           |
|                                                     ( ) Start/stop      |
| Pause/Resume           [ Ctrl+Alt+P ]          [x]                      |
|   continuous listening                                                  |
| Show/Hide microphone   [ Disabled - Record ]   [ ]   Suggested: Ctrl+Alt+H|
| Switch language        [ Disabled - Record ]   [ ]   Suggested: Ctrl+Alt+L|
| Open settings          [ Disabled - Record ]   [ ]   Suggested: Ctrl+Alt+Comma|
|                                                                          |
| [ Reset all to defaults ]                                                |
|                                                                          |
| Note: Windows reserves Windows-key combinations (including Win+H, voice  |
| typing) and F12. macOS and Linux desktops reserve some system shortcuts. |
| A chord that cannot be registered is shown as a conflict.               |
+--------------------------------------------------------------------------+
```

- Clicking a shortcut field opens the recorder: `Press the keys...` with live chord display; Escape cancels. Modifier-only input is ignored. A chord needs at least one non-modifier key plus one of Ctrl/Alt/Shift/Command/Option/Super, or a function key (F1-F24 except reserved F12 on Windows). Plain letters are rejected.
- On save the candidate is registered first. Success unregisters the old chord and saves. Failure or conflict keeps the old chord, shows `Ctrl+Alt+H is already used by another app or reserved by the system`, and offers Try again/Cancel. Assigning a chord already used by another Voice2Type action is an in-app conflict and rejected. Re-enabling a disabled row records a chord first.
- On Windows, Win-key chords and F12 are rejected with the reserved explanation (Win+H is Windows voice typing). On macOS known reserved system chords are rejected/flagged; all candidates still go through real registration. On X11 Super combos are attempted and conflicts reported from registration. On Wayland portal mode the rows are read-only with a "Change shortcuts in system dialog" button; when the portal supports it the compositor dialog also handles reset, and the app shows the actual bindings returned.
- Reset all returns Talk to `Ctrl+Alt+Space` (macOS `Ctrl+Option+Space`), Pause/Resume to `Ctrl+Alt+P` (macOS `Ctrl+Option+P`), enables those two, and disables the other three with their suggested chords shown. On X11/macOS/Windows reset re-registers immediately and reports any conflict without losing working bindings.
- Manual Wayland binding help appears under the rows when the portal is unavailable: `voice2type --action talk|pause|toggle-mic|next-language|settings`.

**Languages tab**

```text
+--------------------------------------------------------------------------+
| General   Shortcuts   [ Languages ]   Appearance                       |
|--------------------------------------------------------------------------|
| Active language: [ Bengali (bn) v ]   (from installed packs)             |
| Search packs [........................................]   [ Import file... ]|
|                                                                          |
| [x] bn.tzf.gz                Bengali                       35.8 MB       |
|                              Not installed                    [ Install ] |
| [ ] en-ru-uk.tzf.gz          English - Russian - Ukrainian  33.4 MB      |
|                              1 pack covers 3 languages       Installed    |
|                                                              [ Remove ]   |
| [ ] gu-bn-pa-si-or-as.tzf.gz Gujarati - Bengali - Punjabi - ...  38.3 MB |
|                              1 pack covers 6 languages       Paused       |
|                              9.7 / 38.3 MB                   [ Resume ]   |
| [x] ...another pack...       ...                            Queued        |
|                                                                          |
| 2 packs selected - 74.1 MB                     [ Install selected (2) ]  |
|                                                        [ Clear partials ] |
+--------------------------------------------------------------------------+
```

- Example rows show the state set; the real list is generated from the pinned catalog and is searchable by language or file name. Empty search shows "No packs match"; no installed packs shows Active language "None - install a pack".
- Row states: **Not installed** with Install; **Queued** with Cancel; **Downloading** with `42%  [######------] 16.1 / 38.3 MB  [ Cancel ]`; **Paused** (user cancelled) with bytes kept and Resume; **Verifying checksum...**; **Installing...**; **Installed** with Remove; **Error** with message, short expected/actual hash on mismatch, Retry and Remove. Progress and Cancel/Resume are per row; one download runs at a time.
- Coverage is always visible in words ("1 pack covers 3 languages") and language chips; clicking a checked row's language names is not required. The active language list only includes languages from installed packs and marks when another installed pack also covers the active language.
- Installing does not silently change the active language. If the active language has no provider, installing a covering pack selects that language if no other active language is available. Removing the active pack's last provider follows 4.3 and immediately updates the mic/tray state.
- Import file accepts `.tzf.gz` or `.tzf`, verifies known hashes, labels unknown packs "Local - unverified" after a successful TinyASR load, and never queues a download.

**Appearance tab**

```text
+--------------------------------------------------------------------------+
| General   Shortcuts   Languages   [ Appearance ]                        |
|--------------------------------------------------------------------------|
| Microphone button                                                        |
|   [x] Show floating microphone                                           |
|       Small ( ) 32      Medium (.) 40      Large ( ) 52                  |
|   Opacity  [####################] 100%                                   |
|   [x] Show live text bubble                                              |
|   Position: Bottom-right of primary display             [ Reset position ]|
|                                                                          |
| Theme                                                                    |
|   Follow system (currently Dark) - changes automatically with the OS     |
|                                                                          |
| Preview                                                                  |
|   (idle)   (listening)   (processing)   (paused)   (error)                |
+--------------------------------------------------------------------------+
```

- Size changes apply immediately and keep the mic's centre inside the work area; the window resizes around the new diameter. Opacity affects the circle and bubble; the menu stays fully opaque.
- "Show floating microphone" is disabled with an explanation on GNOME Wayland or any desktop that cannot provide a non-focus floating host. If it is turned off and no tray host exists while continuous listening is on, the checkbox is blocked with "A tray icon or the floating microphone must stay visible while listening continuously."
- Reset position restores the default bottom-right work-area position on the primary display.
- Theme is informational only. Preview shows the five mic states in the current theme; selecting a preview state is not possible.

### 6.4 Floating microphone states

| State | Circle | Live-text bubble (if enabled) | Tray icon | When |
| --- | --- | --- | --- | --- |
| Idle / Off | Grey neutral circle with mic glyph; 100% default opacity | Hidden | Grey | One-off ready; continuous mode off |
| Listening / Active | Blue circle with mic glyph and soft expanding pulse ring | Partial text while speaking, otherwise "Listening..." or hidden | Blue | One-off listening; continuous Active (also while gate waits silently) |
| Processing | Neutral circle with spinner arc; no pulse | "Processing..." or remains on last partial until cleared | Spinner glyph | Model loading, phrase finalizing, language switch, clipboard insertion |
| Paused | Amber circle with pause glyph; no pulse | "Paused", "Paused - password field", "Paused - screen locked", or "Paused - focus changed" | Amber | Continuous user pause or auto-pause only; never in one-off |
| Error | Red circle with exclamation glyph | Short message for 4 s, then error icon remains; persistent device/model error available as tooltip | Red | Missing model, microphone error, injection failure, checksum/load failure |
| Hidden | Not drawn | Not drawn | Same state colours/glyphs; minimum required indicator | User hid the mic; state remains fully visible in the tray |

### 6.5 Floating microphone, bubble and right-click wireframes

```text
Idle             Listening              Processing         Paused           Error
 (mic)           ((mic))                (spinner)          ( || )           ( ! )
 grey            blue + soft pulse      spinner            amber            red
```

```text
          +----------------------------------------------+
          | live partial text or short status...        |
          +----------------------------------------------+
                            (( mic ))
```

```text
                                   +------------------------------+
                                   | Language                  >  |
                                   | Pause continuous listening   |
                                   | Hide microphone              |
                                   | Settings...                  |
                                   | Quit                         |
                                   +------------------------------+
                                              (( mic ))
```

```text
  Language >   +-------------------------------+
               | Bengali (bn)              *   |
               | English (en)                  |
               | Russian (ru)                  |
               | Ukrainian (uk)                |
               +-------------------------------+
```

- The Language submenu lists only languages covered by installed packs; it shows "(no other languages installed)" when only one is available. A note in the submenu or tooltip can show which pack provides a language.
- The Pause row reads "Pause continuous listening" while Active, "Resume continuous listening" while Paused, and is disabled with "Only available in continuous listening" when continuous mode is off. Pausing is immediate; stopping continuous mode is the mic click while Active, the tray Stop item, or turning the setting off.
- The menu opens adjacent to the circle, clamped to the work area, is fully opaque, and closes on selection, Escape, or a click elsewhere without changing the target app's focus.

### 6.6 Tray states and menu

```text
Tray icon:  (mic grey)   (mic blue)   (spinner)   (pause amber)   (! red)
Tooltip:    "Voice2Type - Idle" ... "Voice2Type - Listening continuously"
```

```text
+--------------------------------------------+
| [v] Continuous listening                   |
|     Pause continuous listening             |
|     -------------------------------------- |
|     Language                           >   |
|     Hide microphone                        |
|     -------------------------------------- |
|     Copy last transcript                   |
|     Insert last transcript                 |
|     -------------------------------------- |
|     Settings...                            |
|     Quit                                   |
+--------------------------------------------+
```

- When continuous mode is off the first two lines become "Start dictation" and an unchecked "Continuous listening" item; "Stop dictation" appears while one-off listening. Pause/Resume appears only while continuous mode is on. Copy/Insert transcript appear only when text is held in memory.
- The tray icon is present from first launch (when a tray host exists) and always mirrors the state colours and glyphs of the mic. Hiding the mic never hides the state.

### 6.7 Interaction details

- **Pointer:** press on the circle; move 4 px starts a drag; release without drag is a click. Dragging updates position live and saves it 300 ms after release. Off-screen positions are clamped using the display's current work area and scale.
- **Focus:** clicking, dragging, right-clicking, opening the popup, hovering or showing/hiding the mic never activates or focuses Voice2Type. Only opening Settings/Setup or a notification action that explicitly says so may focus a Voice2Type window. The focus-spy tests in M0/M1/M3 assert this for every pointer action.
- **Feedback timing:** visual state changes target <= 100 ms after click/shortcut/state event; pulse period 1.6 s with reduced-motion static halo; spinner 1 s rotation. No flashing. Bubble transitions are instant or a <= 120 ms fade, disabled with reduced motion.
- **Transient messages:** language switched ("Language: Bengali"), "Continuous listening is on - use Pause/Resume", "Continuous listening is off", "No text field focused", "Microphone disconnected", "Focus changed - paused", "Checksum mismatch - download removed". Messages appear in the bubble if visible, otherwise as a tray tooltip/notification where supported; they never steal focus.
- **Empty and unavailable states:** the mic is not drawn when hidden; when hidden and no tray exists, Settings and the mic toggle are disabled with the reason; continuous mode cannot be enabled without a model, without insertion permission, or without a live indicator. Each case explains the next step in place.
- **Settings accessibility:** all controls are keyboard reachable with visible focus in the settings window; mic/tray states have accessible names/tooltips; right-click menu rows are at least 28 px high; important text meets contrast targets.

## 7. Platform integration, limits and workarounds

### 7.1 Minimum versions and CPU requirements

| Platform | Minimum OS | Architectures | CPU / GPU | Notes |
| --- | --- | --- | --- | --- |
| Windows | Windows 10 22H2 (build 19045) and Windows 11 | x86-64 | x86-64 with SSE2; AVX recommended for TinyASR's fast integer path; AVX2/AVX-512 VNNI optional. OpenGL 2.1+ driver for the egui renderer. **[V TinyASR runtime dispatch; U exact GL floor]** | cpal supports Windows 8+; app floor chosen for a supported, testable baseline. WASAPI, WTS session notifications and UIA available. |
| macOS | macOS 14.2 Sonoma | Apple Silicon arm64 and Intel x86-64, universal2 | arm64 with NEON baseline; `dotprod`/`i8mm` used when present. Intel x86-64 SSE2; AVX used when present. Metal-capable GPU for wgpu UI. **[V cpal floor; U GPU floor]** | cpal 0.18.2 CoreAudio minimum is 14.2. macOS x64 allowed by Rust; test hardware is an open logistics item. |
| Linux X11 | Ubuntu 22.04 LTS / Debian 12 / equivalent with glibc >= 2.35, kernel 5.15+ | x86-64 and arm64 | x86-64 SSE2 baseline; AVX recommended. arm64 ARMv8-A with NEON. OpenGL 2.1+/GLES 3 driver and compositing manager for a transparent mic (XShape fallback otherwise). **[V TinyASR; U distro floor]** | Built against glibc 2.35. Runtime packages: ALSA, X11/XKB, libGL/libEGL, AT-SPI bus for best-effort password pause. |
| Linux Wayland | Same distro floor; compositor must expose layer-shell for the floating mic and portals for shortcuts/paste; a StatusNotifier host is required if the mic is hidden | x86-64 and arm64 | Same as X11, EGL/GLES 3 for layer-shell surfaces | Wayland support is capability-tiered (7.5). GNOME has no floating mic and needs a tray host for continuous listening with the mic hidden. |

TinyASR facts behind the CPU column: the pinned source detects x86 AVX/AVX2/AVX-512 at runtime, uses an X86 INT8 path when AVX is present, and otherwise falls back to an f32 path; aarch64 picks NEON/dotprod/i8mm paths at runtime with scalar/NEON fallbacks. No AVX2-only build is required. **[V]** If the egui renderer cannot initialize OpenGL on a machine, the floating mic cannot draw; the app still runs with the mic hidden and a tray icon where available, and records the renderer failure in diagnostics. **[U M0/M1]**

### 7.2 Windows

- **Global shortcuts:** `global-hotkey` uses `RegisterHotKey` per action. Registration failure when another app owns the chord is detected and shown as a conflict. The Windows backend emits press and release (release is polled at about 10 ms), so hold-to-talk and toggle both work. **[V source]** Microsoft documents that shortcuts involving the Windows key are reserved for the operating system and that F12 is reserved; the recorder rejects Win-key chords (including Win+H, which opens Windows voice typing) and F12 instead of registering them. **[V docs]**
- **Floating mic host:** an ownerless topmost layered window (`WS_EX_LAYERED|WS_EX_TOOLWINDOW|WS_EX_NOACTIVATE|WS_EX_TOPMOST`, `WS_EX_TRANSPARENT` only for the bubble surface) shown with `SW_SHOWNOACTIVATE`; `WM_MOUSEACTIVATE` returns `MA_NOACTIVATE`; no taskbar button or Alt-Tab entry. Painting is egui via `egui_glow` into the layered window (transparent background). Hit-testing is done on the circle (plus the popup when open); the bubble area returns transparent. Drag uses mouse capture and `SetWindowPos` with `SWP_NOACTIVATE`; monitor DPI is respected; click-versus-drag threshold and position memory follow 5.9. Wintabs/Alt-Tab must never list the mic. **[U M0/M1 focus spy]**
- **Tray and autostart:** `tray-icon` notification-area icon with five state bitmaps and tooltip; `auto-launch` writes the per-user `HKCU\...\Run` entry. The app registers it during setup completion by default, only after the user sees the checked option; no admin rights required. No tray host problem exists on standard Windows Explorer shells (tray may be collapsed in the overflow area; the icon still exists).
- **Continuous mode and auto-pause:** keep the WASAPI stream open while Active. `WTSRegisterSessionNotification` + `WTS_SESSION_LOCK`/`WTS_SESSION_UNLOCK` and `WM_POWERBROADCAST` suspend/resume drive auto-pause/resume. **[V docs]** Poll UI Automation (`IsPasswordProperty`) on the focused element every 250 ms while Active; a positive password signal pauses. Elevated/protected windows may not be inspectable and are not detected (limitation shown in General).
- **Insertion:** direct Unicode via `SendInput`, clipboard paste via Unicode clipboard + Ctrl+V; full clipboard snapshot/restore uses `clipboard-rs`.
- **Limit: elevated windows (UIPI).** A normal-integrity process cannot send input to an elevated window. Before insertion, compare the target process integrity level with ours where possible; if the target is higher, do not attempt injection: keep the transcript pending with "Target is running as administrator" and instructions. In continuous mode, focus/insertion failure pauses with reason. Workaround: user runs Voice2Type as administrator, or copies the last transcript and pastes manually. Automatic elevation is not used because the UAC prompt steals focus. **[U implementation, documented Windows behaviour]**
- **Limit: secure desktop / protected processes.** Lock screen, UAC prompts, DRM-protected and anti-cheat-protected windows cannot be injected into. The lock screen triggers auto-pause via WTS; UAC is not injected. Not supported.
- **Limit: elevated Voice2Type and autostart.** If the user opts to run elevated, normal per-user autostart entries launch non-elevated; a scheduled task with highest privileges is required and is not created automatically (open question default).
- **Permissions:** microphone privacy setting must allow desktop apps; check and deep-link to Settings if capture fails. Accessibility permission is not needed on Windows.

### 7.3 macOS

- **Global shortcuts:** `global-hotkey` uses Carbon hotkeys and emits pressed and released events, including modifier handling. Requires no Accessibility permission. **[V source]** Every action registers its own hotkey; conflicts are reported from failed registration. The recorder accepts Command/Option/Control chords except chords the OS reserves; known reserved combinations (for example Cmd+Space, Cmd+Tab, Cmd+H, Cmd+Q) are rejected or flagged before registration, and real registration is the final check. **[U reserved-list testing]**
- **Permissions:** Microphone (TCC) with `NSMicrophoneUsageDescription`; Accessibility (`AXIsProcessTrustedWithOptions`, `kAXTrustedCheckOptionPrompt`) for synthetic keyboard events and focused-element/password checks. Listening actions and continuous mode are blocked with a permission card until Accessibility is granted, because text cannot be inserted without it. After granting, the app detects trust changes and offers a relaunch if required. Denied permissions show a button to open the relevant System Settings pane. **[U exact pane URLs/TCC prompts tested in M3]**
- **Floating mic host:** a borderless, transparent `NSPanel` subclass with `NSWindowStyleMaskNonactivatingPanel`, `canBecomeKey = false`, `canBecomeMain = false`, `hidesOnDeactivate = false`, `level = .statusBar` (or floating), `collectionBehavior = canJoinAllSpaces | fullScreenAuxiliary`, and a custom content view whose `hitTest` returns the view only for the circle (and popup when open) and nil for the bubble, so clicks land in the target app beneath. Mouse-down/drag/up are delivered without activating the owning app or changing the key window; drag calls `setFrameOrigin`. The status item and mic share state. `LSUIElement = true` keeps the app out of the Dock; opening Settings activates the app normally only for that window. Right-click uses the egui popup inside the panel, not a native menu that could activate the app. **[U M0/M3 focus spy; non-activating click delivery is the key spike]**
- **Continuous mode and auto-pause:** keep the CoreAudio stream open while Active. `NSWorkspaceWillSleepNotification`/`NSWorkspaceDidWakeNotification` handle sleep/wake. Screen lock/unlock uses distributed notifications `com.apple.screenIsLocked`/`com.apple.screenIsUnlocked` as an unverified lead; verify in M3. If unreliable, pause on display sleep and document the gap. **[U]** Password detection uses `AXSecureTextField` role/subrole of the focused element plus `IsSecureEventInputEnabled`; a positive signal pauses continuous mode. Without Accessibility, password checks and insertion are unavailable.
- **Insertion:** direct Unicode via `CGEventKeyboardSetUnicodeString`; clipboard paste via Cmd+V; snapshot/restore through `clipboard-rs`. Refuse insertion when `IsSecureEventInputEnabled` is true (password fields and some terminals/secure apps). **[U]**
- **Tray and autostart:** `tray-icon` uses `NSStatusItem` with state-coloured non-template glyphs and tooltip; menu-bar-only app. `auto-launch` supports `SMAppService` on macOS 13+. Because SMAppService registers the running `.app`, setup enables autostart by default only when running from the installed copy in `/Applications`. From a DMG/translocated path or a build directory the checkbox is disabled with the move-to-Applications explanation. **[V auto-launch README]**
- **Signing:** release builds need Developer ID signing, hardened runtime, notarisation and stapling. Ad-hoc signing is enough for development but TCC permissions can reset when the signature changes. Entitlement `com.apple.security.device.audio-input` is required with hardened runtime.
- **Intel Macs:** universal2 binary; validate on real Intel hardware or a macOS 14.2 x64 VM. No Blood path exists here; Rust path is supported.

### 7.4 Linux X11

- **Shortcuts:** `global-hotkey` X11 backend uses `XGrabKey`, handles CapsLock/NumLock/ScrollLock masks, and emits press and release from `KeyPress`/`KeyRelease`, so hold and toggle both work. Multiple actions register separately. Super/Win chords are passed to `XGrabKey`; if the desktop environment already grabbed them, registration fails and is shown as a conflict. X11 only; not a Wayland solution. **[V source]**
- **Target/focus/password:** active window from `_NET_ACTIVE_WINDOW`, `WM_CLASS` for terminal detection, `XQueryKeymap` for modifier wait. Password detection polls the focused accessible role over AT-SPI2 (`atspi` crate) for apps that expose accessibility (GTK/Qt etc.); it is best effort and unavailable for apps without the accessibility bridge. Failure to reach the bus means "not available", not a pause. **[U M3]**
- **Floating mic host:** an override-redirect, topmost, skip-taskbar window that never takes keyboard focus and does not appear in the taskbar/pager or respond to window manager focus. Transparent visuals need a compositing manager; without one, use an XShape circular window (opaque circle) and a separate click-through bubble window with an empty input shape. Input shape covers only the circle (and popup when open); drag uses `XMoveWindow`; position is stored in work-area coordinates and clamped; per-monitor scale is computed from XRandR. Right-click popup is an override-redirect child positioned next to the circle. **[U M0/M3 focus spy]**
- **Insertion:** always clipboard paste; Ctrl+V or Ctrl+Shift+V for known terminal classes. Clipboard snapshot/restore via `clipboard-rs`. XTEST via `enigo` sends chords.
- **Tray:** `tray-icon` with `ksni` backend (pure D-Bus StatusNotifierItem; no GTK/AppIndicator link dependency). The desktop panel must host SNI; GNOME needs the AppIndicator extension. Without a host, the mic cannot be hidden while continuous listening is on; the state is shown on the floating mic.
- **Autostart:** `auto-launch` writes an XDG autostart entry in `~/.config/autostart`; enabled by setup completion by default (checked option).
- **Continuous auto-pause:** logind D-Bus `Lock`/`Unlock` on the session and `PrepareForSleep(bool)` drive auto-pause/resume via `zbus`; keep the stream closed while paused. **[U desktop behaviour; verify GNOME/KDE/Xfce lock paths in M3]**

### 7.5 Linux Wayland

Wayland deliberately provides no generic global key grab, no global focused-window query, no background clipboard write, no generic always-on-top positioning, and no password-field API. There is no honest way to promise identical features on every compositor. Voice2Type detects capabilities at runtime and exposes them in Settings and the support matrix.

| Capability | Route | Coverage / limit |
| --- | --- | --- |
| Global shortcuts (five actions) | `org.freedesktop.portal.GlobalShortcuts` through `ashpd`/`zbus`, or manual binding to `voice2type --action ...` | The v2 specification documents `Activated` and `Deactivated` signals and `BindShortcuts`; the portal dialog lets the user confirm/edit bindings and resolves conflicts. Whether `Deactivated` fires on key release is backend-dependent; test in M4. If not, Talk is toggle-only via the portal with a notice. Manual compositor bindings are universal but toggle-only. **[V spec / U backend]** |
| Manual action bindings | `voice2type --action talk|pause|toggle-mic|next-language|settings` via local IPC | Works with any compositor the user can configure (Sway `bindsym`, Hyprland `bind`, GNOME custom shortcut, KDE custom shortcut). Each key press invokes the action once; hold-to-talk is not possible through this path. |
| Insertion | `RemoteDesktop` portal + libei (EIS) keyboard device via `ashpd` and `reis`, sending Ctrl+V; no direct Unicode | Requires a one-time consent dialog; persistence via `persist_mode`/`restore_token` where the portal supports it. [V spec] Missing portal or denied consent means no automatic insertion; the app falls back to copy/pending. GNOME/KDE portals are primary test targets; wlroots coverage is experimental. **[U]** Enigo's own Wayland/libei features are experimental and are not the primary path. **[V enigo README]** |
| Clipboard | RemoteDesktop-session Clipboard portal where offered, or `wl-clipboard-rs` on compositors exposing `ext-data-control-v1`/`wlr-data-control`; restore guarded by ownership | GNOME/KDE without portal clipboard support: no reliable automatic clipboard write from the background. The app uses portal clipboard as documented if the compositor provides it; otherwise no automatic paste and the transcript is pending for manual copy. **[U availability]** |
| Floating microphone, right-click popup, bubble | `zwlr_layer_shell_v1` overlay surface with `keyboard_interactivity = none`, alpha pixel format, input region limited to the circle; bubble as a second surface with empty input region; popup surface while open | Works only where the compositor exposes layer-shell. KDE KWin, Sway, Hyprland, Niri and River are reported to support it; verify on KDE/Sway/Hyprland in M4. Dragging updates layer margins for the anchored edge, so position is remembered relative to the chosen output; exact placement follows compositor anchor rules. **[U layer-shell support; V GNOME does not implement it]** |
| GNOME Wayland floating mic | None | GNOME Mutter has no layer-shell. A normal toplevel can take keyboard focus when clicked and cannot choose its position, so it does not meet the requirements. Settings disables the floating mic with "Not available on GNOME Wayland". |
| Tray | StatusNotifierItem via `tray-icon` `ksni` | Requires an SNI host; GNOME needs the AppIndicator extension. Without a host, launch the app again or run `voice2type --settings`; autostart still works. |
| Live indicator invariant | Floating mic where available, tray icon otherwise | Continuous listening cannot be enabled (and hide-mic is refused) when neither a usable floating mic nor a tray host exists, because the microphone's live state could not always be shown. GNOME Wayland without AppIndicator therefore has no continuous listening; with AppIndicator it works with the mic hidden and tray state visible. |
| Focus-change detection and password-field pause | None | No generic focused-window or secure-field query exists. Insertion goes to whatever has focus at phrase boundary; continuous mode warns and auto-pauses only on explicit signals (lock, sleep). Password fields cannot be detected. The user can always pause/stop instantly by shortcut, tray, or mic where available. |
| Lock / sleep auto-pause | logind D-Bus `Lock`/`Unlock` and `PrepareForSleep` via `zbus` | Same as X11; works on systemd desktops. Without logind, only suspend/resume where exposed applies; documented in Settings. **[U]** |

**Wayland tiers (runtime-detected; shown in General/About):**

- **Tier A - full Wayland feature set:** layer-shell + GlobalShortcuts (or manual bindings) + RemoteDesktop/libei + clipboard route. Expected on KDE Plasma 6; verify. Floating mic, shortcuts, continuous mode (with the mic visible) and paste work; password detection and focus-change protection do not. A tray host is still needed to hide the mic while continuous listening is on.
- **Tier B - tray-only continuous:** no layer-shell (GNOME Wayland) but a StatusNotifier host exists (GNOME AppIndicator extension). No floating mic/bubble; tray state, portal shortcuts and paste where portals allow; hide-mic allowed because tray shows state.
- **Tier C - manual/partial:** either (a) no live indicator (no layer-shell and no tray host), in which case continuous listening is disabled and the mic cannot be hidden, or (b) portal clipboard/paste unavailable, in which case automatic insertion falls back to pending/manual copy. One-off dictation by manual compositor binding works wherever paste is available; the transcript stays available for manual copy if automatic paste fails.

Wayland is not release-complete until at least KDE Plasma 6 (x86-64) and GNOME 48+ (x86-64) have recorded results for shortcuts (portal and manual), paste, clipboard, tray, floating mic where applicable, denial paths, continuous indicator rules, and one arm64 Wayland session has been smoke-tested. If portal clipboard/paste proves unusable on a target, that target ships with manual trigger + "copy result" recovery and is labelled partial. **[U/M4 gate]**

## 8. Edge-case behaviour

| Case | Behaviour | Recovery / user-visible result |
| --- | --- | --- |
| No text field focused, one-off | Definitive non-editable target: do not start; mic/tray briefly say "No text field focused". Unknown target: allow start; verify before insert. | Click a field and use tray "Insert last transcript" if text was pending. |
| No text field focused, continuous | Speech is ignored without a pending transcript or error spam; the mic stays Active/blue. | Focus a field and speak again. |
| Focus changes during one-off dictation | Compare target at trigger and before insertion, and focused control where exposed. On mismatch do not type. | Text kept as pending; tray "Copy last transcript" / "Insert last transcript"; expires after 5 min. Wayland: cannot detect; documented. |
| Focus changes during a continuous phrase | Compare phrase-onset target before insertion. On mismatch do not type; keep phrase pending; enter Paused(auto, "focus changed") immediately. | Return to the intended field and resume from mic, right-click menu, Pause shortcut or tray. |
| Password field focused, continuous | Positive detection enters Paused(auto, "password field"), closes the stream and discards the unfinished/no-longer-valid phrase. Resume shortcut/mic click is refused with the reason while the condition remains. | Detection clears when focus leaves the password field; then Active resumes automatically. Wayland: not detectable. |
| Password field at one-off start or before insertion | Refuse to start or refuse insertion; nothing typed. | Pending/copy only if text already existed; move focus to a normal field. |
| Screen locked, continuous | Auto-pause, close stream, discard unfinished phrase; tray/mic amber (not visible on lock screen, tray state persists). | On unlock, rebuild stream and return to Active if not user-paused. |
| Screen locked, one-off | Cancel active dictation, discard audio. | Re-trigger after unlock. |
| System suspends / resumes | Suspend: cancel one-off, auto-pause continuous, close stream, insert nothing. Resume: if continuous on and not user-paused, rescan devices/reload if unloaded/reopen and return Active; one-off never resumes. | Active state or amber reason shown; user can pause/stop immediately. |
| Mic hidden, no tray host | Hide is refused while continuous listening is on; continuous cannot be enabled if neither mic nor tray indicator is available. | Keep mic visible or install/enable a tray host (for example GNOME AppIndicator extension); Settings explains which. |
| Mic dragged off screen / monitor removed | Stored logical position clamped to the current work area of the nearest/primary display on launch or display change. | Mic stays reachable; Appearance "Reset position" restores default bottom-right. |
| Shortcut modifiers still held at insertion | Poll modifier state up to 600 ms and require neutral state; never synthesise key-ups for physically held keys. Wayland waits 300 ms. | If still held after timeout, nothing is typed; one-off text is pending, continuous phrase is pending and pauses with reason. |
| Shortcut conflict or reserved chord | Recorder registers the candidate first; failure or reserved chord keeps the old binding and shows conflict. Same chord assigned to two Voice2Type actions is rejected. | Choose another chord, disable the action, or reset defaults. Windows Win-key chords/F12 are always rejected as reserved. |
| Microphone unplugged while idle/paused | Next stream open rescans; selected device missing falls back to system default with warning; if no default, error and no start. | Choose a new device in General; selected id is reused if it returns. |
| Microphone unplugged while listening/Active | Stream error cancels the one-off session or closes the continuous stream and enters Error (red) "Microphone disconnected"; current phrase discarded. | Device watcher retries when a device returns, or user retries/resumes; nothing captured is inserted. |
| Missing model with startup resume on | No stream opens; tray/mic show Error (red) "Model not installed". App stays resident. | Open Settings > Languages, install a pack; continuous starts when a model for the active language is ready. |
| Missing model at trigger / continuous toggle on | One-off: error state, no mic capture, no Settings popup stealing focus. Continuous toggle reverts to off with inline warning. | Install/import the pack in Languages; no automatic network request on trigger. |
| Removing the active language's last pack | Unfinished phrases discarded; model unloaded; if continuous was on it stops (Off); active language becomes unavailable; mic/tray Error. | Pick another installed language or install a pack; removing is never blocked. |
| Removing a pack covered by another installed pack | Active language silently switches provider; if the removed pack's model was loaded, unload it and load the other on next use. | No interruption beyond a possible processing spinner. |
| Switching language during continuous mode | Unfinished phrase cancelled; Processing spinner while packs switch; returns to Active/Paused as before. Target language menu updates. | If new pack fails to load, Error state; switch back or reinstall. |
| No microphone / permission denied | Clear error with platform instructions; session does not start. On macOS missing Accessibility blocks listening actions and continuous mode with a permission card. | Grant permission/attach mic, retry; macOS deep-link to System Settings; Windows privacy settings. |
| Second app instance | Lock held: connect IPC, forward command (`OpenSettings` default, actions, `--quit`), exit. | Only one tray icon and shortcut manager. Stale lock released by OS on crash; unresponsive holder reported after retries. |
| Download Cancel | Active request stops; `.part` and `.part.json` kept; row shows Paused with bytes and Resume. | Resume continues with Range; no partial deletion unless Remove/Clear partials is used. |
| Download server ignores Range or validator changes | If Resume gets 200 or a different ETag/Last-Modified, `.part` is truncated and download restarts from zero with a notice. | Progress reflects restart; full checksum still required. |
| Checksum mismatch after download | Partial/temp files deleted; row shows Error with short expected/actual hashes; not installed. | Retry downloads again; manual import can use a known-hash file. |
| Disk full or network loss during download | Request stops with error; `.part` kept if intact with `.part.json` unless corrupted/oversized; row shows Retry/Resume. | Free space/restore network then Resume; corrupt partial is removed automatically. |
| Repeated shortcut auto-repeat | Hold ignores repeated presses while active; toggle/mic ignore repeats during finalizing/inserting. | No rapid start/stop flapping. |
| Very short hold | Push-to-talk hold <150 ms is discarded. | Brief "Too short" in bubble/tray; nothing inserted. |
| No speech before timeout, one-off | Cancel after 8 s (auto-stop modes); nothing inserted. | Return to Idle. |
| Non-speech or empty result, continuous | Energy onset may start a session, but an empty final text inserts nothing and shows no error. | Active listening continues; no pending text. |
| Phrase reaches 120 s | Finalize and insert the current phrase if Active and target valid, then continue Active. | Prevents unbounded memory/mic use. |
| Target is elevated (Windows) | Detected before insertion; no input sent. | Pending result + "Run Voice2Type as administrator or copy manually"; continuous pauses with reason. |
| Target is a secure input/password field (macOS) | Refuse injection; secure input also pauses continuous. | Pending/copy only; resume after focus leaves a secure field. |
| Clipboard snapshot unavailable/too large | Do not use clipboard fallback; use direct Unicode if possible, else pending. | Clipboard is never silently destroyed. |
| User copies something during paste | Sequence/change count changed; skip restore. | Newer clipboard content wins. |
| Portal permission denied (Wayland) | Capability marked unavailable; no repeated prompt loops; manual trigger remains where paste is available. | Settings shows which capability is missing; copy manually if needed. |
| Autostart registration fails (macOS translocated app, policy, missing XDG dir) | Setup shows a non-blocking warning; onboarding completes; autostart remains off or the control shows the error. | On macOS move the app to Applications and re-enable; other platforms show the OS error in General. |
| First-run setup skipped with no packs | App is resident in tray; active language shows "None - install a pack"; talk/continuous do not open the mic and show the Languages hint. | Install or import a pack in Languages; autostart was not registered because setup did not finish. |
| App starts from DMG/translocated path on macOS | Autostart checkbox disabled during setup with move-to-Applications explanation; other features work after permissions. | Move to Applications, relaunch, autostart default applies at setup completion. |
| Crash/forced exit mid-dictation or continuous | Audio is only in RAM; unfinished phrase is lost and nothing is inserted; no audio residue. | Relaunch; continuous starts off unless Resume after startup is on and a model is ready. |

## 9. Dependencies and licences

Direct dependencies, versions checked on crates.io on 2026-12-31. Transitive licences are audited with `cargo deny`; the table lists the direct set and the notable transitive TLS/roots licences. **[V crates.io metadata]**

| Crate | Version | Licence | Used for |
| --- | --- | --- | --- |
| `tinyasr` | git `ded454fb883c967cbb970a866170ada4b7f85fc9` | Apache-2.0 | ASR, VAD, streaming |
| `cpal` | 0.18.2 | Apache-2.0 | Microphone capture and device APIs |
| `rubato` | 5.2.0 | MIT OR Apache-2.0 | Resampling to 16 kHz |
| `global-hotkey` | 0.11.0 | Apache-2.0 OR MIT | Multiple editable Windows/macOS/X11 shortcuts with press and release |
| `enigo` | 0.6.1 | MIT | X11 key chords; optional platform fallback |
| `clipboard-rs` | 0.3.7 | MIT | Clipboard snapshot/restore on Windows/macOS/X11 |
| `wl-clipboard-rs` | 0.9.5 | MIT OR Apache-2.0 | Wayland ext/wlr data-control clipboard where available |
| `x11rb` | 0.14.0 | MIT OR Apache-2.0 | X11 target discovery, key-state query, window properties |
| `ashpd` | 0.14.3 | MIT | Wayland portals (GlobalShortcuts, RemoteDesktop) |
| `zbus` | 6.11.1 | MIT | D-Bus portal/logind calls |
| `atspi` | 0.30.0 | Apache-2.0 OR MIT | Best-effort AT-SPI password-field role polling on Linux X11 |
| `reis` | 0.7.1 | MIT | libei/EIS keyboard events for Wayland portals |
| `tray-icon` | 0.29.0 | MIT OR Apache-2.0 | Tray/menu bar; Linux `ksni` feature |
| `ksni` | 0.4.0 (via tray-icon) | Unlicense | StatusNotifierItem backend |
| `auto-launch` | 0.6.1 | MIT | Autostart on Windows/macOS/Linux |
| `egui` / `eframe` | 0.38.1 | MIT OR Apache-2.0 | Settings and setup windows, widgets, system theme, text shaping |
| `egui_glow` / `egui-wgpu` / `egui-winit` | 0.38.1 | MIT OR Apache-2.0 | Painting the dedicated floating-mic host with the same egui widgets; glow on Windows/Linux, wgpu on macOS |
| `rfd` | 0.18.0 | MIT | Native file picker for manual model import |
| `ureq` | 3.6.1 | MIT OR Apache-2.0 | Model downloads only |
| `rustls` | 0.23.49 (transitive) | Apache-2.0 OR ISC OR MIT | TLS for downloads |
| `webpki-roots` | 1.0.12 (transitive) | CDLA-Permissive-2.0 | Bundled trust roots for downloads |
| `sha2` | 0.11.3 | MIT OR Apache-2.0 | SHA-256 verification |
| `flate2` | 1.2.0 | MIT OR Apache-2.0 | Gzip decompression |
| `serde` / `serde_json` | 1.0.230 / 1.0.158 | MIT OR Apache-2.0 | Config/catalog/UI messages |
| `toml` | 1.2.3+spec-1.1.0 | MIT OR Apache-2.0 | Config parsing/writing |
| `directories` | 6.0.0 | MIT OR Apache-2.0 | OS config/data/state paths |
| `interprocess` | 2.4.11 | 0BSD OR Apache-2.0 | Local IPC |
| `fs4` | 1.1.1 | MIT OR Apache-2.0 | Single-instance file lock |
| `crossbeam-channel` | 0.5.17 | MIT OR Apache-2.0 | Bounded typed channels |
| `tracing` / `tracing-subscriber` | 0.1.45 / 0.3.24 | MIT | Local diagnostics |
| `windows` | 0.101.0 | MIT OR Apache-2.0 | Win32 APIs |
| `objc2` | 0.6.5 | MIT | Objective-C runtime bindings |
| `objc2-app-kit` | 0.3.2 | Zlib OR Apache-2.0 OR MIT | macOS windows, status item, app policy |
| `objc2-foundation` | 0.3.2 | MIT | macOS strings/notifications |
| `core-graphics` | 0.25.0 | MIT OR Apache-2.0 | CGEvent injection, display bounds |
| `raw-window-handle` | 0.6.2 | MIT OR Apache-2.0 OR Zlib | Native floating-mic/window hooks |
| `hound` (dev/test only) | 3.5.1 | Apache-2.0 | WAV fixture loading in POC/benchmarks |

Assets and data:

- **Noto Sans Bengali** font, SIL Open Font License 1.1. Include the OFL text. **[V font licence / U exact font file version pinned in M1]**
- **TinyASR models**, Apache-2.0 per model card/repository licence. Model files are downloaded, not redistributed in the installer; the app displays their source and checksums. **[V]**
- **Test WAV fixtures**, only public samples with a compatible licence or recordings with written consent. Record source and licence in `tests/fixtures/README.md`; do not ship personal recordings without consent.

### 9.1 Options evaluated and rejected

| Option | Version checked | Why not selected |
| --- | --- | --- |
| Tauri | 2.13.1 | System WebView brings multi-process WebView2 on Windows and WebKitGTK on Linux, adding runtime dependencies, packaging weight and expected memory overhead versus a native single-process egui renderer. It does not solve the Wayland floating-mic or layering limits. Its Rust backend would still use the same platform crates. **[V version / U memory comparison]** |
| Slint | 1.19.1 | Default licence is GPL-3.0-only or a paid/royalty-free licence, not a simple permissive licence. Heavier than needed for the setup/settings windows and a floating mic, and lacks the native no-activate/layer-shell host path. **[V crates.io licence]** |
| GTK4 / libadwaita | 0.11.5 / 0.9.2 | Large C runtime dependency stack on Linux and packaging complexity; not needed for a four-tab settings window and a small floating mic, and does not provide the required no-focus/layer-shell host on its own. **[V versions]** |
| `arboard` | 3.7.0 | Text/image clipboard only; weaker full-format snapshot/restore than `clipboard-rs`; Wayland data-control only covers compositors exposing that protocol. **[V README]** |
| `single-instance` | 0.3.3 | Last updated 2021; replaced by `interprocess` + `fs4` with an explicit command protocol and tests. **[V crates.io]** |
| `rdev` | 0.5.3 | Last updated 2023; not needed for hotkeys or injection. **[V crates.io]** |
| `egui` wgpu default on all platforms | 0.38.1 | Default eframe pulls wgpu; glow is chosen on Windows/Linux to reduce driver/GPU-memory overhead on low-end machines. macOS uses Metal via wgpu. This choice is re-evaluated only if measurements show glow is unstable. **[U memory/performance]** |

## 10. Performance targets and measurement

Targets are gates to validate on named reference hardware; they are not yet measured. TinyASR's upstream figures are the only performance data currently verified. **[U all app targets]**

### 10.1 Shared and one-off targets

| Metric | Target | Why / condition |
| --- | --- | --- |
| Cold start to tray ready | <= 1.5 s p95 | No model loaded; mic, bubble and settings hidden; onboarding excluded. |
| Idle resident memory, model unloaded | <= 70 MiB | RSS on Linux/macOS, private working set on Windows, 60 s after idle unload. Stretch 50 MiB. |
| Idle resident memory, one model loaded | <= 230 MiB | TinyASR's upstream baseline is ~100-120 MiB; leaves room for UI/runtime. |
| Peak during one-off dictation/finalization | <= 280 MiB | Includes model, UI, in-memory audio (<= 8 MB); clipboard snapshot up to 64 MiB excluded from this target or reported separately. |
| Idle CPU, model loaded, no capture | <= 0.1% of one core averaged over 60 s | Worker threads sleep between sessions. |
| Shortcut/click to "Listening" state and mic streaming | <= 150 ms p95 | Model already loaded; no modifier wait. First-ever model load excluded and shows spinner. |
| Speech onset to first visible partial | <= 500 ms p95 | Model ready and warmed; partial in bubble when visible. |
| Stop to final text delivered to target | <= 750 ms p95 for a 5 s utterance | Reference low-end 4-core laptop, beam 4, low-CPU as appropriate; includes full-context finish, modifier wait and insertion. Single-thread CI VMs recorded separately. |
| Stop to finalization complete (no insertion) | <= 450 ms p95 for 5 s utterance | Isolate ASR from clipboard/injection. |
| Clipboard paste restoration | 400 ms nominal, <= 1.5 s | Restored only if clipboard is unchanged. |
| Model download install | <= 20 s on a 20 Mbit/s connection for 35 MB | Network-dependent; checksum + decompress <= 2 s on reference hardware. Resume overhead excluded. |
| Finalized-text correctness on fixtures | Exact UTF-8 match for stable short fixtures; WER gate separately | Direct insertion and clipboard-paste destinations must receive identical code points. |

### 10.2 Continuous listening targets

These targets apply on the same reference low-end device with a 50 Wh-class battery, one model loaded, mic visible (or tray-only when hidden), default 900 ms phrase pause and automatic low-CPU mode on battery. They are design gates; if missed, 10.3 remediation applies before release.

| Metric | Target | Why / condition |
| --- | --- | --- |
| CPU, Active and silent, mic stream open | <= 1.0% of one core averaged over 60 s; <= 40 wakeups/s | Gate-only processing; no TinyASR session exists until speech onset. This is the steady-state continuous cost. |
| CPU while speaking and finalizing phrases | <= 1 logical core average (<= 25% of a 4-thread reference CPU) over a 30 s speech sample | Includes ASR phases, gate and UI; measured as process CPU time / elapsed / logical cores. |
| Idle resident memory, continuous Active, settled | <= 230 MiB | Same loaded model budget as 10.1; bubble/mic UI included. |
| Peak memory during a continuous phrase | <= 300 MiB | Model + phrase buffers (<= 8 MB) + UI + pending phrase queue; clipboard snapshot reported separately. |
| Memory while Paused, before idle unload | <= 230 MiB; after idle unload <= 70 MiB | Pause closes the stream and starts the idle timer if paused state persists. |
| Pause/stop response | <= 150 ms p95 to state change and stream close | From shortcut, tray or mic click; measured to audio callback stopped and UI state updated. |
| Auto-pause on lock/sleep/password | <= 300 ms p95 after the OS event or a positive 250 ms poll result | Stream closed and state Paused(auto); lock screen may hide UI but state persists. |
| Speech end to inserted phrase | <= 1.7 s p95 at default 900 ms phrase pause (<= 1.1 s at 600 ms) | 900 ms pause + <= 450 ms finalize + <= 300 ms clipboard/injection allowance; includes modifier wait. |
| Empty/non-speech audio results | 0 insertions | Noise bursts and silence produce no text over a 10-minute silent/noise fixture run. |
| Battery drain, Active and silent | <= 2.5% per hour | Reference 50 Wh laptop on battery, screen on but static, Wi-Fi idle; measured over 30-60 minutes after warm-up. Corresponds to about 1.25 W total system delta over an idle baseline measured in the same session. |
| Battery drain, Paused (model unloaded) | <= 0.5% per hour; idle Off/unloaded <= 0.3% per hour | Paused closes the stream; model unloads after the idle timer. Compare against a no-app baseline because OS background noise can exceed 0.3%/h. |
| Model cold load on resume | <= 2.5 s p95 to first Active after Paused long enough to unload | Spinner shown; cold-start on reference device; recorded separately on slower machines. |

Reference low-end devices: a 4-core/8-thread x86-64 laptop with integrated graphics and 8 GB RAM (for example an 8th-gen mobile i5 or Ryzen 3 2200U class), a Raspberry Pi 5 (arm64 Linux) and, if available, an Intel Mac. Exact models are recorded in the benchmark report. **[U availability]**

### 10.3 How to measure

- **Benchmark binary** (`tools/bench` or `voice2type --diagnose --bench`): loads licensed 5 s, 15 s and 30 s WAV fixtures without microphone; measures model load, per-chunk streaming latency, `finish` latency, real-time factor, peak resident memory and CPU time over 20 repetitions after one warm-up. It also runs a synthetic continuous-phrase sequence (fixture phrases separated by silence) to measure per-phrase finalization and separator logic. Inputs are read from WAV only in the benchmark/test path; the runtime app never saves audio.
- **Warm/loaded memory:** sample after one warm dictation, 60 s idle, and after idle unload; report both peak and settled values. Use:
  - Windows: `GetProcessMemoryInfo` (`PrivateUsage`, `WorkingSetSize`, `PeakWorkingSetSize`) and `QueryProcessCycleTime`.
  - Linux: `/proc/self/status` (`VmRSS`, `VmHWM`) and `/proc/self/stat` utime/stime; cgroup memory if on Pi.
  - macOS: `task_info` (`phys_footprint`, `resident_size`) and `proc_pid_rusage`/`getrusage`.
- **Continuous Active/silent CPU and wakeups:** enable continuous mode with the mic stream open for 60 s of silence; record process CPU time, average % of one core, context switches/wakeups (Windows ETW or `GetProcessTimes` plus powercfg trace; macOS `powermetrics`; Linux `pidstat -w`/`/proc/<pid>/status` voluntary context switches). Repeat with mic hidden/tray-only to confirm no extra UI cost.
- **Battery:** on the reference laptop, run a 15-minute warm-up, then alternate 30-minute blocks with the app off baseline, continuous Active/silent, and continuous Paused with model unloaded; record battery percentage/energy (Windows `powercfg /batteryreport` and `powercfg /srumutil` or energy counter; macOS `pmset -g log`/`powermetrics --samplers energy`; Linux `upower -d` or RAPL/battery power sysfs) and process power estimate. Report both %/h and estimated watts, plus screen/brightness/power-plan settings. Treat differences below measurement noise as "within noise", not as a pass.
- **End-to-end latency:** an instrumented local target app (Win32 edit control, AppKit text view, GTK/X11 entry) logs the timestamp when it receives the inserted text or paste. The test harness logs shortcut/click time, speech-end marker, phrase-pause boundary, finalization time and insertion time to a CSV in the test output directory (not in normal app logs). Run 50 repetitions per platform. Manual stopwatch/video at 240 fps is an optional sanity check.
- **Pause/stop and auto-pause timing:** scripted shortcut/tray/mic actions and OS lock/sleep triggers; measure time to state change, stream-close callback and tray/mic state. For password pause, instrument a test app with a password field and poll response.
- **Idle CPU:** 60 s sample with model loaded and mic hidden/off; report average percentage of one core. UI frame cost: egui frame time and repaint count from `--diagnose`, only while listening/pulsing or showing partials.
- **Measurement record:** every accepted milestone records OS build, CPU, RAM, GPU/driver, power mode, battery model, model pack, beam, thread count, p50/p95, memory, wakeups, battery rate and test-data details in `docs/benchmarks/<date>-<platform>.md`.
- **Remediation order if targets miss:** reduce TinyASR threads to 1, keep `low_cpu` on battery/low-end, use 20 ms gate frames with no per-frame allocations, pause bubble repaint when no partial text, lower pulse animation to 30 fps or static halo, shorten the pre-roll ring only if safe, increase phrase pause only with product approval, unload model after pause sooner with approval, and use beam 2/low CPU for continuous phrases only after an accuracy check. Battery misses are handled in that order before release; targets are not silently relaxed.

## 11. Build, installer and packaging

No auto-update and no network access during install or setup other than model downloads the user starts. All installers are built from locked dependencies and pinned TinyASR source. The installer never enables autostart; first-run setup does, by default, with a visible checked option.

### 11.1 Windows x86-64

- Release profile: `+crt-static` for the MSVC target if compatible with all native dependencies, LTO thin, strip symbols, `#![windows_subsystem = "windows"]` so double-click has no console window. Verified in M0 via no console allocation/visible console.
- Installer: WiX Toolset MSI, per-user, installs to `%LOCALAPPDATA%\Programs\Voice2Type`, Start Menu shortcut, optional desktop shortcut, uninstall entry, Application icon. No admin prompt required for normal install. A portable ZIP is also produced.
- Autostart is registered by the app at first-run setup completion (HKCU Run via `auto-launch`) by default, because the setup step shows "Start Voice2Type when I sign in" pre-checked; unchecking it or turning it off later in General removes the entry. The MSI itself registers nothing.
- Sign the EXE and MSI with an Authenticode code-signing certificate in release CI; unsigned local builds show SmartScreen warnings. Antivirus may flag global-input apps; signing and clear publisher metadata reduce false positives. **[U signing credentials]**
- Min OS check in installer (Windows 10 19045+ / Windows 11). x64 only.

### 11.2 macOS universal2

- Build `aarch64-apple-darwin` and `x86_64-apple-darwin`, `lipo` into a universal executable inside `Voice2Type.app`; minimum deployment target 14.2.
- `Info.plist`: `LSUIElement=true`, bundle id `dev.voice2type.app`, version/build from workspace, `NSMicrophoneUsageDescription` explaining offline dictation, `NSHighResolutionCapable=true`, icon, copyright. No Apple Events entitlement unless needed.
- Sign with Developer ID Application, hardened runtime, entitlements plist including `com.apple.security.device.audio-input`; notarise with `notarytool` and staple to the `.app` and DMG. Build a UDZO `.dmg` with an Applications symlink and a clear first-launch note: move to Applications before running setup. Setup enables autostart by default (checked) only when running from the installed `/Applications` copy; from the DMG or a translocated path the checkbox is disabled with that explanation.
- Development builds may be ad-hoc signed inside a `.app` bundle for TCC testing; never ship ad-hoc.
- Universal DMG expected size just under the sum of both slices (rough estimate 30-60 MB, unverified). **[U]**

### 11.3 Linux x86-64 and arm64

- Artifacts: `.deb` (amd64 and arm64) primary; `.rpm` and portable `.tar.gz` secondary. Build against glibc 2.35 (Ubuntu 22.04 container); arm64 built natively in an Ubuntu 22.04 arm64 container or via a cross image with the 2.35 sysroot. Do not build the release binary on a newer glibc host and expect 22.04 compatibility.
- `Depends`: `libasound2` (or `libasound2t64` mapping handled by distro package tooling), `libxkbcommon0`, `libwayland-client0`, `libgl1`, `libegl1`, `libx11-6`, `libxcursor1`/`libxi6`/`libxrandr2` for X11; exact list verified with `dpkg-shlibdeps` at packaging time. `Recommends`: `wl-clipboard`, `xdg-desktop-portal`, desktop portal backends; no hard dependency on GTK/AppIndicator because tray uses ksni. **[U exact package names across Ubuntu 22.04/24.04 and Debian 12]**
- `.desktop` file with `Exec=/usr/bin/voice2type`, `Icon=voice2type`, `Terminal=false`, `Categories=Utility;Accessibility;`, `StartupWMClass=voice2type`; application id `dev.voice2type.app.desktop` must match portal `app_id` expectations for host registry on newer xdg-desktop-portal. Install icons into `/usr/share/icons/hicolor/...` and AppStream metadata. **[U portal app-id requirement]**
- Autostart via an XDG autostart file created by the app at first-run setup completion by default (the setup step is pre-checked; unchecking leaves it absent), pointing to the installed binary with `--autostart`. General can remove or recreate it later. On macOS/Linux the app never writes an autostart entry before onboarding completes.
- Packaging tools: `cargo-deb`/`cargo-generate-rpm` or equivalent reproducible scripts. No Flatpak/Snap in v1 because background portals/autostart add another permission layer not covered by this plan.
- `.deb` signing/APT repository is out of scope for local builds; release CI may sign.

### 11.4 Versioning and update policy

- Semantic version `0.x` until all platforms pass M5; bundle/config schema has an explicit integer version and migrations.
- No background update check. Release notes and installer downloads are manual. The app never contacts a server except the pinned model URLs in the downloader.

## 12. Test strategy and matrix

### 12.1 Test layers

1. **Unit tests (headless, all CI):** config schema 1->2 migration and round-trip; text assembly (`join`, punctuation, Bengali conjunct strings, surrogate pairs, ZWJ/ZWNJ); continuous phrase separator rules; one-off and continuous state machines (every transcript row in section 8 that can be driven by events); auto-pause reason precedence (user pause vs lock vs sleep vs password vs focus change); shortcut parsing/reserved rules (Windows Win/F12 rejection, modifier-only/plain-letter rejection, duplicate-action conflict, reset defaults); mic position clamping and size/opacity ranges; model catalog search, language coverage, multi-select totals, removal provider resolution; downloader state machine (Range 206, validator change, 200 restart, 416, oversized/short body, checksum mismatch, cancel/resume, queue); energy gate synthetic frames and phrase boundary; IPC action protocol; target-state rules; insertion-method selection.
2. **Component tests with mock/platform adapters:** local HTTP fixture server for Range/resume/error cases; gzip bomb/corrupt/truncated files; compressed/uncompressed manual imports; clipboard snapshot/restore with mock backend; focused-element/password adapter fakes; headless egui snapshot/golden images of the mic in all five states in light and dark, live bubble, right-click menu, setup steps, and all four settings tabs, including bundled Bengali text and system-theme switching; tray icon set snapshots.
3. **OS integration tests on self-hosted/real machines:** real floating mic click, drag, position restore across restart, right-click menu and language submenu, live bubble click-through, focus spy proving the target app's focused window/control never changes for any pointer action; real shortcut registration for all five actions (edit, disable, conflict, reset, Reserved chords); real target apps; real clipboard; tray/tray-less environments; autostart registration/removal and first-run defaults; continuous phrase flow; lock/screen-saver, suspend/resume, password-field app, audio hot-plug; macOS TCC prompts; Windows UIPI; Wayland portal consent/denial and layer-shell availability. Record pass/fail and evidence logs.
4. **Privacy/security tests:** packet capture or firewall audit during 30 min idle, 30 min continuous Active/silent and a full dictation with installed models (zero network connections outside an explicit model download); Procmon/fs_usage/strace/auditd (no audio/transcript files written outside test benchmark outputs, no model download before user action); inspect logs for transcript strings; deny network except during a download; local IPC fuzz with malformed/oversized commands; verify autostart is not created before onboarding completes and can be removed.
5. **Performance tests:** section 10 harness on named reference devices including continuous CPU/wakeups/memory/battery; results stored in `docs/benchmarks`.
6. **CI static checks:** `cargo fmt`, `clippy -D warnings`, `cargo test`, `cargo deny`, comment lint, `cargo tree -i tinyasr` asserting git source pin, secret scan, licence report/SBOM.

### 12.2 Platform matrix

| Platform | Versions | Session | Required for release |
| --- | --- | --- | --- |
| Windows 10 x64 | 22H2 (19045) | Native desktop | Yes |
| Windows 11 x64 | Current supported build | Native desktop | Yes |
| macOS arm64 | 14.2 minimum and current | Aqua | Yes |
| macOS x86-64 | 14.2 minimum and a current release if available | Aqua | Yes (Intel VM or self-hosted Intel Mac; if unavailable, mark Intel as "built, untested" and say so) |
| Ubuntu x86-64 | 22.04 LTS and 24.04 LTS | X11 (Xorg) | Yes |
| Debian 12 x86-64 | 12 | X11 | Yes (glibc floor check) |
| KDE Plasma 6 x86-64 | Current Fedora/Plasma 6 | Wayland (Tier A target) | Yes for Wayland beta gate: portal + manual shortcuts, layer-shell mic, paste, tray, continuous |
| Ubuntu GNOME x86-64 | 24.04+ with GNOME 48+ | Wayland, with AppIndicator extension/tray host | Yes for Wayland beta gate: tray-only continuous, portal/manual shortcuts, paste, no floating mic |
| Ubuntu GNOME x86-64 | 24.04+ with GNOME 48+ | Wayland, no tray host, no layer-shell | Required limitation test: floating mic unavailable, continuous disabled, one-off manual shortcut + copy fallback documented |
| Ubuntu arm64 | 22.04/24.04 on Raspberry Pi 5 or arm64 VM | X11 and one Wayland session | Yes, one real arm64 device |
| wlroots Wayland | Sway or Hyprland current | Wayland (Tier A/C depending on portals/tray) | Best effort; at least one smoke test documenting layer-shell mic, manual bindings, portal/tray availability |

### 12.3 Target applications for insertion tests

Test each on every supported OS where available, in both one-off and continuous mode: a native plain-text editor (Notepad, TextEdit, gedit/Kate), a browser textarea and contenteditable area (an offline local HTML page), an Electron chat/editor app, a terminal (Windows Terminal/PowerShell, Terminal.app, GNOME Console/Konsole), a rich-text editor (LibreOffice Writer or equivalent), and password fields in browser and native apps. Mark unsupported custom controls rather than hiding failures.

### 12.4 Bengali and Unicode fixtures

- Strings with conjuncts and marks: `ক্ষুদ্র`, `জ্ঞান`, `বাংলাদেশ`, `বিশ্ববিদ্যালয়`, `সংস্কৃতি`, `উজ্জ্বল`, `হৃদয়`, `চন্দ্র`, `র্যাব`, `হ্ম`, `ঙ্ক্ষ`, plus ZWJ/ZWNJ cases, punctuation including `।`, digits, and mixed Bengali/English.
- Assertions compare exact Unicode scalar sequences (code points and UTF-8 bytes), not glyph appearance. For clipboard/direct paths, read back from the target app's text model (Win32 `WM_GETTEXT`, AX/AppKit value, X11/GTK buffer) where possible, and compare byte-for-byte.
- Continuous multi-phrase fixtures verify the single-space separator only between phrases, no trailing space after a one-off utterance, and no added space before closing punctuation or when whitespace already exists.
- Shape tests: golden PNGs of the live bubble, mic states, setup steps and four settings tabs in light and dark with bundled Noto Sans Bengali, inspected for correct conjunct forms (no tofu, no broken reph/matra placement). Truncation of long partials in the two-line bubble shows an ellipsis and never corrupts a grapheme cluster.

### 12.5 Release test checklist (abridged)

- POC four facts pass on real OSes; no console window on Windows/macOS release bundle; floating-mic focus probe passes.
- First-run setup: autostart is off before setup completes, pre-checked on the final step, registered on Finish, and turning it off removes the entry; "Resume continuous listening after startup" is separate and off by default; from a DMG/translocated app the autostart option is disabled with explanation.
- Shortcuts: Talk default and Pause/Resume default register; every action can be edited, disabled, reset; conflicts keep the old binding; duplicate in-app assignment is rejected; Windows Win-key chords and F12 are rejected as reserved (Win+H explained); PTT and toggle work where the backend exposes release; Wayland portal hold is tested or forced to toggle with notice; manual `--action` bindings work for all five actions.
- Languages: all packs searchable with size, installed state and visible multi-language coverage; multi-select installs queue; progress/cancel/resume across app restart and server validator changes; checksum mismatch deletes partial; remove while active/queued works; active language switches provider or enters the documented error; manually imported unknown pack loads and is labelled unverified; nothing downloads before a user click.
- Floating mic: 32/40/52 px sizes, opacity, drag with position memory and clamping, Reset position; grey/blue+pulse/spinner/amber/red states and tray equivalents; right-click menu language/pause/hide/settings/quit with dynamic labels; optional bubble; focus spy confirms click, drag, right-click, popup and bubble never focus Voice2Type; mic never appears in taskbar/Alt-Tab; hidden mic keeps full dictation and tray state.
- Continuous listening: off by default; turning it on starts Active; phrases are typed individually after the pause; silence and non-speech insert nothing; no partial text is inserted; Pause/Resume shortcut, tray and mic controls react instantly; Stop via mic/tray/settings; user pause survives unlock; auto-pause on lock, sleep and password field (where supported) closes the mic and resumes only when conditions clear; focus change discards typing and pauses; missing model/permission prevents activation with explanation; tray/mic live indicator invariant holds; CPU, memory, latency and battery targets pass on reference hardware or approved remediation is recorded.
- One-off: PTT and toggle pass; modifier-held insertion sends no shortcuts; silence auto-stop, max length and too-short tap behave.
- Insertion: direct Unicode and clipboard paths byte-identical to expected text; clipboard rich/text/image snapshot restored if untouched; concurrent clipboard change not clobbered; elevated/protected targets stay pending on Windows; secure input refuses on macOS.
- Lifecycle: second-instance launch opens Settings once; `--action` commands work; kill/relaunch clears stale endpoint; malformed IPC rejected; microphone unplug/replug, default device change, no microphone; sleep/resume during idle, one-off and continuous; hotkey usable after resume; idle unload frees model and reload works.
- Design: settings has exactly General, Shortcuts, Languages, Appearance; follows live OS light/dark changes; no separate settings window; first-run setup is distinct; Bengali renders everywhere; empty/unavailable states are explanatory.
- Privacy audit passes; no telemetry/update calls; no audio/transcript on disk; network only during a user-started model download.
- Installers install/uninstall/upgrade cleanly; macOS notarisation/stapling verifies with `spctl`/`stapler`; Linux deb installs on minimal supported images; artifacts include licence/SBOM and source-offer obligations.

## 13. Milestones and acceptance criteria

Indicative effort is for one engineer and includes tests, not a delivery promise. Each milestone ends with a green tree under the delivery rules (no comments, complete files, checks passing). A failed core acceptance criterion stops the next milestone. M0 is the first implementation milestone and the only PoC; no application code exists before it starts.

### M0 - Decision proof of concept (Rust, 3-4 days)

Build a small Rust POC binary (same pinned TinyASR dependency) and run it on Windows 11 x64, Linux X11 x64 and macOS arm64 where available.

Required acceptance:

1. **Transcribe WAV:** read a licensed Bengali WAV (16 kHz mono; or resample fixture input) and an English WAV, run TinyASR, and match expected Unicode text for the short fixture; write a result report file with model hash, output text and timing. Bengali output contains correct conjuncts byte-for-byte. Compute and pin the uncompressed SHA-256 values for the bn pack, en pack and VAD in the catalog.
2. **Global shortcut:** register the platform default and receive press and release events; a second registration attempt reports conflict cleanly.
3. **Bengali insertion:** after shortcut release and modifier release, insert the Bengali text into a separate real application via clipboard paste, verify the target text byte-for-byte, and verify a pre-existing rich/text clipboard value is restored.
4. **No console window:** Windows release build shows no console window; macOS POC runs as an accessory/LSUIElement bundle without a Dock icon/console.
5. **Floating mic focus probe:** a dedicated native host on each available OS draws a 40 px circular always-on-top button and a click-through bubble with the egui renderer; left-click, drag, right-click menu and language submenu work while an automated focus spy proves the target app's focused window never changes and the host never appears in the taskbar/Alt-Tab. If eframe or the first host approach cannot do this, the native host design is corrected and re-proven before M0 is accepted; that platform does not proceed with a focus-stealing button.
6. **Per-phrase session probe:** two WAV utterances separated by 2 s of silence are fed to two fresh TinyASR sessions (with pre-roll), finished separately, and produce two correct texts with no cross-phrase bleed; record session-creation time and finalize latency on the reference machine. This de-risks continuous listening before M1/M2.

If any of 1-4 fails, stop, update this plan and do not proceed to M1. A failure of 5 or 6 blocks the affected platform or the continuous milestone until the fallback host/session design is proven.

### M1 - Windows core alpha (7-9 days)

Production workspace skeleton and Windows implementation of the core loop: controller actor with one-off state machine, cpal capture, resampling, energy gate, TinyASR streaming one-off session, model catalog and Languages tab storage/downloader (search, size, coverage, multi-select queue, progress, cancel, Range resume, compressed/uncompressed checksums, manual import, remove), config schema 2 and migration, tray icon with state variants and basic menu, default talk shortcut (hold/toggle) with conflict detection, floating mic host (32/40/52 sizes, click start/stop, drag with remembered position, right-click menu with language/pause-disabled/hide/settings/quit, live bubble, hidden-mic mode with tray state), Unicode direct/clipboard insertion with guarded restore, pending/last transcript, single instance, no-console release build.

Acceptance: full Windows audio-to-insertion flow for Bengali and English in native editor, browser and Windows Terminal; focus spy passes for mic click, drag, right-click, menu and bubble; mic never in taskbar/Alt-Tab; live partials appear in bubble and only final text is inserted; tray state matches mic for grey/blue/spinner/red and when hidden; Languages tab searches all packs, shows coverage, downloads two selected packs with visible progress, cancel/resume across an app restart, rejects a corrupt checksum, and removes a pack; nothing downloads without a click; shortcut registers, conflicts are reported and keep the old binding, hold and toggle both work, modifier-held test passes; clipboard restoration passes; second instance opens Settings once; app works with network disabled after model install; unit/integration/static checks pass; one-off latency/memory recorded on the Windows reference device.

### M2 - Continuous listening, full settings, shortcuts and startup lifecycle (7-9 days)

Continuous listening mode with per-phrase TinyASR sessions, pre-roll and phrase separator; Active/Paused(user)/Paused(auto)/Processing/Error state machine; pause/resume/stop by shortcut, tray and mic; auto-pause on Windows session lock, suspend and UIA password detection; tray state always visible when the mic is hidden (hide refused only when no indicator exists); full four-tab Settings window (General, Shortcuts, Languages, Appearance) with all five editable/disableable/resetable shortcut actions and recorder conflict UI, reserved Win/F12 rejection, mic size/opacity/position/live-bubble controls, live system theme; three-step first-run setup with autostart pre-checked by default, separate Resume continuous after startup setting, Finish registering autostart and hiding windows; full tray menu; idle unload; hot-plug; IPC action commands and `--action`; logs with transcript redaction.

Acceptance: all section 8 edge cases automated or scripted and passed on Windows; continuous mode is off in a fresh profile and starts only on user action or the explicit resume setting; phrases insert once each after the pause; silence/non-speech insert nothing; pause shortcut, mic click and tray stop/pause act within 150 ms and close the stream; lock/suspend/password focus auto-pause and resume by the documented rules; user pause survives unlock/sleep; focus change never types and pauses; no mic/model/indicator means no continuous activation and a clear reason; settings shows exactly four tabs and follows OS light/dark live; every shortcut action records, disables, resets and reports conflicts; onboarding completes with autostart registered by default and can be unchecked, and turning autostart off removes it; idle unload frees memory and reloads; continuous CPU, memory, latency and battery targets (10.2) are measured on the Windows reference device or an approved remediation is recorded; 30-minute idle and 30-minute silent continuous network audits show zero connections.

### M3 - macOS and Linux X11 beta (8-10 days)

macOS universal2 `.app` with TCC flows, AX focus and `AXSecureTextField`/secure-input checks, non-activating NSPanel floating mic and click-through bubble, state-coloured status item, sleep/wake and screen-lock detection (verify distributed notifications; fall back with documentation if unreliable), SMAppService autostart with onboarding default and translocated-path handling, Developer ID/notarisation pipeline. Linux X11 backend with override-redirect floating mic, XShape fallback, XGrabKey multi-action shortcuts and Super conflict tests, enigo chords, clipboard-rs, ksni tray, XDG autostart default via setup, AT-SPI best-effort password pause, logind lock/sleep handling, `.deb` x64/arm64 builds.

Acceptance: M1/M2 feature tests pass on macOS arm64, macOS x86-64 (real/VM) and Linux X11 x86-64; at least one arm64 Linux device passes the core and continuous flows with performance recording; focus-spy passes for the floating mic on macOS and X11; macOS permission denial/recovery UX verified, including blocked listening without Accessibility; lock/sleep auto-pause verified with the chosen macOS signal or its documented fallback; signed/notarised artifact installs and launches; Linux packages install on clean Ubuntu 22.04 images; any unresolved platform blocker is listed in the support matrix before M4.

### M4 - Linux Wayland beta (6-8 days)

Runtime capability detection and Tier A/B/C reporting; GlobalShortcuts portal v2 binding (Activated and Deactivated tested on KDE and GNOME; toggle fallback when release is not emitted), manual `--action` bindings for all five actions; RemoteDesktop/libei paste and clipboard portal/`wl-clipboard-rs` routes with restore tokens; layer-shell floating mic, input regions, bubble and popup on KDE KWin and one wlroots compositor; tray via ksni; logind auto-pause; continuous live-indicator invariant (no continuous without mic or tray indicator); GNOME with and without AppIndicator; capability display in General and docs.

Acceptance: recorded matrix on KDE Plasma 6 x86-64 and GNOME 48+ x86-64 (with and without AppIndicator): on KDE the layer-shell mic click/drag/right-click never focuses Voice2Type, portal or manual shortcuts work, paste/clipboard work or have a clearly reported fallback; on GNOME there is no floating mic, tray-only continuous works with AppIndicator and is disabled with explanation without it; first-run consent and denial recovery verified; portal `Deactivated` result documented and talk mode forced to toggle where unsupported; at least one wlroots compositor smoke test (layer-shell mic, manual bindings, portal/tray availability); one arm64 Wayland smoke test; user documentation lists exactly what works per tier and where password/focus detection is unavailable.

### M5 - Release hardening and packaging (6-8 days)

Full section 12 matrix execution, Windows MSI and portable ZIP with signing, macOS universal notarised DMG, Linux deb/rpm/tar packages for both architectures, documentation (install, permissions, privacy, continuous listening and its indicator rules, shortcut reference, Wayland tiers, recovery, troubleshooting), SBOM/licence report, privacy audit, performance report including continuous CPU/memory/battery on reference devices, upgrade/uninstall tests, crash/restart tests.

Acceptance: section 12.5 checklist signed off for every supported platform; no Sev-1/Sev-2 open defects; release artifacts downloadable from a staging location without network calls by the app; version 0.1.0 tagged with checksums.

### M6 - Post-0.1 candidates (not blocking release)

- Optional elevated helper/task for Windows UIPI targets with explicit user opt-in.
- Optional GNOME Shell extension or other native indicator to bring the floating mic/live indicator to GNOME Wayland.
- Broader Wayland compositor support as portals and layer-shell support change.
- Optional RTL/bidi UI evaluation if Arabic/Persian UI is added; TinyASR supports those languages, egui's bidi layout does not yet.
- Optional language identification (`tinylid`) as an explicit user choice, never automatic replacement of the selected language.
- Optional paragraph formatting via `tinypar`.

## 14. Risks and mitigations

| Risk | Likelihood / impact | Mitigation |
| --- | --- | --- |
| TinyASR is young (repository created 2026-11-09) and its API/model version may change | Medium / high | Pin git commit and model revision, pin checksums, isolate TinyASR behind `voice2type-asr` traits, keep fixture snapshots and a vendor/mirror path; never float to HEAD. |
| Accidental use of GPL crates.io `tinyasr` release | Low / high | Git dependency with `rev`; CI `cargo tree -i tinyasr` assertion; `Cargo.lock` review; licence audit. |
| Bengali accuracy or punctuation below user expectation | Medium / medium | Use the dedicated Bengali pack; upstream benchmarks disclosed (14.4 FLEURS WER, 9.9 CV WER); build a consented local evaluation set; do not claim human-level accuracy; no cloud fallback by design. |
| Finalization latency on low-end CPUs exceeds target | Medium / medium | Low-CPU mode, 1-2 threads, beam tuning with measured accuracy, chunk sizing, mic/bubble feedback; record actual per-device performance; adjust target only transparently. |
| Memory stays high after unload due to allocator retention | Medium / medium | Measure RSS after unload; allocator trim hooks; lazy UI and mic/bubble painting; document real behaviour. |
| Floating mic or its right-click popup activates Voice2Type, steals keyboard focus or fails shape/hit-testing on some OS or WM | Medium / high | M0 focus-spy gate on every available OS; dedicated native no-activate host per platform; test click, drag, menu, submenu and bubble; never ship a focus-stealing button; if a host fails, that platform ships without the floating mic (tray-only) rather than weakening the no-focus guarantee. |
| Native non-activating window hosts diverge from egui/winit and increase platform unsafe code | Medium / medium | Confine to `voice2type-platform`; one small host per OS sharing egui paint callbacks and the same rendered widget tree; focus-spy and golden-image tests in M0/M1/M3/M4. |
| Continuous listening types an unintended phrase or fires on background noise | Medium / high | Energy gate + TinyASR VAD; empty/non-speech results insert nothing; partials never inserted; target snapshot at phrase onset and check before insert; focus mismatch pauses and keeps text pending; phrase pause configurable; instant Pause/Stop by shortcut, tray and mic; default off. |
| Password-field, lock, sleep or focus detection is missed (elevated apps, accessibility off, Wayland) | Medium / high | Lock/sleep handled through documented OS sessions; password detection best effort and clearly labelled per OS; Wayland has no password/focus detection and warns before enabling; observe-only poll with timeouts never treated as positive; prompt recovery. |
| Continuous Active drains battery or hurts low-end CPU/RTF | Medium / medium | Gate-only silence path with 20 ms frames and no ASR session; stream closed on pause/stop; low-CPU auto on battery and <=4 cores; explicit CPU, memory, wakeup and battery gates in 10.2 with remediation order. |
| Autostart-by-default is perceived as unwanted background install | Low / medium | Autostart is never created by the installer or before setup completion; the final setup step shows it pre-checked with a plain explanation; General can turn it off at any time; docs state exactly what starts and that no data leaves the device. |
| All-pack catalog exposes untested or lower-quality packs | Medium / low | Install works for every catalogued pack only after the same checksum/load checks; Bengali and English remain the release-gated quality claims; other packs are labelled additional and their upstream metrics are not overstated. |
| Resumable downloads leave large partial files or corrupted state | Low / medium | Single active download; `.part.json` metadata; Range + validator with restart on mismatch; compressed and uncompressed SHA-256; mismatch deletes partial/temp; Clear partials and Remove controls; never auto-download or prefetch. |
| Blank or malformed Bengali glyphs in UI | Low / medium | Bundle Noto Sans Bengali; golden image tests for conjuncts; still use OS text rendering in target apps. |
| Wayland fragmentation makes features partial | High / medium | Tiered support (7.5), runtime capability detection, layer-shell mic only where advertised (GNOME has none), tray-only continuous where a StatusNotifier host exists, manual trigger always available, honest UI/docs, M4 matrix; do not advertise full parity. |
| Clipboard managers capture temporary transcript or restoration races | Medium / medium | Guard restore by sequence/change count; short exposure; disclose; direct path for ASCII; never log text. |
| Windows elevated/protected targets reject input | High for those targets / medium overall | Detect integrity mismatch, pending result + copy path, document "Run as administrator" workaround; no UAC stealing focus. |
| macOS notarisation/TCC or Intel test hardware unavailable | Medium / high | Start Developer ID/notary setup in M3; use self-hosted Intel Mac/VM; if Intel hardware cannot be obtained, ship universal binary labelled "built, untested on Intel" only with explicit approval, otherwise block release. |
| Clipboard restore fails for some unknown custom clipboard format | Medium / low | Snapshot all available formats via clipboard-rs; cap size; if incomplete, avoid clipboard method or disclose; last transcript recoverable. |
| Global shortcut conflicts with another app, compositor or reserved chord | Medium / low | Register candidate before saving and keep old binding on failure; duplicate in-app chords rejected; Windows Win-key chords (including Win+H) and F12 rejected as reserved; defaults avoid OS shortcuts; recorder shows suggestions and Reset all; portal/manual binding fallback on Wayland. |
| Signing certificates/CI secrets delay release | Medium / medium | Local unsigned builds for all milestones; packaging scripts accept secret env vars; release gate requires signed artifacts. |
| Antivirus/SmartScreen blocks unsigned input-injection binary | High unsigned / medium | Sign release binaries; publish checksums; portable/zip and per-user MSI; user documentation. |
| High MSRV (Rust 1.95) and dependency churn | Low / medium | Pin toolchain in `rust-toolchain.toml`; commit lockfile; cargo-deny; monthly dependency review only at milestones. |
| Rust safety around Win32/AppKit/portal code | Medium / medium | Confine unsafe to `voice2type-platform`, document invariants in code structure (not comments), fuzz IPC and text paths, Miri where applicable, review. |
| Model download host blocked or changed | Medium / low | Revision-pinned URLs + SHA-256; manual import path; clear error with expected hash; no mirror fallback automatically. |
| Scope creep (cloud models, automatic language detection, auto-update, extra UI languages) | Medium / medium | v1 offers all 38 packs through one manager but gates release quality on Bengali and English; no telemetry, no update checks, no tinylid/tinypar, English UI only, extra packs enabled only after the same checksum/load checks. |

## 15. Open questions and default answers

These do not block Phase 2; the default is what implementation follows unless the user overrides it.

| Question | Default answer |
| --- | --- |
| Is the display name "Voice2Type" and id `dev.voice2type.app` acceptable? | Yes; keep them configurable only at build time so TCC/portal identity stays stable. |
| Should the app use Blood anywhere if Rust fails M0? | No. Blood was rejected by documented platform gaps; if M0 fails, stop and revise rather than fall back to Blood. |
| Which language and packs are selected on first run? | Preselect Bengali if the OS locale starts with `bn`, otherwise English, and show all packs with explicit multi-language coverage; the user may select one or several. Nothing downloads until the user clicks Install. No model is preinstalled in the installer. |
| Should all 38 TinyASR packs be offered? | Yes, listed with search, size, coverage and installed state in the Languages tab; Bengali and English are release-gated, others are labelled additional and use the same checksum/load checks. |
| What happens at startup? | After first-run setup completes, autostart is on by default (the pre-checked setup option) and the app starts resident in the background. Continuous listening is a separate setting that is off by default. "Resume continuous listening after startup" is separate and off by default; when on and a model is ready, continuous mode starts 2 s after launch, including at sign-in. |
| What is continuous listening's default and how does it stop? | Off by default and never persisted as on. Turning it on (General, tray), or startup resume, starts it; clicking the blue mic, tray Stop, or the setting off stops it. Pause/Resume is separate and instant through its shortcut, tray or mic menu. |
| Auto vs clipboard insertion default? | Auto as defined in 5.8: clipboard for non-ASCII/Bengali and for X11/Wayland; direct Unicode for ASCII/Latin on Windows/macOS. User can switch. |
| How long should the model stay loaded when idle? | 10 minutes; 0 means unload immediately; configurable 1-240 minutes. The timer never runs while continuous listening is Active. |
| What should happen when focus changes during dictation? | Never type into the new window; keep the transcript pending in memory and offer tray copy/insert. In continuous mode the phrase becomes pending and continuous listening enters Paused(auto) until the user resumes. |
| When is autostart enabled? | Never by the installer and never before setup completes. Finishing first-run setup registers it unless the user unchecks the visible pre-checked "Start Voice2Type when I sign in" option; turning it off later removes the entry. |
| Which Linux autostart mechanism? | XDG autostart file (not a systemd user service) for v1. |
| Which macOS autostart mechanism? | SMAppService for the installed `.app`; LaunchAgent fallback only if SMAppService fails on a supported OS. From a DMG or translocated path the autostart option is disabled with a move-to-Applications explanation. |
| How should Wayland's missing floating mic be handled? | Use a layer-shell surface only on compositors that advertise layer-shell (KDE KWin and reported wlroots compositors; verify in M4). On GNOME Wayland there is no floating mic: the tray state is the live indicator, continuous listening works only with a StatusNotifier host, and without one continuous mode and hide-mic are disabled with a clear explanation. |
| Should an elevated Windows helper service be built? | No for v1; provide integrity detection and documented "Run as administrator" workaround. Revisit in M6 only if user demand is high. |
| Which signing credentials are assumed? | None at start. Development builds are unsigned/ad-hoc. Release M5 requires an Authenticode certificate and Apple Developer ID/notary credentials supplied out of band; scripts read them from CI secrets. |
| What licence should app code use? | Dual MIT OR Apache-2.0, matching the Rust ecosystem and TinyASR. Third-party assets keep their own licences. |
| What UI language should ship? | English UI labels; Bengali text input/partial rendering must work. Localising UI strings is post-0.1. |
| Should the app append a trailing space after dictation? | No. Recognised text is inserted exactly; continuous phrases are separated by one ASCII space only when needed and when "Space between phrases" is on (default). No trailing space. |
| Should an auto-update mechanism exist? | No; manual installs only, because the app must make no network requests except model downloads. |
| What if Intel macOS test hardware cannot be obtained? | Universal binary and CI compile checks still required; release label must state "Intel build untested" and requires explicit acceptance rather than being silently claimed as tested. |

## 16. Sources checked (2026-12-31)

TinyASR:

- Repository metadata and licence: https://github.com/dkaraush/tinyasr and https://api.github.com/repos/dkaraush/tinyasr
- Licence commit: https://github.com/dkaraush/tinyasr/commit/ded454fb883c967cbb970a866170ada4b7f85fc9
- README, Cargo.toml, C header at pinned/HEAD source: https://raw.githubusercontent.com/dkaraush/tinyasr/c2e03f26442ab2e4b9e14c3919a85eede2f86d84/README.md , `/Cargo.toml`, `/include/tinyasr.h`, `/src/lib.rs`, `/src/kernels.rs`
- Model repository and card: https://huggingface.co/TelegramMessenger/TinyASR and https://huggingface.co/api/models/TelegramMessenger/TinyASR (revision `0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239`); file hashes via `/paths-info/main`

Blood:

- Repository and docs tree at tag v0.0.28 (`c3b7430d145ebedb7248e0b92a86780d14c8c211`): https://github.com/anomalyco/blood
- README: https://raw.githubusercontent.com/anomalyco/blood/v0.0.28/README.md
- Targets: https://raw.githubusercontent.com/anomalyco/blood/v0.0.28/docs/targets.md
- Windows guide: https://raw.githubusercontent.com/anomalyco/blood/v0.0.28/docs/windows-bootstrap.md
- FFI guide: https://raw.githubusercontent.com/anomalyco/blood/v0.0.28/docs/guide/ffi.md
- UI guide and package README: https://raw.githubusercontent.com/anomalyco/blood/v0.0.28/docs/guide/ui.md , https://raw.githubusercontent.com/anomalyco/blood/v0.0.28/pkg/ui/README.md

Rust crates and platform sources:

- crates.io metadata and readmes for the versions in section 9, fetched 2026-12-31 via `https://crates.io/api/v1/crates/<name>` and `/<name>/<version>/readme` (including `atspi` 0.30.0, `egui_glow`/`egui-wgpu`/`egui-winit` 0.38.1)
- `global-hotkey` v0.11.0 source: https://github.com/tauri-apps/global-hotkey/tree/global-hotkey-v0.11.0 (`src/platform_impl/x11/mod.rs` confirms `XGrabKey` press and release events)
- `egui`/`eframe` 0.38.1 source and changelog: https://github.com/emilk/egui/tree/0.38.1 (`crates/epaint/Cargo.toml`, `crates/epaint/src/text/text_layout.rs`, `crates/eframe/Cargo.toml`, `ThemePreference::System` and `system_theme` input, READMEs)
- winit 0.30.13 Windows window source: https://raw.githubusercontent.com/rust-windowing/winit/v0.30.13/src/platform_impl/windows/window.rs and `window_state.rs`
- cpal, enigo, tray-icon, arboard, clipboard-rs, auto-launch, ashpd, zbus, wl-clipboard-rs, reis, rfd readmes as cited in the text

New-requirement platform sources:

- Microsoft `RegisterHotKey`: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerhotkey (Windows-key combinations and F12 reserved)
- Microsoft Support, Windows voice typing (Windows logo key + H opens the dictation toolbar)
- Microsoft `WTSRegisterSessionNotification` and `WM_WTSSESSION_CHANGE`: https://learn.microsoft.com/en-us/windows/win32/api/wtsapi32/nf-wtsapi32-wtsregistersessionnotification and https://learn.microsoft.com/en-us/windows/win32/termserv/wm-wtssession-change (`WTS_SESSION_LOCK`/`WTS_SESSION_UNLOCK`)
- xdg-desktop-portal GlobalShortcuts (interface v2, `BindShortcuts`, `Activated`/`Deactivated`): https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.GlobalShortcuts.html
- xdg-desktop-portal RemoteDesktop (`ConnectToEIS`, `persist_mode`/`restore_token`) and Clipboard portal: https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html and sibling portal pages
- `atspi` 0.30.0 crate metadata (Apache-2.0 OR MIT, pure-Rust zbus AT-SPI2 client): https://crates.io/crates/atspi and https://crates.io/api/v1/crates/atspi
- `global-hotkey` X11 backend source (press/release on `KeyPress`/`KeyRelease`): https://raw.githubusercontent.com/tauri-apps/global-hotkey/global-hotkey-v0.11.0/src/platform_impl/x11/mod.rs

Wayland/secondary material (used only as leads; marked [U] until tested in M4):

- `wlr-layer-shell-unstable-v1` support reports for KDE KWin, Sway, Hyprland, Niri and River, and absence in GNOME Mutter: secondary reports and protocol documentation; exact compositor versions must be verified locally.
- macOS screen-lock distributed notifications `com.apple.screenIsLocked`/`com.apple.screenIsUnlocked`: secondary reports of an undocumented mechanism; verified or replaced in M3.
- systemd logind `Lock`/`Unlock` and `PrepareForSleep(bool)` D-Bus signals: systemd API documentation; desktop behaviour verified in M3/M4.
