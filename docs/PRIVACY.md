# Privacy

Voice2Type is designed to work locally and keep speech private. This document describes exactly what the current code does. It is a description of the implementation and a checklist for contributors, not a legal privacy policy.

## Summary

- Audio and transcripts are processed in memory and are never written to disk or to the runtime log by Voice2Type.
- There is no telemetry, analytics, crash upload, usage counter, advertising identifier or automatic update check.
- Interface translations and fonts are built or loaded locally; the runtime does not contact a translation service. The only network requests are model-pack downloads the user starts (including the shared speech detector when it is not installed yet), to the pinned Hugging Face URL in the catalog.
- `voice2type --diagnose` prints local configuration, paths and model metadata only; it does not include audio or transcripts.
- Clipboard paste mode temporarily puts the transcript on the system clipboard. Clipboard history tools or other applications can observe it during that time. Direct Unicode typing avoids the clipboard.
- On Windows, the installer writes standard per-user uninstall registry entries and Start Menu shortcuts. Uninstalling closes the app, removes the program, shortcuts, autostart entry and those registry entries, then asks whether to also delete settings, logs and downloaded models in the user profile; the default answer keeps them.

## Data kept in memory

While Voice2Type is running, the following exist in process memory only:

- Captured audio blocks, 20 ms PCM frames, pre-roll ring buffers and the current utterance/phrase buffer.
- Partial recognition hypotheses used for the optional live bubble, pending phrases and the last final transcript used for insert/copy actions and pending-transcript handling.
- Clipboard snapshots during clipboard-paste insertion, up to 64 MiB of clipboard data, held only long enough to attempt restore.
- Target window metadata and UI Automation focus information used to choose and recheck the insertion target and to detect password fields.

These are not persisted by Voice2Type and are released when replaced, cleared or when the process exits. Crash dumps produced by the operating system are outside Voice2Type's control.

## Files written on disk

Runtime data lives per user under `%APPDATA%\voice2type\Voice2Type\` on Windows. The same profile root is kept from earlier Voice2Type/BloodVoice builds, so existing data continues to work.

| Path | Contents | May contain speech data? |
| --- | --- | --- |
| `config\config.toml` | Settings (schema 3): onboarding flag, active speech language, interface language, shortcut strings (including switch language), talk behavior, insertion mode, microphone ID, silence and phrase timing, idle-unload minutes, autostart and startup-resume flags, mic visibility/size/opacity, live-text flag, paste chord, theme preference (System/Light/Dark), saved mic display name and position | No |
| `config\config.toml.tmp`, `config\config.toml.bak` | Transient atomic-save files for the config; removed after a successful swap | No |
| `config\config.toml.invalid` | Present only if an existing config file could not be parsed; preserves the user's previous settings file after it is renamed | Same as config |
| `data\models\installed.json` | Installed pack IDs, languages, verification flag, source, byte sizes, install timestamps and hashes | No |
| `data\models\<pack-id>\model.tzf` | Downloaded or imported TinyASR model pack | No user audio |
| `data\models\_shared\silero_vad.onnx` | Downloaded shared VAD model | No user audio |
| `data\models\partial\<file>.part` and `.part.json` | In-progress download bytes plus validator/progress metadata for resume | No user audio |
| `data\models\...\*.tmp` | Temporary decompression output before final rename | No user audio |
| `data\logs\voice2type.log` and `voice2type.log.old` | Operational log, rotated at 1 MiB to one backup | Not intentionally; see below |
| `data\voice2type.lock` | Empty single-instance lock file | No |

`--diagnose` copies the config file briefly to the system temporary directory under a PID-based name (`voice2type-diagnose-<pid>.toml`) so config loading cannot mutate the real file during inspection, then deletes the copy. It prints a diagnostic report but writes none.

On Windows the NSIS installer additionally writes per-user registry values under `HKCU\Software\Voice2Type` and `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Voice2Type`, creates a Start Menu folder under `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Voice2Type` with the app and "Uninstall Voice2Type" entries, and creates a Desktop shortcut that is checked by default. Autostart, when enabled by the user, registers a startup entry pointing at `voice2type.exe --autostart`. The uninstaller removes the program, shortcuts, autostart values and installer registry keys, then asks whether to delete `%APPDATA%\voice2type\Voice2Type\`; answering No keeps settings and downloaded models. In silent mode nothing is deleted unless `/DELETE_DATA=1` is passed.

The runtime log contains operational messages such as startup and shutdown, first-run completion, microphone open/stream errors, model load or session failures, model operation messages, shortcut conflicts and config-save errors. Logging code in the app, ASR and platform crates does not pass audio, partial hypotheses or final transcripts to the logger. Log lines replace line breaks, cap each message at 800 characters, and rotate to a single `.old` backup. Error strings from the operating system, audio backend or model engine may include file paths or technical details; review logs before sharing them publicly.

Downloaded model files and test recordings are not bundled with the source tree. Audio fixtures under `tests/fixtures` are test data, not user recordings. Interface locale JSON files are committed build-time data, not user data; the runtime embeds them and never reads or edits files under `locales/`.

## Network access

Voice2Type makes network requests only in the download worker:

- Downloading a language pack the user selected in Setup, Settings or a manual import when the shared VAD is not installed.
- Downloading the shared speech detector (`silero_vad.onnx.gz`) the first time a pack is installed if it is not already verified in the model store.

All catalog URLs use HTTPS (`ureq` with `rustls`) against the pinned base URL `https://huggingface.co/TelegramMessenger/TinyASR/resolve/0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239/models/<file>`. Requests use HTTP Range for resume. Compressed SHA-256, expected size, and (for release-gated packs and the VAD) uncompressed SHA-256 are verified before an asset becomes usable. As with any download, Hugging Face and the network operator can see the connecting IP address and requested file.

No other network activity exists in the runtime application:

- No telemetry or analytics endpoints.
- No crash reporting or update checks.
- No runtime translation requests, remote fonts or remote configuration; interface catalogs are embedded at build time and fonts come from the operating system.
- No background sync, account system or cloud speech recognition.
- The API probes and unit tests are developer tools and are not part of the resident app. Unit tests for downloads bind local loopback servers only.

On Windows, the tray icon, overlay, hotkeys, audio capture, clipboard and UI Automation are local OS facilities and do not use the network. The partial Linux/macOS scaffolds use the same local-only model; they are not runtime-verified.

## Local IPC and single instance

The app exposes a per-user local socket whose name is derived from a hash of the config directory. The listener understands only seven fixed command names and rejects messages over 64 bytes. It cannot carry arbitrary text, transcripts, config, shortcuts, paths or model URLs. The lock file prevents a second instance; `--quit`, `--settings`, `--action` and `--trigger` forward fixed commands over this socket. Access control relies on the local socket namespace and operating-system user session boundaries; do not expose the endpoint to other machines.

## Clipboard privacy

Clipboard paste mode is used for non-ASCII text in Auto mode, for all text in Clipboard mode, and as a fallback for some failures of direct typing.

When clipboard paste runs, Voice2Type:

1. Snapshots the existing clipboard formats (up to 64 MiB) in memory.
2. Writes the transcript as Unicode text to the clipboard.
3. Sends the paste chord to the target.
4. After a short settle delay, restores the snapshot only if the clipboard sequence number still matches the value written by Voice2Type. If another app changed the clipboard, restore is skipped and the other app's content is left untouched.

During step 3 the transcript is ordinary clipboard content. Clipboard managers, clipboard history features and other applications that read the clipboard can capture it. If this matters for your threat model, use Direct insertion mode, or Auto mode with ASCII text, and avoid enabling clipboard history while dictating sensitive content. The M0 clipboard probe explicitly tested snapshot and restore, including a custom clipboard format, on Windows.

## Password fields and automatic pause

Continuous listening polls the focused UI Automation element for password-field status and pauses automatically when a password field is detected. Lock, suspend and device events also pause or cancel capture. This inspection reads control metadata from the focused application; it is not stored or transmitted. Password-field detection is implemented only on Windows; the Linux and macOS scaffolds return unknown/unavailable and are not runtime-verified.

## User control and deletion

- Voice2Type does not keep a transcript history. The last transcript and pending phrases live in memory and are discarded on exit or expiry. The tray/mic "Copy last transcript" and "Insert last transcript" actions read the in-memory value only.
- To remove local settings, logs and downloaded models, exit Voice2Type and delete `%APPDATA%\voice2type\Voice2Type\`. The autostart entry is separate: disable it in Setup/Settings, or remove it through the operating system's startup settings.
- `voice2type --diagnose` prints paths so users can locate these files without hunting through the profile.

## Contributor checklist

Any change that touches the following must preserve the guarantees above and update this document and [../IMPLEMENTATION_LOG.md](../IMPLEMENTATION_LOG.md) when behavior changes:

- Do not log audio samples, transcripts, clipboard contents or target text.
- Do not add persistence of audio, transcripts or recognition history.
- Do not add network calls outside explicit user-started model downloads against the pinned catalog, checksums and HTTPS.
- Do not add runtime translation APIs, remote fonts, telemetry, error reporting services, update pings or remote config.
- Keep `--diagnose` free of audio and transcripts.
- Keep clipboard restore behavior conservative: never overwrite a clipboard that another application changed.
- Document any new local file, registry entry, socket or OS permission in this file.
