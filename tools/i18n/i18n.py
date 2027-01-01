#!/usr/bin/env python3
"""Maintain Voice2Type's interface-language metadata and machine translations.

Usage:
  python tools/i18n/i18n.py fetch-languages
  python tools/i18n/i18n.py extract
  python tools/i18n/i18n.py validate [--allow-missing]
  python tools/i18n/i18n.py translate [--langs bn,de,...] [--jobs 12] [--batch 32] [--force]

The language list and native names come from Google Translate's public web
endpoint. Translations are generated at development time with the same public
endpoint and committed as JSON; the application never contacts it at runtime.
"""

from __future__ import annotations

import argparse
import concurrent.futures
import json
import re
import sys
import time
import urllib.parse
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
LOCALE_DIR = ROOT / "locales"
UI_DIR = LOCALE_DIR / "ui"
LANG_FILE = LOCALE_DIR / "languages.json"
LIST_URL = "https://translate.googleapis.com/translate_a/l?client=gtx&alpha=true&hl={hl}"
TRANSLATE_URL = "https://translate.googleapis.com/translate_a/t?client=gtx&sl=en&tl={tl}"

# Right-to-left scripts among Google Translate's interface languages.
RTL = {
    "ar", "arc", "ckb", "dv", "fa", "fa-AF", "he", "iw", "ks", "ku", "ps",
    "sd", "ug", "ur", "yi",
}
PLACEHOLDER = re.compile(r"\{[A-Za-z_][A-Za-z0-9_]*\}")
CALL = re.compile(r'(?<![A-Za-z0-9_])(?:t|tf)\(\s*"((?:[^"\\]|\\.)*)"')
MESSAGE_CALL = re.compile(
    r'(?<![A-Za-z0-9_])(?:show_message|load_failed|fail_permanently)\(\s*"((?:[^"\\]|\\.)*)"'
)


def read_json(path: Path):
    with path.open("r", encoding="utf-8") as handle:
        return json.load(handle)


def write_json(path: Path, value) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    text = json.dumps(value, ensure_ascii=False, indent=2) + "\n"
    tmp = path.with_suffix(path.suffix + ".tmp")
    tmp.write_text(text, encoding="utf-8", newline="\n")
    tmp.replace(path)


def http_json(url: str, data: bytes | None = None, timeout: float = 30.0):
    headers = {"User-Agent": "Voice2Type-i18n-dev/0.1"}
    request = urllib.request.Request(url, data=data, headers=headers)
    delay = 1.0
    for attempt in range(7):
        try:
            with urllib.request.urlopen(request, timeout=timeout) as response:
                return json.loads(response.read().decode("utf-8"))
        except Exception as error:  # network failures and transient HTTP errors
            if attempt == 6:
                raise
            time.sleep(delay)
            delay = min(delay * 2.0, 20.0)
            print(f"retry {attempt + 1} after {error}", file=sys.stderr)
    raise RuntimeError("unreachable")


def fetch_languages() -> None:
    english = http_json(LIST_URL.format(hl="en"))["tl"]
    try:
        from babel import Locale  # optional dev dependency: pip install Babel
    except ImportError:
        Locale = None
        print("Babel is not installed; falling back to Google's translated endonyms", file=sys.stderr)

    def native_name(code: str) -> str:
        if Locale is not None:
            try:
                locale = Locale.parse(code, sep="-")
                name = locale.get_display_name(locale)
                if isinstance(name, str) and name.strip():
                    # Drop CLDR's region/script qualifier for the selector label.
                    name = re.sub(r"\s*[\(（][^)）]*[\)）]\s*$", "", name).strip()
                    return name
            except Exception:
                pass
        try:
            names = http_json(LIST_URL.format(hl=code))["tl"]
            name = names.get(code)
            if isinstance(name, str) and name.strip():
                return name.strip()
        except Exception as error:
            print(f"native name fallback for {code}: {error}", file=sys.stderr)
        return english[code]

    with concurrent.futures.ThreadPoolExecutor(max_workers=12) as pool:
        names = list(pool.map(native_name, english.keys()))
    languages = []
    for code, native in zip(english.keys(), names):
        languages.append(
            {
                "code": code,
                "native_name": native,
                "english_name": english[code],
                "rtl": code in RTL,
            }
        )
    languages.sort(key=lambda item: item["english_name"].casefold())
    write_json(
        LANG_FILE,
        {
            "source": "Google Translate public language list (translate.googleapis.com), fetched 2027-01-01; native names from CLDR via Babel with Google endonym fallback",
            "count": len(languages),
            "languages": languages,
        },
    )
    print(f"wrote {len(languages)} languages to {LANG_FILE}")


def rust_string_keys() -> set[str]:
    keys: set[str] = set()
    for path in sorted((ROOT / "crates").rglob("*.rs")):
        text = path.read_text(encoding="utf-8")
        for pattern in (CALL, MESSAGE_CALL):
            for match in pattern.finditer(text):
                literal = match.group(1)
                try:
                    key = json.loads('"' + literal + '"')
                except json.JSONDecodeError:
                    key = literal.replace('\\"', '"').replace("\\\\", "\\")
                keys.add(key)
    for extra in sorted((ROOT / "locales").glob("*-keys.txt")):
        for line in extra.read_text(encoding="utf-8").splitlines():
            key = line.strip()
            if key:
                keys.add(key)
    return keys


def extract() -> int:
    keys = sorted(rust_string_keys())
    en_path = UI_DIR / "en.json"
    existing = read_json(en_path) if en_path.exists() else {}
    catalog = {key: existing.get(key, key) for key in keys}
    write_json(en_path, catalog)
    print(f"wrote {len(catalog)} English keys to {en_path}")
    return 0


def placeholders(text: str) -> list[str]:
    return sorted(PLACEHOLDER.findall(text))


def validate(allow_missing: bool) -> int:
    errors: list[str] = []
    en = read_json(UI_DIR / "en.json")
    languages = read_json(LANG_FILE)["languages"]
    codes = {item["code"] for item in languages}
    used = rust_string_keys()
    for key in sorted(used - set(en)):
        errors.append(f"source uses missing English key: {key!r}")
    for key in sorted(set(en) - used):
        errors.append(f"English key is unused by source: {key!r}")
    for code in sorted(codes - {"en", "auto"}):
        path = UI_DIR / f"{code}.json"
        if not path.exists():
            errors.append(f"missing locale file: {code}.json")
            continue
        catalog = read_json(path)
        missing = set(en) - set(catalog)
        extra = set(catalog) - set(en)
        if missing and not allow_missing:
            errors.append(f"{code}: missing {len(missing)} keys, e.g. {sorted(missing)[:3]}")
        if extra:
            errors.append(f"{code}: {len(extra)} unknown keys, e.g. {sorted(extra)[:3]}")
        for key, value in catalog.items():
            if key not in en:
                continue
            if not isinstance(value, str) or (key.strip() and not value.strip()):
                errors.append(f"{code}: empty translation for {key!r}")
                continue
            if placeholders(value) != placeholders(key):
                errors.append(
                    f"{code}: placeholders differ for {key!r}: {placeholders(key)} != {placeholders(value)}"
                )
    for path in sorted(UI_DIR.glob("*.json")):
        if path.stem not in codes:
            errors.append(f"unknown locale file: {path.name}")
    if errors:
        for error in errors:
            print("ERROR:", error, file=sys.stderr)
        print(f"validation failed with {len(errors)} error(s)", file=sys.stderr)
        return 1
    print(
        f"ok: {len(en)} UI keys across {len(languages)} languages"
        + (" (missing translations allowed)" if allow_missing else "")
    )
    return 0


def parse_batch(items: list[tuple[str, str]], code: str) -> dict[str, str]:
    body = urllib.parse.urlencode([("q", text) for _, text in items]).encode("utf-8")
    result = http_json(TRANSLATE_URL.format(tl=code), data=body, timeout=45.0)
    if not isinstance(result, list) or len(result) != len(items):
        raise ValueError(f"unexpected batch response shape: {type(result).__name__}")
    out: dict[str, str] = {}
    for (key, _), value in zip(items, result):
        if isinstance(value, list):
            value = "".join(part[0] if isinstance(part, list) else str(part) for part in value)
        out[key] = str(value)
    return out


def protect(key: str) -> tuple[str, list[str]]:
    """Replace named placeholders with numbered ones the translator keeps intact."""
    names = PLACEHOLDER.findall(key)
    index = [0]

    def replace(_match: re.Match[str]) -> str:
        number = index[0]
        index[0] += 1
        return "{" + str(number) + "}"

    return PLACEHOLDER.sub(replace, key), names


def restore(value: str, names: list[str]) -> str:
    for number, name in enumerate(names):
        value = value.replace("{" + str(number) + "}", name)
    return value


def translate_batch(items: list[tuple[str, str]], code: str) -> dict[str, str]:
    """Translate a batch, keeping placeholders intact and retrying damaged entries."""
    prepared = []
    names: dict[str, list[str]] = {}
    for key, source in items:
        protected, names[key] = protect(source)
        prepared.append((key, protected))
    try:
        translated = parse_batch(prepared, code)
    except Exception as error:
        if len(items) == 1:
            raise
        print(f"{code}: batch of {len(items)} failed ({error}); splitting", file=sys.stderr)
        half = len(items) // 2
        merged = translate_batch(items[:half], code)
        merged.update(translate_batch(items[half:], code))
        return merged
    good: dict[str, str] = {}
    for key, source in items:
        value = restore(translated.get(key, ""), names[key])
        if value.strip() and placeholders(value) == placeholders(source):
            good[key] = value
            continue
        if len(items) > 1:
            try:
                single = parse_batch([(key, protect(source)[0])], code).get(key, "")
            except Exception:
                single = ""
            single = restore(single, names[key])
            if single.strip() and placeholders(single) == placeholders(source):
                good[key] = single
                continue
        print(f"warning {code}: keeping English for {key!r}", file=sys.stderr)
        good[key] = source
    return good


def translate_language(
    code: str,
    source: dict[str, str],
    batch_size: int,
    force: bool,
    retry_untranslated: bool,
) -> tuple[str, int]:
    path = UI_DIR / f"{code}.json"
    existing = read_json(path) if path.exists() and not force else {}
    existing = {key: value for key, value in existing.items() if key in source}
    todo = []
    for key, value in source.items():
        if key not in existing:
            todo.append((key, value))
        elif retry_untranslated and existing.get(key) == value:
            todo.append((key, value))
    if not todo:
        write_json(path, dict(sorted(existing.items())))
        return code, 0
    # Sort for deterministic batches; the generated Rust catalog is ordered by key.
    todo.sort()
    for start in range(0, len(todo), batch_size):
        chunk = todo[start : start + batch_size]
        existing.update(translate_batch(chunk, code))
        if start % (batch_size * 8) == 0:
            write_json(path, dict(sorted(existing.items())))
    write_json(path, dict(sorted(existing.items())))
    return code, len(todo)


def translate(args: argparse.Namespace) -> int:
    en = read_json(UI_DIR / "en.json")
    languages = read_json(LANG_FILE)["languages"]
    codes = [item["code"] for item in languages if item["code"] not in ("en", "auto")]
    if args.langs:
        wanted = [part.strip() for part in args.langs.split(",") if part.strip()]
        unknown = set(wanted) - set(codes)
        if unknown:
            print(f"unknown language codes: {sorted(unknown)}", file=sys.stderr)
            return 2
        codes = wanted

    def work(code: str) -> tuple[str, int]:
        try:
            result = translate_language(
                code, en, args.batch, args.force, args.retry_untranslated
            )
            print(f"{code}: {result[1]} strings", flush=True)
            return result
        except Exception as error:
            print(f"FAILED {code}: {error}", flush=True)
            return code, -1

    failed = 0
    with concurrent.futures.ThreadPoolExecutor(max_workers=args.jobs) as pool:
        for code, count in pool.map(work, codes):
            if count < 0:
                failed += 1
    if failed:
        print(f"{failed} language(s) failed; re-run the same command to resume", file=sys.stderr)
        return 1
    return validate(allow_missing=False)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("fetch-languages")
    sub.add_parser("extract")
    val = sub.add_parser("validate")
    val.add_argument("--allow-missing", action="store_true")
    tr = sub.add_parser("translate")
    tr.add_argument("--langs", help="comma-separated Google codes; default all")
    tr.add_argument("--jobs", type=int, default=10)
    tr.add_argument("--batch", type=int, default=32)
    tr.add_argument("--force", action="store_true")
    tr.add_argument("--retry-untranslated", action="store_true")
    args = parser.parse_args()
    if args.command == "fetch-languages":
        fetch_languages()
        return 0
    if args.command == "extract":
        return extract()
    if args.command == "validate":
        return validate(args.allow_missing)
    return translate(args)


if __name__ == "__main__":
    sys.exit(main())
