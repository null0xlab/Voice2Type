#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextWord {
    pub text: String,
    pub join: bool,
}

impl TextWord {
    pub fn new(text: impl Into<String>, join: bool) -> Self {
        Self {
            text: text.into(),
            join,
        }
    }
}

pub fn assemble(words: &[TextWord]) -> String {
    let mut out = String::new();
    for (index, word) in words.iter().enumerate() {
        if index > 0 && !word.join {
            out.push(' ');
        }
        out.push_str(&word.text);
    }
    out
}

pub fn assemble_pairs<'a>(words: impl IntoIterator<Item = (&'a str, bool)>) -> String {
    let mut out = String::new();
    for (index, (text, join)) in words.into_iter().enumerate() {
        if index > 0 && !join {
            out.push(' ');
        }
        out.push_str(text);
    }
    out
}

fn is_closing_punctuation(ch: char) -> bool {
    matches!(
        ch,
        '.' | ','
            | ';'
            | ':'
            | '!'
            | '?'
            | ')'
            | ']'
            | '}'
            | '>'
            | '»'
            | '”'
            | '’'
            | '।'
            | '॥'
            | '…'
    )
}

pub fn phrase_separator(previous: &str, next: &str, enabled: bool) -> &'static str {
    if !enabled || previous.is_empty() || next.is_empty() {
        return "";
    }
    if previous.chars().last().is_some_and(char::is_whitespace) {
        return "";
    }
    if next.chars().next().is_some_and(char::is_whitespace) {
        return "";
    }
    if next.chars().next().is_some_and(is_closing_punctuation) {
        return "";
    }
    " "
}

pub fn join_continuous_phrase(previous: &str, next: &str, space_between_phrases: bool) -> String {
    let mut out = String::with_capacity(previous.len() + next.len() + 1);
    out.push_str(previous);
    out.push_str(phrase_separator(previous, next, space_between_phrases));
    out.push_str(next);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_join_without_unicode_normalisation() {
        let words = vec![
            TextWord::new("ক্ষুদ্র", false),
            TextWord::new("জ্ঞান", false),
            TextWord::new("সংস্কৃতি", true),
            TextWord::new("\u{200d}", true),
            TextWord::new("বাংলাদেশ", false),
        ];
        assert_eq!(assemble(&words), "ক্ষুদ্র জ্ঞানসংস্কৃতি\u{200d} বাংলাদেশ");
    }

    #[test]
    fn first_word_ignores_join_flag() {
        let words = vec![TextWord::new("leading", true), TextWord::new("word", false)];
        assert_eq!(assemble(&words), "leading word");
    }

    #[test]
    fn punctuation_and_join_flags_are_verbatim() {
        let words = vec![
            TextWord::new("Hello", false),
            TextWord::new(",", true),
            TextWord::new("world", false),
            TextWord::new("!", true),
        ];
        assert_eq!(assemble(&words), "Hello, world!");
    }

    #[test]
    fn non_bmp_scalars_round_trip() {
        let words = vec![
            TextWord::new("test", false),
            TextWord::new("😀", false),
            TextWord::new("𠀋", false),
        ];
        assert_eq!(assemble(&words), "test 😀 𠀋");
        assert_eq!(assemble(&words).as_bytes(), "test 😀 𠀋".as_bytes());
    }

    #[test]
    fn zwnj_and_zwj_are_preserved() {
        let text = "র\u{200c}্যাব হ\u{200d}্ম";
        let words = vec![TextWord::new(text, false), TextWord::new("ঙ্ক্ষ", false)];
        assert_eq!(assemble(&words), "র\u{200c}্যাব হ\u{200d}্ম ঙ্ক্ষ");
    }

    #[test]
    fn no_trailing_space() {
        let words = vec![TextWord::new("one", false), TextWord::new("off", false)];
        let text = assemble(&words);
        assert!(!text.ends_with(' '));
    }

    #[test]
    fn phrase_separator_adds_one_space_only_when_needed() {
        assert_eq!(phrase_separator("hello", "world", true), " ");
        assert_eq!(phrase_separator("hello ", "world", true), "");
        assert_eq!(phrase_separator("hello", " world", true), "");
        assert_eq!(phrase_separator("hello", ", next", true), "");
        assert_eq!(phrase_separator("hello", "। next", true), "");
        assert_eq!(phrase_separator("hello", ")", true), "");
        assert_eq!(phrase_separator("hello", "world", false), "");
        assert_eq!(phrase_separator("", "world", true), "");
        assert_eq!(phrase_separator("hello", "", true), "");
    }

    #[test]
    fn continuous_join_matches_specification() {
        assert_eq!(
            join_continuous_phrase("প্রথম বাক্য", "দ্বিতীয় বাক্য", true),
            "প্রথম বাক্য দ্বিতীয় বাক্য"
        );
        assert_eq!(
            join_continuous_phrase("প্রথম বাক্য।", "দ্বিতীয় বাক্য", true),
            "প্রথম বাক্য। দ্বিতীয় বাক্য"
        );
        assert_eq!(join_continuous_phrase("one", "two", false), "onetwo");
    }

    #[test]
    fn assembly_accepts_borrowed_engine_words() {
        let words = [("Hello", false), ("world", false), (".", true)];
        assert_eq!(assemble_pairs(words), "Hello world.");
    }
}
