use std::sync::atomic::{AtomicUsize, Ordering};

use serde::Serialize;

include!(concat!(env!("OUT_DIR"), "/i18n_generated.rs"));

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct UiLanguage {
    pub code: &'static str,
    pub native_name: &'static str,
    pub english_name: &'static str,
    pub rtl: bool,
}

static CURRENT: AtomicUsize = AtomicUsize::new(usize::MAX);

pub fn languages() -> &'static [UiLanguage] {
    LANGUAGES
}

pub fn language_by_code(code: &str) -> Option<&'static UiLanguage> {
    let needle = code.trim().to_ascii_lowercase();
    LANGUAGES
        .binary_search_by(|language| language.code.to_ascii_lowercase().cmp(&needle))
        .ok()
        .map(|index| &LANGUAGES[index])
}

pub fn languages_by_native_name() -> Vec<&'static UiLanguage> {
    let mut list: Vec<&'static UiLanguage> = LANGUAGES.iter().collect();
    list.sort_by(|left, right| {
        left.native_name
            .to_lowercase()
            .cmp(&right.native_name.to_lowercase())
            .then_with(|| left.code.cmp(right.code))
    });
    list
}

pub fn search_languages(query: &str) -> Vec<&'static UiLanguage> {
    let needle = query.trim().to_lowercase();
    let mut list: Vec<&'static UiLanguage> = LANGUAGES
        .iter()
        .filter(|language| {
            language.code != "auto"
                && (needle.is_empty()
                    || language.code.to_lowercase().contains(&needle)
                    || language.native_name.to_lowercase().contains(&needle)
                    || language.english_name.to_lowercase().contains(&needle))
        })
        .collect();
    let rank = |language: &UiLanguage| -> u8 {
        if needle.is_empty() {
            return 0;
        }
        let code = language.code.to_lowercase();
        let native = language.native_name.to_lowercase();
        let english = language.english_name.to_lowercase();
        if code == needle {
            0
        } else if native == needle || english == needle {
            1
        } else if code.starts_with(&needle) {
            2
        } else if native.starts_with(&needle) || english.starts_with(&needle) {
            3
        } else if code.contains(&needle) {
            4
        } else {
            5
        }
    };
    list.sort_by(|left, right| {
        rank(left)
            .cmp(&rank(right))
            .then_with(|| {
                if needle.is_empty() {
                    left.native_name
                        .to_lowercase()
                        .cmp(&right.native_name.to_lowercase())
                } else {
                    left.english_name
                        .to_lowercase()
                        .cmp(&right.english_name.to_lowercase())
                }
            })
            .then_with(|| left.code.cmp(right.code))
    });
    list
}

pub fn normalize_language_tag(tag: &str) -> &'static str {
    let cleaned = tag.trim().replace('_', "-");
    if cleaned.is_empty() {
        return "en";
    }
    let lower = cleaned.to_ascii_lowercase();
    let aliases = [
        ("he", "iw"),
        ("fil", "tl"),
        ("jv", "jw"),
        ("nb", "no"),
        ("nn", "no"),
        ("prs", "fa-AF"),
        ("in", "id"),
    ];
    for (from, to) in aliases {
        if (lower == from || lower.starts_with(&format!("{from}-")))
            && let Some(language) = language_by_code(to)
        {
            return language.code;
        }
    }
    if let Some(language) = language_by_code(&lower) {
        return language.code;
    }
    let parts: Vec<&str> = lower.split('-').collect();
    if parts.len() >= 2 {
        let region_first = format!("{}-{}", parts[0], parts[1].to_ascii_uppercase());
        if let Some(language) = language_by_code(&region_first) {
            return language.code;
        }
    }
    if parts.len() >= 3 {
        let script_region = format!(
            "{}-{}-{}",
            parts[0],
            parts[1],
            parts[2].to_ascii_uppercase()
        );
        if let Some(language) = language_by_code(&script_region) {
            return language.code;
        }
    }
    if let Some(language) = language_by_code(parts[0]) {
        return language.code;
    }
    match parts[0] {
        "zh" => {
            if lower.contains("tw") || lower.contains("hk") || lower.contains("hant") {
                "zh-TW"
            } else {
                "zh-CN"
            }
        }
        _ => "en",
    }
}

#[cfg(target_os = "windows")]
fn raw_os_locale() -> Option<String> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserDefaultLocaleName(locale_name: *mut u16, cch_locale_name: i32) -> i32;
    }
    let mut buffer = [0u16; 85];
    let length = unsafe { GetUserDefaultLocaleName(buffer.as_mut_ptr(), buffer.len() as i32) };
    if length <= 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&buffer[..(length - 1) as usize]))
}

#[cfg(not(target_os = "windows"))]
fn raw_os_locale() -> Option<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|name| {
            std::env::var(name)
                .ok()
                .filter(|value| !value.trim().is_empty())
        })
        .map(|value| value.split('.').next().unwrap_or(&value).to_string())
}

pub fn detect_os_tag() -> String {
    raw_os_locale().unwrap_or_else(|| "en".to_string())
}

pub fn detect_os_language() -> &'static str {
    let tag = detect_os_tag();
    let language = normalize_language_tag(&tag);
    if language == "en"
        && !tag.to_ascii_lowercase().starts_with("en")
        && let Some(fallback) = system_locale_fallback()
    {
        return fallback;
    }
    language
}

#[cfg(target_os = "macos")]
fn system_locale_fallback() -> Option<&'static str> {
    let output = std::process::Command::new("defaults")
        .args(["read", "-g", "AppleLocale"])
        .output()
        .ok()?;
    let tag = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if tag.is_empty() {
        return None;
    }
    Some(normalize_language_tag(&tag))
}

#[cfg(not(target_os = "macos"))]
fn system_locale_fallback() -> Option<&'static str> {
    None
}

pub fn speech_language_for_locale(tag: &str) -> String {
    let ui = normalize_language_tag(tag);
    let candidates: Vec<&str> = match ui {
        "zh-CN" | "zh-TW" | "yue" => vec!["zh", "yue"],
        "iw" => vec!["he"],
        "fa-AF" => vec!["fa"],
        "pt" => vec!["pt", "en"],
        "pt-PT" => vec!["pt", "en"],
        "ms-Arab" => vec!["ms"],
        "pa-Arab" => vec!["pa"],
        other => vec![other, "en"],
    };
    for candidate in candidates {
        if !crate::catalog::packs_covering(candidate).is_empty() {
            return candidate.to_string();
        }
    }
    "en".to_string()
}

pub fn set_ui_language(code: &str) -> &'static UiLanguage {
    let language = language_by_code(code)
        .unwrap_or_else(|| language_by_code("en").expect("English interface catalog is required"));
    let index = LANGUAGES
        .iter()
        .position(|candidate| candidate.code == language.code)
        .unwrap_or(0);
    CURRENT.store(index, Ordering::Relaxed);
    language
}

pub fn ui_language() -> &'static UiLanguage {
    let index = CURRENT.load(Ordering::Relaxed);
    if index == usize::MAX {
        return language_by_code("en").expect("English interface catalog is required");
    }
    &LANGUAGES[index]
}

pub fn ui_is_rtl() -> bool {
    ui_language().rtl
}

fn catalog_for(code: &str) -> Option<&'static [(&'static str, &'static str)]> {
    CATALOGS
        .binary_search_by(|entry| entry.0.cmp(code))
        .ok()
        .map(|index| CATALOGS[index].1)
}

fn lookup_in(catalog: &'static [(&'static str, &'static str)], key: &str) -> Option<&'static str> {
    catalog
        .binary_search_by(|entry| entry.0.cmp(key))
        .ok()
        .map(|index| catalog[index].1)
}

pub fn t_in(code: &str, key: &'static str) -> &'static str {
    if let Some(catalog) = catalog_for(code)
        && let Some(value) = lookup_in(catalog, key)
    {
        return value;
    }
    lookup_in(ENGLISH_CATALOG, key).unwrap_or(key)
}

pub fn t(key: &'static str) -> &'static str {
    t_in(ui_language().code, key)
}

pub fn tf(key: &'static str, args: &[(&str, &str)]) -> String {
    let template = t(key);
    let mut output = template.to_string();
    for (name, value) in args {
        output = output.replace(&format!("{{{name}}}"), value);
    }
    output
}

pub fn tr_owned(key: &str) -> String {
    let code = ui_language().code;
    if let Some(catalog) = catalog_for(code)
        && let Some(value) = lookup_in(catalog, key)
    {
        return value.to_string();
    }
    lookup_in(ENGLISH_CATALOG, key).unwrap_or(key).to_string()
}

pub fn translate_error(message: &str) -> String {
    let code = ui_language().code;
    if code == "en" {
        return message.to_string();
    }
    let catalog = match catalog_for(code) {
        Some(catalog) => catalog,
        None => return message.to_string(),
    };
    for (key, value) in catalog {
        if *key == message {
            return (*value).to_string();
        }
        if key.contains('{')
            && let Some(rendered) = match_template(key, value, message)
        {
            return rendered;
        }
    }
    message.to_string()
}

fn match_template(key: &str, value: &str, message: &str) -> Option<String> {
    let mut pattern = String::from("^");
    let mut names: Vec<String> = Vec::new();
    let mut rest = key;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let close = after.find('}')?;
        let name = &after[..close];
        pattern.push_str(&regex_escape(&rest[..open]));
        pattern.push_str("(.*?)");
        names.push(name.to_string());
        rest = &after[close + 1..];
    }
    pattern.push_str(&regex_escape(rest));
    pattern.push('$');
    let captures = simple_capture(&pattern, message)?;
    let mut output = value.to_string();
    for (name, captured) in names.iter().zip(captures.iter()) {
        output = output.replace(&format!("{{{name}}}"), captured);
    }
    Some(output)
}

fn regex_escape(text: &str) -> String {
    let mut escaped = String::new();
    for character in text.chars() {
        if matches!(
            character,
            '.' | '^' | '$' | '*' | '+' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '|' | '\\'
        ) {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

fn simple_capture(pattern: &str, text: &str) -> Option<Vec<String>> {
    let mut literals: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut chars = pattern.chars().peekable();
    while let Some(character) = chars.next() {
        if character == '\\' {
            if let Some(next) = chars.next() {
                current.push(next);
            }
        } else if pattern.contains("(.*?)") && character == '(' && chars.peek() == Some(&'.') {
            for _ in 0..4 {
                chars.next();
            }
            literals.push(std::mem::take(&mut current));
        } else {
            current.push(character);
        }
    }
    literals.push(current);
    if literals.len() < 2 {
        return None;
    }
    let core = literals.last()?.trim_end_matches('$').to_string();
    let prefix = literals.first()?.clone();
    let mut offset = 0usize;
    if !prefix.is_empty() {
        if !text.starts_with(&prefix) {
            return None;
        }
        offset = prefix.len();
    }
    let end = if core.is_empty() {
        text.len()
    } else {
        text[offset..].rfind(&core)? + offset
    };
    let captures = literals[1..literals.len() - 1].iter().fold(
        (Vec::new(), offset, end),
        |(mut values, start, limit), literal| {
            if literal.is_empty() {
                values.push(String::new());
                return (values, start, limit);
            }
            match text[start..limit].find(literal) {
                Some(position) => {
                    values.push(text[start..start + position].to_string());
                    (values, start + position + literal.len(), limit)
                }
                None => (values, limit, limit),
            }
        },
    );
    let (mut values, start, _) = captures;
    values.push(text[start.min(end)..end].to_string());
    Some(values)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn placeholders(text: &str) -> Vec<String> {
        let mut found = Vec::new();
        let mut rest = text;
        while let Some(open) = rest.find('{') {
            let after = &rest[open + 1..];
            let Some(close) = after.find('}') else {
                break;
            };
            let name = &after[..close];
            if !name.is_empty()
                && name
                    .chars()
                    .all(|character| character.is_ascii_alphanumeric() || character == '_')
            {
                found.push(name.to_string());
            }
            rest = &after[close + 1..];
        }
        found.sort();
        found
    }

    #[test]
    fn language_table_is_sorted_unique_and_covers_google_list() {
        assert!(LANGUAGES.len() >= 240);
        let mut previous = "";
        for language in LANGUAGES {
            assert!(language.code > previous, "{} out of order", language.code);
            previous = language.code;
            assert!(!language.native_name.trim().is_empty());
            assert!(!language.english_name.trim().is_empty());
        }
        assert!(language_by_code("bn").is_some());
        assert!(language_by_code("zh-CN").is_some());
        assert!(language_by_code("iw").is_some());
        assert_eq!(language_by_code("en").unwrap().native_name, "English");
    }

    #[test]
    fn every_catalog_has_every_english_key_and_placeholder() {
        assert!(!ENGLISH_CATALOG.is_empty());
        for (key, value) in ENGLISH_CATALOG {
            assert_eq!(key, value, "English catalog must map keys to themselves");
            let mut previous = "";
            let _ = previous;
            let _ = value;
            previous = key;
            let _ = previous;
        }
        let keys: BTreeSet<&str> = ENGLISH_CATALOG.iter().map(|entry| entry.0).collect();
        for (index, (code, catalog)) in CATALOGS.iter().enumerate() {
            assert!(
                CATALOGS.windows(2).all(|pair| pair[0].0 < pair[1].0),
                "catalogs must be sorted"
            );
            let mut previous_key = "";
            for (key, value) in *catalog {
                assert!(*key > previous_key, "{code} catalog is not sorted");
                previous_key = key;
                assert!(keys.contains(key), "{code} has unknown key {key}");
                assert!(!value.trim().is_empty(), "{code} has empty value for {key}");
                assert_eq!(
                    placeholders(key),
                    placeholders(value),
                    "{code} placeholder mismatch for {key}"
                );
            }
            assert!(
                catalog.len() >= ENGLISH_CATALOG.len(),
                "{code} is missing keys"
            );
            let _ = index;
        }
    }

    #[test]
    fn language_tag_normalization_handles_aliases_and_regions() {
        assert_eq!(normalize_language_tag("bn_BD"), "bn");
        assert_eq!(normalize_language_tag("he-IL"), "iw");
        assert_eq!(normalize_language_tag("fil-PH"), "tl");
        assert_eq!(normalize_language_tag("zh_Hans_CN"), "zh-CN");
        assert_eq!(normalize_language_tag("zh-Hant-TW"), "zh-TW");
        assert_eq!(normalize_language_tag("pt-BR"), "pt");
        assert_eq!(normalize_language_tag("pt-PT"), "pt-PT");
        assert_eq!(normalize_language_tag("fr-CA"), "fr-CA");
        assert_eq!(normalize_language_tag("nb-NO"), "no");
        assert_eq!(normalize_language_tag("unknown-language"), "en");
        assert_eq!(normalize_language_tag(""), "en");
    }

    #[test]
    fn lookups_format_and_fall_back_safely() {
        set_ui_language("en");
        assert_eq!(t_in("en", "Settings"), "Settings");
        assert_eq!(t_in("zz", "Settings"), "Settings");
        assert_eq!(t_in("zz", "Not a real key"), "Not a real key");
        let sample = tf("Signed in as {name}", &[("name", "Ada")]);
        assert_eq!(sample, "Signed in as Ada");
        assert_eq!(tr_owned("Not a real key"), "Not a real key");
        set_ui_language("en");
    }

    #[test]
    fn interface_language_is_searchable_by_native_name_and_code() {
        let found = search_languages("বাংলা");
        assert!(found.iter().any(|language| language.code == "bn"));
        let found = search_languages("Deutsch");
        assert!(found.iter().any(|language| language.code == "de"));
        let sorted = languages_by_native_name();
        assert_eq!(sorted.len(), LANGUAGES.len());
        assert!(language_by_code("ar").unwrap().rtl);
        assert!(!language_by_code("bn").unwrap().rtl);
    }

    #[test]
    fn os_speech_mapping_only_returns_downloadable_packs() {
        for language in LANGUAGES {
            let speech = speech_language_for_locale(language.code);
            assert!(
                !crate::catalog::packs_covering(&speech).is_empty(),
                "{} mapped to unavailable speech language {speech}",
                language.code
            );
        }
        assert_eq!(speech_language_for_locale("zh-TW"), "zh");
        assert_eq!(speech_language_for_locale("he-IL"), "he");
        assert_eq!(speech_language_for_locale("bn-BD"), "bn");
    }

    #[test]
    fn catalog_count_and_native_names_are_populated() {
        assert!(!languages().is_empty());
        assert!(language_by_code("ar").unwrap().rtl);
        assert!(language_by_code("ur").unwrap().rtl);
        assert!(!language_by_code("ja").unwrap().rtl);
    }
}
