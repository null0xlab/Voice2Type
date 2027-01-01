# Voice2Type test fixtures

These four 16 kHz mono 16-bit PCM WAV files come from the Google FLEURS `dev` split
(CC-BY-4.0). Each file is an unmodified copy of the source recording, renamed for use in
the M0 probes and later integration tests.

| Fixture | Language | Source file | Seconds | Reference transcript |
| --- | --- | --- | --- | --- |
| `bn/short.wav` | Bengali (`bn`) | `10040842285215808423.wav` | 6.60 | বাঁধের উপর 100 ফুট চওড়া একটি জায়গা থেকে জল ছিটকে বেরোচ্ছে। |
| `bn/second.wav` | Bengali (`bn`) | `10048936086716497230.wav` | 13.08 | যদিও অধিকাংশ চিহ্ন শুধুমাত্র কাতালানে নির্দেশ করে কারণ এটি আইন এর মাধ্যমে প্রথম দাপ্তরিক ভাষা হিসাবে প্রতিষ্ঠিত হয়। |
| `en/short.wav` | English (`en`) | `10010138729160973689.wav` | 6.54 | When you call someone who is thousands of miles away, you are using a satellite. |
| `en/second.wav` | English (`en`) | `1009709090964908274.wav` | 7.92 | The U.N. also hopes to finalize a fund to help countries affected by global warming to cope with the impacts. |

`manifest.json` holds the same data in machine-readable form, including the FLEURS
utterance id and original file name.

## Attribution

Conneau et al., *FLEURS: Few-shot Learning Evaluation of Universal Representations of
Speech*, 2022. Google FLEURS is distributed under the Creative Commons Attribution 4.0
International licence (CC-BY-4.0).

## Notes on reference transcripts

The transcripts above are the published FLEURS references. TinyASR output is recorded
verbatim in `docs/reports/` and is expected to differ in surface form for some fixtures
(for example spelled-out Bengali numerals, or `UN` instead of `U.N.`); comparisons in the
POC report record exact match, whitespace-normalised match and character-bigram
similarity separately.
