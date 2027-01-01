# Interface localization

Voice2Type's interface language is independent of the speech-recognition language. A user can run the UI in Bengali while dictating English, or use an Arabic interface with a Hindi speech pack. This page explains how interface translations are stored, validated, generated and corrected.

## Language set

- `locales/languages.json` lists **249 languages** from Google Translate's public web language list (`translate_a/l`), fetched on 2027-01-01. The `auto` entry is excluded; the remaining codes are the selectable interface languages.
- Each entry records `code`, `native_name`, `english_name` and `rtl`. Codes follow Google's list, which uses `iw` for Hebrew and `tl` for Filipino; compatibility aliases (`he`, `fil`, `jv`, `nb`, `nn`, `prs`, `in`) are normalized at runtime.
- Native names come from CLDR via Babel where available (with region/script qualifiers stripped), falling back to Google's translated endonyms.
- Right-to-left languages are flagged in `languages.json` and in the runtime list (`ar`, `arc`, `ckb`, `dv`, `fa`, `fa-AF`, `iw`, `he`, `ks`, `ku`, `ps`, `sd`, `ug`, `ur`, `yi`).

## Runtime model

- English source strings are the translation keys. Rust code calls `t("Key")` for static text, `tf("Template {name}", &[("name", value)])` for templates, and `show_message` / error helpers for messages that are translated at display time through `translate_error`.
- `locales/ui/en.json` is the canonical key list (currently 225 keys): every key maps to its English text. Each other `locales/ui/<code>.json` maps the same keys to translations.
- At build time, `crates/voice2type-core/build.rs` reads `languages.json` and every file in `locales/ui/`, generates sorted static Rust tables and embeds them directly into the binary. **The app never reads locale files or contacts a translation service at runtime.** Switching languages only changes an in-memory index; it works offline and takes effect immediately.
- Lookup falls back to the English catalog, then to the key itself if a key is somehow missing from English. Empty translation values are rejected by validation.
- `voice2type_core::i18n::set_ui_language` changes the active language; the settings/onboarding handlers persist `interface_language` in `config.toml` (schema 3), reinstall script-specific system fonts, update the window title, tray labels, tooltip and overlay badge, and request a repaint. The tray language submenu is rebuilt with localized labels. The interface-language picker lives in **Settings → General**, separate from the speech-language pack list in **Languages**.
- First run and config migration detect the OS language: `GetUserDefaultLocaleName` on Windows, `LC_ALL`/`LC_MESSAGES`/`LANG` plus `defaults read -g AppleLocale` on macOS. An unsupported or unrecognized locale normalizes to English.
- Text direction: RTL UI languages enable egui's right-to-left layout for targeted rows (onboarding, settings, overlay, menus) using `prefer_right_to_left`; the layout mirrors labels and controls while leaving icon geometry and keyboard chords unchanged.
- Fonts: no font files are bundled. `crates/voice2type-ui/src/theme.rs` discovers system fonts at runtime per script (Latin/Cyrillic/Greek, Indic, Arabic, Hebrew, CJK, Thai, Khmer, Lao, Myanmar, Ethiopic, Canadian Aboriginal syllabics and others) and loads them into egui; missing fonts fall back gracefully to the egui default font. Shaping tests cover Bengali conjuncts, Devanagari conjuncts and Arabic joining/right-to-left direction.
- Tray labels, tooltips, onboarding, settings, overlay menus, controller messages, error messages and installer strings are all sourced from the translation catalogs (or generated from them for NSIS).

## Installer languages

The Windows NSIS installer uses translations generated from the same catalogs:

- `tools/i18n/gen_nsis_langs.py` maps 60 NSIS language names to locale codes and writes `packaging/windows/lang/languages.nsh` and `packaging/windows/lang/strings.nsh`.
- It uses the catalog values for the installer keys and falls back to English for missing values.
- The generated `.nsh` files are UTF-8 with BOM so NSIS 3 compiles non-ASCII and RTL strings correctly.
- Run `python tools/i18n/gen_nsis_langs.py` after changing installer keys or translations; commit the regenerated files with the locale change. `cargo xtask lint-comments` does not apply to NSIS scripts.

## Tooling

`tools/i18n/i18n.py` is the maintenance tool. It is a development tool only and is not part of the runtime application.

```bash
python tools/i18n/i18n.py fetch-languages
python tools/i18n/i18n.py extract
python tools/i18n/i18n.py validate
python tools/i18n/i18n.py translate --langs bn,de,zh-CN --jobs 12 --batch 32
python tools/i18n/i18n.py translate --jobs 12 --batch 32 --retry-untranslated
python tools/i18n/gen_nsis_langs.py
```

| Command | Purpose |
| --- | --- |
| `fetch-languages` | Fetch the Google Translate language list and rebuild `locales/languages.json` (needs network and optionally Babel; not run by the app or CI) |
| `extract` | Scan Rust source for `t("...")`, `tf("...")`, `show_message`, `load_failed` and `fail_permanently` literals plus every `locales/*-keys.txt` file, then rebuild `locales/ui/en.json` while preserving existing English values |
| `validate` | Fail if source and English keys differ, a locale file is missing or has unknown keys, a translation is empty, or placeholder sets differ between English and a translation |
| `translate` | Generate machine translations for missing strings using Google's public web translation endpoint at development time. Supports `--langs`, `--jobs`, `--batch`, `--force` and `--retry-untranslated` |

Additional extraction keys for dynamically composed or matched messages live in `locales/dynamic-keys.txt` and `locales/installer-keys.txt`. Add a line there when a message is not reachable by the literal-call extractor (for example tab labels selected through a `match`, or templates matched by `translate_error`).

## Machine translation policy and validation

- Translations are machine-generated at development time and committed to the repository. The runtime never calls a paid or free translation API, and the app works with no network connection.
- Before a request, named placeholders such as `{name}`, `{count}` and `{size}` are converted to numbered tokens (`{0}`, `{1}`, ...), and restored afterwards. This prevents translators from translating placeholder names, which would break runtime substitution. `validate` enforces that each translation has the same placeholder set as the English key.
- Batch requests are retried individually if a combined request returns an empty or malformed result; if the service still returns nothing usable, the English text is kept as a known gap.
- Machine translation quality varies. Low-resource languages (for example Shona `sn`, Jamaican Patois `jam`, Latin `la`, Mapudungun `arn`) legitimately retain English for many technical strings. These are tracked as known limitations, not validation failures - if the returned value equals English it is still a valid, non-empty translation.

## Contributor translation corrections

Corrections from fluent speakers are welcome and take precedence over machine output.

1. Find the language code in `locales/languages.json` (for example `bn`, `zh-CN`, `ar`, `iw`, `pt-BR`).
2. Edit `locales/ui/<code>.json`. Keep the file a flat JSON object, UTF-8 without BOM, with the exact key set of `locales/ui/en.json`.
3. Preserve every `{placeholder}` exactly as written in the key. Do not translate placeholder names or change punctuation that is part of a placeholder.
4. Keep strings concise enough for buttons and tray menus; translations should be natural UI language, not literal word-for-word.
5. Run:

   ```bash
   python tools/i18n/i18n.py validate
   python tools/i18n/gen_nsis_langs.py
   ```

6. Open a pull request naming the language and summarizing what was reviewed. Do not regenerate the whole file with `--force` for a correction PR; targeted edits are easier to review.

If you change an English key in Rust, the key itself changes in `en.json` after `extract`; old entries for the previous wording are removed by validation. Use `translate` to fill the new key for every language, then commit the locale files with the code change. Do not translate installer or runtime strings anywhere else - all user-visible text belongs in `locales/ui/`.

Known gaps to prioritize in review: long settings hints, onboarding explanations, error/blocked messages, and the 60 installer languages. A native-speaker pass on any language is valuable even if the machine translation is readable.
