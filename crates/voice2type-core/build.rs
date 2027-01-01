use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::PathBuf;

use serde_json::Value;

fn rust_literal(value: &str) -> String {
    format!("{value:?}")
}

fn emit_catalog(out: &mut String, name: &str, catalog: &BTreeMap<String, String>) {
    out.push_str(&format!("static {name}: &[(&str, &str)] = &[\n"));
    for (key, value) in catalog {
        out.push_str(&format!(
            "    ({}, {}),\n",
            rust_literal(key),
            rust_literal(value)
        ));
    }
    out.push_str("];\n");
}

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let root = manifest.join("../..");
    let locale_dir = root.join("locales");
    let ui_dir = locale_dir.join("ui");
    println!("cargo:rerun-if-changed={}", locale_dir.display());
    println!("cargo:rerun-if-changed={}", ui_dir.display());

    let languages_raw = fs::read_to_string(locale_dir.join("languages.json"))
        .expect("locales/languages.json is required");
    let languages: Value = serde_json::from_str(&languages_raw).expect("valid languages.json");
    let mut entries: Vec<(String, String, String, bool)> = languages["languages"]
        .as_array()
        .expect("languages array")
        .iter()
        .map(|item| {
            (
                item["code"].as_str().unwrap().to_string(),
                item["native_name"].as_str().unwrap().to_string(),
                item["english_name"].as_str().unwrap().to_string(),
                item["rtl"].as_bool().unwrap_or(false),
            )
        })
        .collect();
    entries.sort_by(|left, right| left.0.cmp(&right.0));

    let mut generated = String::new();
    generated.push_str("pub static LANGUAGES: &[UiLanguage] = &[\n");
    for (code, native, english, rtl) in &entries {
        generated.push_str(&format!(
            "    UiLanguage {{ code: {}, native_name: {}, english_name: {}, rtl: {} }},\n",
            rust_literal(code),
            rust_literal(native),
            rust_literal(english),
            rtl
        ));
    }
    generated.push_str("];\n");

    let mut catalogs: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    if let Ok(read_dir) = fs::read_dir(&ui_dir) {
        for entry in read_dir.flatten() {
            let path = entry.path();
            if path.extension().and_then(|value| value.to_str()) != Some("json") {
                continue;
            }
            let code = path
                .file_stem()
                .and_then(|value| value.to_str())
                .expect("locale file name")
                .to_string();
            println!("cargo:rerun-if-changed={}", path.display());
            let raw = fs::read_to_string(&path).expect("valid locale JSON");
            let parsed: Value = serde_json::from_str(&raw).expect("locale JSON object");
            let mut catalog = BTreeMap::new();
            for (key, value) in parsed.as_object().expect("locale object") {
                catalog.insert(
                    key.clone(),
                    value.as_str().expect("translation string").to_string(),
                );
            }
            catalogs.insert(code, catalog);
        }
    }

    let empty = BTreeMap::new();
    let english = catalogs.get("en").unwrap_or(&empty);
    emit_catalog(&mut generated, "ENGLISH_CATALOG", english);

    let mut locale_codes: Vec<String> = entries.iter().map(|entry| entry.0.clone()).collect();
    locale_codes.sort();
    locale_codes.dedup();
    let mut table_entries = String::new();
    for code in &locale_codes {
        if code == "en" {
            continue;
        }
        let catalog = catalogs.get(code).unwrap_or(&empty);
        let name = format!("CATALOG_{}", code.replace('-', "_").to_uppercase());
        emit_catalog(&mut generated, &name, catalog);
        table_entries.push_str(&format!("    ({}, {}),\n", rust_literal(code), name));
    }
    generated.push_str("static CATALOGS: &[(&str, &[(&str, &str)])] = &[\n");
    generated.push_str(&table_entries);
    generated.push_str("];\n");

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    fs::write(out_dir.join("i18n_generated.rs"), generated).expect("write generated i18n");
}
