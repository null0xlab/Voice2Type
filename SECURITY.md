# Security Policy

## Supported versions

Voice2Type is pre-release software. Only the current development line on the default branch is supported for security fixes. There are no published or signed release binaries yet, and only the Windows backend is implemented.

| Version | Supported |
| --- | --- |
| 0.1.x development | Yes, current branch only |
| Published releases | None yet |

## Reporting a vulnerability

Please do not open a public issue that includes exploit details, proof-of-concept code, transcripts, audio or other sensitive data.

Once the repository is public, use GitHub's private vulnerability reporting for this repository: open the repository's **Security** tab and choose **Report a vulnerability**. If private reporting is not available, open a minimal public issue asking the maintainers for a private contact channel without describing the vulnerability or its details.

Include where possible:

- Voice2Type version or commit, build type (debug or release) and toolchain
- Windows version and architecture
- Affected component (for example local IPC, clipboard insertion, injection, model download/verification, autostart, overlay host)
- Clear reproduction steps and impact
- Sanitized logs or screenshots that do not contain transcripts, audio or personal data

The maintainers will acknowledge the report, investigate and coordinate disclosure. This is a volunteer project and no fixed response time or bug bounty is promised.

## Scope

In scope for this repository:

- The `voice2type` application, its helper binaries (`voice2type-poc`, `voice2type-platform-probe`) and the workspace crates
- Local single-instance lock and IPC command channel
- Model catalog, download verification, decompression and local model store
- Clipboard snapshot/restore, direct Unicode typing, paste simulation and target checks
- Floating microphone overlay host, tray integration, global shortcuts and autostart handling
- Privacy guarantees: no telemetry, no audio or transcript on disk or in logs, no network access except user-started model downloads

Out of scope:

- Vulnerabilities in third-party dependencies or in TinyASR itself; report those to the upstream project, though we welcome a heads-up if it affects Voice2Type
- Vulnerabilities in Hugging Face or network infrastructure
- Unsigned development builds being flagged by SmartScreen or antivirus
- Attacks that require an attacker with the same user's privileges or physical access to an unlocked session
- Missing platform features that are already documented as unimplemented or limited (for example macOS, Linux X11 and Wayland backends, or password-field detection on Wayland)

## Safe harbor

Good-faith security research that respects user privacy, avoids data destruction, does not degrade services for others and does not exfiltrate user audio or transcripts is welcome. Do not test against other people's devices or accounts.

## Privacy and diagnostics

Voice2Type does not collect telemetry and does not log audio or transcripts. `voice2type --diagnose` prints configuration, paths and pack metadata only. Runtime logs may contain operational messages such as startup/shutdown, microphone errors, model load errors and shortcut conflicts; review them for personal paths before sharing.
