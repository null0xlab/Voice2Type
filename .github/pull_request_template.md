## Summary

Describe what this pull request changes and why.

## Related issues

Link the issue or discussion this addresses, or write "None".

## Changes

- List the main code, test and documentation changes.

## Testing

State the platform, build type (debug or release), toolchain and what you ran. Include command results where practical.

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo xtask lint-comments`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace`
- [ ] `cargo deny check`
- [ ] Manual checks, if the change affects GUI, audio, insertion, shortcuts, downloads, startup or platform behavior

## Privacy and safety

- [ ] No audio, partial transcripts, final transcripts or clipboard contents are written to disk or logs.
- [ ] No telemetry, analytics, crash upload or automatic network activity was added.
- [ ] Network changes are limited to user-started model downloads against the pinned catalog and checksums.
- [ ] No personal data, downloaded models, runtime profiles, secrets or signing material are included.
- [ ] Documentation and `IMPLEMENTATION_LOG.md` are updated if behavior, platform support, privacy or verification status changed.

## Notes for reviewers

Call out risks, follow-up work or areas that still need manual verification.
