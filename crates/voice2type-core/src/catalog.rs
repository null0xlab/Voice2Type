pub const MODEL_REVISION: &str = "0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239";
pub const MODEL_BASE_URL: &str = "https://huggingface.co/TelegramMessenger/TinyASR/resolve/0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pack {
    pub id: &'static str,
    pub file_name: &'static str,
    pub compressed_size: u64,
    pub compressed_sha256: &'static str,
    pub uncompressed_sha256: Option<&'static str>,
    pub languages: &'static [&'static str],
    pub release_gated: bool,
}

impl Pack {
    pub fn url(&self) -> String {
        format!("{MODEL_BASE_URL}/models/{}", self.file_name)
    }

    pub fn uncompressed_file_name(&self) -> String {
        self.file_name.trim_end_matches(".gz").to_string()
    }

    pub fn coverage_label(&self) -> String {
        let names: Vec<&str> = self
            .languages
            .iter()
            .map(|code| language_name(code).unwrap_or(code))
            .collect();
        let count = self.languages.len().to_string();
        let word = if self.languages.len() == 1 {
            crate::i18n::t("language")
        } else {
            crate::i18n::t("languages")
        };
        crate::i18n::tf(
            "1 pack covers {count} {word}: {names}",
            &[
                ("count", &count),
                ("word", word),
                ("names", &names.join(", ")),
            ],
        )
    }

    pub fn language_chips(&self) -> String {
        self.languages
            .iter()
            .map(|code| format!("{} ({code})", language_name(code).unwrap_or(code)))
            .collect::<Vec<_>>()
            .join(" - ")
    }
}

pub const VAD: Pack = Pack {
    id: "_shared",
    file_name: "silero_vad.onnx.gz",
    compressed_size: 1_936_861,
    compressed_sha256: "4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13",
    uncompressed_sha256: Some("f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31"),
    languages: &[],
    release_gated: false,
};

pub const PACKS: [Pack; 38] = [
    Pack {
        id: "am",
        file_name: "am.tzf.gz",
        compressed_size: 36_730_123,
        compressed_sha256: "51a75b6df8bdc1b1d220015c5a9849499dfe63b8e1c59b7e9d4fa5777f6bb827",
        uncompressed_sha256: None,
        languages: &["am"],
        release_gated: false,
    },
    Pack {
        id: "ar",
        file_name: "ar.tzf.gz",
        compressed_size: 31_288_180,
        compressed_sha256: "ab77dcb6a17fd2b4b0d0ecf1534f6b1147ab28dbabcd6e5a4c4340bdd5eeb4e3",
        uncompressed_sha256: None,
        languages: &["ar"],
        release_gated: false,
    },
    Pack {
        id: "be",
        file_name: "be.tzf.gz",
        compressed_size: 36_771_925,
        compressed_sha256: "550c75a2e67f7d9a8f9a294a30d174ea3d4e6823035ce7905581f034c406f744",
        uncompressed_sha256: None,
        languages: &["be"],
        release_gated: false,
    },
    Pack {
        id: "bg-sr-hr-bs-sl-mk",
        file_name: "bg-sr-hr-bs-sl-mk.tzf.gz",
        compressed_size: 36_792_910,
        compressed_sha256: "5a0818f88129b4ca15a6e5684901329a056661d9b8b8025d69ac8bb242d9d189",
        uncompressed_sha256: None,
        languages: &["bg", "sr", "hr", "bs", "sl", "mk"],
        release_gated: false,
    },
    Pack {
        id: "bn",
        file_name: "bn.tzf.gz",
        compressed_size: 35_834_382,
        compressed_sha256: "acf676cdf33b97072f83224a5af7af105f1a4d86d7e448b6a4afc5d387cba791",
        uncompressed_sha256: Some(
            "4ffebaba81f6b29ea4a17e36c7027469b582ef53bd813c640176db3418bb8d04",
        ),
        languages: &["bn"],
        release_gated: true,
    },
    Pack {
        id: "el",
        file_name: "el.tzf.gz",
        compressed_size: 35_845_004,
        compressed_sha256: "d3f8672c1908d2bcc34c92ee33b32ea89deea0c0e94559b923d5b4a7f3cc2361",
        uncompressed_sha256: None,
        languages: &["el"],
        release_gated: false,
    },
    Pack {
        id: "en-es-it-pt",
        file_name: "en-es-it-pt.tzf.gz",
        compressed_size: 32_201_841,
        compressed_sha256: "7f2dcfcf16abd076769291aff538afa48ae08697c1ec69b90c7b9896f28b2e20",
        uncompressed_sha256: None,
        languages: &["en", "es", "it", "pt"],
        release_gated: false,
    },
    Pack {
        id: "en-fa",
        file_name: "en-fa.tzf.gz",
        compressed_size: 30_111_631,
        compressed_sha256: "026ec5da9f9eede7619f2c18e1fe2766a389dd6368f998572d2edc7cb9e36411",
        uncompressed_sha256: None,
        languages: &["en", "fa"],
        release_gated: false,
    },
    Pack {
        id: "en-km",
        file_name: "en-km.tzf.gz",
        compressed_size: 30_127_841,
        compressed_sha256: "3c967ecf85208ef859f8610084df306b844f01a82f072aeda1413f960774d590",
        uncompressed_sha256: None,
        languages: &["en", "km"],
        release_gated: false,
    },
    Pack {
        id: "en-ru-uk",
        file_name: "en-ru-uk.tzf.gz",
        compressed_size: 33_400_935,
        compressed_sha256: "5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53",
        uncompressed_sha256: Some(
            "78ab8bfdf294829dcc804ec9403283bb9ce4e69483ea59812c49ea5934b7ee69",
        ),
        languages: &["en", "ru", "uk"],
        release_gated: true,
    },
    Pack {
        id: "fa",
        file_name: "fa.tzf.gz",
        compressed_size: 35_815_690,
        compressed_sha256: "88dce8f9af55e337f325834222808017fe5764a35e5a8ac52375b4779808e71f",
        uncompressed_sha256: None,
        languages: &["fa"],
        release_gated: false,
    },
    Pack {
        id: "fr-de",
        file_name: "fr-de.tzf.gz",
        compressed_size: 32_274_593,
        compressed_sha256: "bad824503ae2250abab9004e36e863746e540209e01200a2294314e185a6b226",
        uncompressed_sha256: None,
        languages: &["fr", "de"],
        release_gated: false,
    },
    Pack {
        id: "gu-bn-pa-si-or-as",
        file_name: "gu-bn-pa-si-or-as.tzf.gz",
        compressed_size: 38_290_793,
        compressed_sha256: "5199fb8981ed019731d7baa1b078043607814b9c10ee76f0ef741a4583d9c83d",
        uncompressed_sha256: None,
        languages: &["gu", "bn", "pa", "si", "or", "as"],
        release_gated: false,
    },
    Pack {
        id: "he",
        file_name: "he.tzf.gz",
        compressed_size: 37_799_563,
        compressed_sha256: "dcda824d137c690816796803af6dfccaab82beb3a1d9387e446803b12aa2d365",
        uncompressed_sha256: None,
        languages: &["he"],
        release_gated: false,
    },
    Pack {
        id: "hi-mr-ur",
        file_name: "hi-mr-ur.tzf.gz",
        compressed_size: 31_845_582,
        compressed_sha256: "e3e961db0dfb0fc7508b70015280a1e7aae97d5a458840ca08b7d475e59a94ed",
        uncompressed_sha256: None,
        languages: &["hi", "mr", "ur"],
        release_gated: false,
    },
    Pack {
        id: "hu-fi-et",
        file_name: "hu-fi-et.tzf.gz",
        compressed_size: 37_774_766,
        compressed_sha256: "1a9748a89206e1dd0d34111d36e9c26e6ce81118da9258287601adcaaebca353",
        uncompressed_sha256: None,
        languages: &["hu", "fi", "et"],
        release_gated: false,
    },
    Pack {
        id: "id-ms",
        file_name: "id-ms.tzf.gz",
        compressed_size: 31_307_736,
        compressed_sha256: "5f4dc3a9a59b4ffbac3dfcef3cbd487c1859cb3967f38c1400e7a85230ae7eac",
        uncompressed_sha256: None,
        languages: &["id", "ms"],
        release_gated: false,
    },
    Pack {
        id: "ja",
        file_name: "ja.tzf.gz",
        compressed_size: 38_764_152,
        compressed_sha256: "a45ae9ceefd835f445129186d305162ee40a2c7603b2c8bd762e4a51cbb303d7",
        uncompressed_sha256: None,
        languages: &["ja"],
        release_gated: false,
    },
    Pack {
        id: "ka-hy",
        file_name: "ka-hy.tzf.gz",
        compressed_size: 36_813_389,
        compressed_sha256: "28977ea8f4dae34968e1bc8f717dc8c34773fdbad97e5991c4fa369e22e5d73b",
        uncompressed_sha256: None,
        languages: &["ka", "hy"],
        release_gated: false,
    },
    Pack {
        id: "kk-ky",
        file_name: "kk-ky.tzf.gz",
        compressed_size: 37_766_858,
        compressed_sha256: "9af0bc3bb49824d7c5e02a9f81118b19d5d8984af75479a8ab18e8e0ccc7bd12",
        uncompressed_sha256: None,
        languages: &["kk", "ky"],
        release_gated: false,
    },
    Pack {
        id: "ko",
        file_name: "ko.tzf.gz",
        compressed_size: 37_771_646,
        compressed_sha256: "90628502ceb88b0d06f7d47a0d01f2a2c5be7ff5df940050c8a58837396a24f0",
        uncompressed_sha256: None,
        languages: &["ko"],
        release_gated: false,
    },
    Pack {
        id: "ku",
        file_name: "ku.tzf.gz",
        compressed_size: 36_787_158,
        compressed_sha256: "142e1985f19571e75761fecd7d40d27d67f6c21090e4245cdebbb28205b08ae8",
        uncompressed_sha256: None,
        languages: &["ku"],
        release_gated: false,
    },
    Pack {
        id: "lt-lv",
        file_name: "lt-lv.tzf.gz",
        compressed_size: 36_807_639,
        compressed_sha256: "908d833e27a77289c20ff114b9567e45836d33eb7b79af037df649906b7d6991",
        uncompressed_sha256: None,
        languages: &["lt", "lv"],
        release_gated: false,
    },
    Pack {
        id: "mn",
        file_name: "mn.tzf.gz",
        compressed_size: 36_715_471,
        compressed_sha256: "4ad0c074a4996f2e7de27a96504b5967fb53dc218b1c701c7c7b34d87f50f295",
        uncompressed_sha256: None,
        languages: &["mn"],
        release_gated: false,
    },
    Pack {
        id: "my",
        file_name: "my.tzf.gz",
        compressed_size: 35_838_550,
        compressed_sha256: "d0deec7b8c745e5f66424c3b98e745d300b0c5f881372a040216dfcbdffda7ce",
        uncompressed_sha256: None,
        languages: &["my"],
        release_gated: false,
    },
    Pack {
        id: "nl-sv-no-da-is-af",
        file_name: "nl-sv-no-da-is-af.tzf.gz",
        compressed_size: 38_278_216,
        compressed_sha256: "f3953e13b986071c11fc333ae6d9ca973fc0a67e9364fb5203e4ac7082e8d234",
        uncompressed_sha256: None,
        languages: &["nl", "sv", "no", "da", "is", "af"],
        release_gated: false,
    },
    Pack {
        id: "pl-cs-sk",
        file_name: "pl-cs-sk.tzf.gz",
        compressed_size: 31_813_763,
        compressed_sha256: "66ecf9a7b787e9dc77e8b1eb56357e38f309101ea8c531825b34961f8da891fd",
        uncompressed_sha256: None,
        languages: &["pl", "cs", "sk"],
        release_gated: false,
    },
    Pack {
        id: "ro-sq",
        file_name: "ro-sq.tzf.gz",
        compressed_size: 36_809_390,
        compressed_sha256: "3ded1e7a2330cf38ebabbf1521d90f91ab6f3c32fbf01be009910fc190546d91",
        uncompressed_sha256: None,
        languages: &["ro", "sq"],
        release_gated: false,
    },
    Pack {
        id: "ta-te-kn-ml",
        file_name: "ta-te-kn-ml.tzf.gz",
        compressed_size: 38_749_394,
        compressed_sha256: "650a602c38c3472f0edc7aed79419fa059dc1b8887dc2e49e2333503add04853",
        uncompressed_sha256: None,
        languages: &["ta", "te", "kn", "ml"],
        release_gated: false,
    },
    Pack {
        id: "tg",
        file_name: "tg.tzf.gz",
        compressed_size: 36_742_394,
        compressed_sha256: "362f72d70df36b7c7dfeb78b440165d2c3035468dcb39eed0997aa371ebe2f69",
        uncompressed_sha256: None,
        languages: &["tg"],
        release_gated: false,
    },
    Pack {
        id: "th-lo",
        file_name: "th-lo.tzf.gz",
        compressed_size: 36_804_870,
        compressed_sha256: "0293cfe94a3a344c308365e348570427d6436f7bcc737da961d69eedc4c2b7d8",
        uncompressed_sha256: None,
        languages: &["th", "lo"],
        release_gated: false,
    },
    Pack {
        id: "tk",
        file_name: "tk.tzf.gz",
        compressed_size: 36_778_359,
        compressed_sha256: "17c8a03f92f6a80f3d20536fea81b685b8fe801f7b2226c767cf0f27fb27c967",
        uncompressed_sha256: None,
        languages: &["tk"],
        release_gated: false,
    },
    Pack {
        id: "tr-az",
        file_name: "tr-az.tzf.gz",
        compressed_size: 31_313_496,
        compressed_sha256: "8c24de3262e4615cb0734a32be7ebf9e48eaddf60d9a9bfd4f95d16bb0691a78",
        uncompressed_sha256: None,
        languages: &["tr", "az"],
        release_gated: false,
    },
    Pack {
        id: "tt-ba",
        file_name: "tt-ba.tzf.gz",
        compressed_size: 37_754_681,
        compressed_sha256: "3417ec872ce7cd9fff0935534a01d788d05b66d5c3e1b6c84f2b46d020442052",
        uncompressed_sha256: None,
        languages: &["tt", "ba"],
        release_gated: false,
    },
    Pack {
        id: "uz",
        file_name: "uz.tzf.gz",
        compressed_size: 34_192_838,
        compressed_sha256: "28593eb4d94907077162a508c3953913e25ee1ae7e1c49888812e86e4a955546",
        uncompressed_sha256: None,
        languages: &["uz"],
        release_gated: false,
    },
    Pack {
        id: "vi",
        file_name: "vi.tzf.gz",
        compressed_size: 36_794_068,
        compressed_sha256: "57435cb0ccc03aabd571b15fe550dcb5474f7abc75d4e7f541aaa7d5cf6d25fe",
        uncompressed_sha256: None,
        languages: &["vi"],
        release_gated: false,
    },
    Pack {
        id: "yue",
        file_name: "yue.tzf.gz",
        compressed_size: 39_728_127,
        compressed_sha256: "8e7cce5aed5c546930259bb7f0eb5073b72194c2a403775b5b30e00c32fec29e",
        uncompressed_sha256: None,
        languages: &["yue"],
        release_gated: false,
    },
    Pack {
        id: "zh",
        file_name: "zh.tzf.gz",
        compressed_size: 37_248_428,
        compressed_sha256: "533cd1ccf30fc6f4e0308dfa81f80f0323bacc51a927c1850a24e7a8e176bb59",
        uncompressed_sha256: None,
        languages: &["zh"],
        release_gated: false,
    },
];

pub fn pack_by_id(id: &str) -> Option<&'static Pack> {
    PACKS.iter().find(|pack| pack.id == id)
}

pub fn pack_by_file_name(file_name: &str) -> Option<&'static Pack> {
    let normalized = file_name.trim_end_matches(".gz");
    PACKS
        .iter()
        .find(|pack| pack.file_name == file_name || pack.uncompressed_file_name() == normalized)
}

pub fn language_name(code: &str) -> Option<&'static str> {
    let name = match code {
        "af" => "Afrikaans",
        "am" => "Amharic",
        "ar" => "Arabic",
        "as" => "Assamese",
        "az" => "Azerbaijani",
        "ba" => "Bashkir",
        "be" => "Belarusian",
        "bg" => "Bulgarian",
        "bn" => "Bengali",
        "bs" => "Bosnian",
        "cs" => "Czech",
        "da" => "Danish",
        "de" => "German",
        "el" => "Greek",
        "en" => "English",
        "es" => "Spanish",
        "et" => "Estonian",
        "fa" => "Persian",
        "fi" => "Finnish",
        "fr" => "French",
        "gu" => "Gujarati",
        "he" => "Hebrew",
        "hi" => "Hindi",
        "hr" => "Croatian",
        "hu" => "Hungarian",
        "hy" => "Armenian",
        "id" => "Indonesian",
        "is" => "Icelandic",
        "it" => "Italian",
        "ja" => "Japanese",
        "ka" => "Georgian",
        "kk" => "Kazakh",
        "km" => "Khmer",
        "kn" => "Kannada",
        "ko" => "Korean",
        "ku" => "Kurdish",
        "ky" => "Kyrgyz",
        "lo" => "Lao",
        "lt" => "Lithuanian",
        "lv" => "Latvian",
        "mk" => "Macedonian",
        "ml" => "Malayalam",
        "mn" => "Mongolian",
        "mr" => "Marathi",
        "ms" => "Malay",
        "my" => "Burmese",
        "nl" => "Dutch",
        "no" => "Norwegian",
        "or" => "Odia",
        "pa" => "Punjabi",
        "pl" => "Polish",
        "pt" => "Portuguese",
        "ro" => "Romanian",
        "ru" => "Russian",
        "si" => "Sinhala",
        "sk" => "Slovak",
        "sl" => "Slovenian",
        "sq" => "Albanian",
        "sr" => "Serbian",
        "sv" => "Swedish",
        "ta" => "Tamil",
        "te" => "Telugu",
        "tg" => "Tajik",
        "th" => "Thai",
        "tk" => "Turkmen",
        "tr" => "Turkish",
        "tt" => "Tatar",
        "uk" => "Ukrainian",
        "ur" => "Urdu",
        "uz" => "Uzbek",
        "vi" => "Vietnamese",
        "yue" => "Cantonese",
        "zh" => "Chinese",
        _ => return None,
    };
    Some(name)
}

pub fn language_label(code: &str) -> String {
    match language_name(code) {
        Some(name) => format!("{name} ({code})"),
        None => code.to_string(),
    }
}

pub fn search_packs(query: &str) -> Vec<&'static Pack> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return PACKS.iter().collect();
    }
    PACKS
        .iter()
        .filter(|pack| {
            pack.id.to_lowercase().contains(&needle)
                || pack.file_name.to_lowercase().contains(&needle)
                || pack.languages.iter().any(|code| {
                    code.to_lowercase().contains(&needle)
                        || language_name(code)
                            .is_some_and(|name| name.to_lowercase().contains(&needle))
                })
        })
        .collect()
}

pub fn packs_covering(language: &str) -> Vec<&'static Pack> {
    PACKS
        .iter()
        .filter(|pack| pack.languages.contains(&language))
        .collect()
}

pub fn provider_for(language: &str, installed_ids: &[String]) -> Option<&'static Pack> {
    PACKS.iter().find(|pack| {
        installed_ids.iter().any(|id| id == pack.id) && pack.languages.contains(&language)
    })
}

pub fn installed_languages(installed_ids: &[String]) -> Vec<&'static str> {
    let mut languages = Vec::new();
    for pack in &PACKS {
        if installed_ids.iter().any(|id| id == pack.id) {
            for code in pack.languages {
                if !languages.contains(code) {
                    languages.push(*code);
                }
            }
        }
    }
    languages
}

pub fn default_active_language(locale: Option<&str>, installed_languages: &[&str]) -> String {
    if locale.is_some_and(|value| value.to_ascii_lowercase().starts_with("bn"))
        && installed_languages.contains(&"bn")
    {
        return "bn".to_string();
    }
    if installed_languages.contains(&"en") {
        return "en".to_string();
    }
    installed_languages
        .first()
        .map(|code| (*code).to_string())
        .unwrap_or_default()
}

pub fn next_language(current: &str, installed_languages: &[&str]) -> Option<String> {
    if installed_languages.len() < 2 {
        return None;
    }
    let index = installed_languages
        .iter()
        .position(|code| *code == current)
        .unwrap_or(installed_languages.len().saturating_sub(1));
    let next = installed_languages[(index + 1) % installed_languages.len()];
    Some(next.to_string())
}

pub fn selected_total(selected_ids: &[String]) -> (usize, u64) {
    let mut count = 0;
    let mut total = 0;
    for pack in &PACKS {
        if selected_ids.iter().any(|id| id == pack.id) {
            count += 1;
            total += pack.compressed_size;
        }
    }
    (count, total)
}

pub fn format_size(bytes: u64) -> String {
    let value = bytes as f64;
    if value >= 1_000_000_000.0 {
        format!("{:.1} GB", value / 1_000_000_000.0)
    } else if value >= 1_000_000.0 {
        format!("{:.1} MB", value / 1_000_000.0)
    } else if value >= 1_000.0 {
        format!("{:.1} kB", value / 1_000.0)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_has_38_asr_packs_and_shared_vad() {
        assert_eq!(PACKS.len(), 38);
        assert_eq!(VAD.id, "_shared");
        assert_eq!(PACKS[0].id, "am");
        assert_eq!(PACKS[37].id, "zh");
        for pack in &PACKS {
            assert!(pack.file_name.ends_with(".tzf.gz"));
            assert_eq!(pack.compressed_sha256.len(), 64);
            assert!(!pack.languages.is_empty());
            if let Some(hash) = pack.uncompressed_sha256 {
                assert_eq!(hash.len(), 64);
            }
            assert!(pack_by_id(pack.id).is_some());
            assert!(pack_by_file_name(pack.file_name).is_some());
            assert!(pack_by_file_name(&pack.uncompressed_file_name()).is_some());
        }
    }

    #[test]
    fn release_gated_and_uncompressed_pins_match_plan() {
        let gated: Vec<&str> = PACKS
            .iter()
            .filter(|pack| pack.release_gated)
            .map(|pack| pack.id)
            .collect();
        assert_eq!(gated, vec!["bn", "en-ru-uk"]);
        let bn = pack_by_id("bn").unwrap();
        assert_eq!(
            bn.uncompressed_sha256,
            Some("4ffebaba81f6b29ea4a17e36c7027469b582ef53bd813c640176db3418bb8d04")
        );
        let en = pack_by_id("en-ru-uk").unwrap();
        assert_eq!(
            en.uncompressed_sha256,
            Some("78ab8bfdf294829dcc804ec9403283bb9ce4e69483ea59812c49ea5934b7ee69")
        );
        assert_eq!(
            VAD.uncompressed_sha256,
            Some("f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31")
        );
    }

    #[test]
    fn coverage_is_explicit_for_multilanguage_packs() {
        let en = pack_by_id("en-ru-uk").unwrap();
        assert_eq!(
            en.language_chips(),
            "English (en) - Russian (ru) - Ukrainian (uk)"
        );
        assert_eq!(
            en.coverage_label(),
            "1 pack covers 3 languages: English, Russian, Ukrainian"
        );
        let bn = pack_by_id("bn").unwrap();
        assert_eq!(bn.coverage_label(), "1 pack covers 1 language: Bengali");
    }

    #[test]
    fn search_matches_id_file_code_and_display_name() {
        assert_eq!(
            search_packs("bn").iter().filter(|p| p.id == "bn").count(),
            1
        );
        assert!(
            search_packs("en-ru-uk")
                .iter()
                .any(|pack| pack.id == "en-ru-uk")
        );
        assert!(
            search_packs("ukrainian")
                .iter()
                .any(|pack| pack.id == "en-ru-uk")
        );
        assert!(
            search_packs("bengali")
                .iter()
                .any(|pack| pack.id == "gu-bn-pa-si-or-as")
        );
        assert!(search_packs("no such language").is_empty());
        assert_eq!(search_packs("").len(), 38);
    }

    #[test]
    fn installed_languages_are_unique_and_in_catalog_order() {
        let installed = vec![
            "en-ru-uk".to_string(),
            "bn".to_string(),
            "gu-bn-pa-si-or-as".to_string(),
        ];
        let languages = installed_languages(&installed);
        assert_eq!(
            languages,
            vec!["bn", "en", "ru", "uk", "gu", "pa", "si", "or", "as"]
        );
    }

    #[test]
    fn provider_resolution_prefers_first_catalog_pack() {
        let installed = vec!["gu-bn-pa-si-or-as".to_string(), "bn".to_string()];
        assert_eq!(provider_for("bn", &installed).unwrap().id, "bn");
        let after_removal = vec!["gu-bn-pa-si-or-as".to_string()];
        assert_eq!(
            provider_for("bn", &after_removal).unwrap().id,
            "gu-bn-pa-si-or-as"
        );
        assert!(provider_for("bn", &[]).is_none());
    }

    #[test]
    fn active_language_defaults_follow_locale_and_availability() {
        assert_eq!(
            default_active_language(Some("bn_BD.UTF-8"), &["en", "bn"]),
            "bn"
        );
        assert_eq!(default_active_language(Some("en_US"), &["en", "bn"]), "en");
        assert_eq!(default_active_language(None, &["ru"]), "ru");
        assert_eq!(default_active_language(None, &[]), "");
    }

    #[test]
    fn cycling_languages_needs_two_and_wraps() {
        assert_eq!(next_language("en", &["en"]), None);
        assert_eq!(
            next_language("en", &["en", "ru", "uk"]),
            Some("ru".to_string())
        );
        assert_eq!(
            next_language("uk", &["en", "ru", "uk"]),
            Some("en".to_string())
        );
    }

    #[test]
    fn selected_total_counts_only_known_unique_packs() {
        let selected = vec![
            "bn".to_string(),
            "en-ru-uk".to_string(),
            "bn".to_string(),
            "unknown".to_string(),
        ];
        let (count, bytes) = selected_total(&selected);
        assert_eq!(count, 2);
        assert_eq!(bytes, 35_834_382 + 33_400_935);
        assert_eq!(format_size(bytes), "69.2 MB");
    }

    #[test]
    fn language_names_cover_catalog() {
        for pack in &PACKS {
            for code in pack.languages {
                assert!(language_name(code).is_some(), "missing name for {code}");
            }
        }
        assert_eq!(language_name("bn"), Some("Bengali"));
        assert_eq!(language_name("zz"), None);
    }

    #[test]
    fn urls_are_pinned_to_revision() {
        let url = pack_by_id("bn").unwrap().url();
        assert!(url.starts_with(MODEL_BASE_URL));
        assert!(url.ends_with("/models/bn.tzf.gz"));
        assert!(url.contains("0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239"));
    }
}
