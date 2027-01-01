use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const SLASH: u8 = b'/';
const STAR: u8 = b'*';
const QUOTE: u8 = b'"';
const APOSTROPHE: u8 = b'\'';
const BACKSLASH: u8 = b'\\';
const HASH: u8 = b'#';
const NEWLINE: u8 = b'\n';

const SKIP_DIRS: [&str; 6] = [
    "target",
    "vendor",
    ".git",
    "node_modules",
    "dist",
    "artifacts",
];

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut root: Option<PathBuf> = None;
    let mut command: Option<String> = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "lint-comments" if command.is_none() => command = Some("lint-comments".to_string()),
            "--root" => {
                index += 1;
                let Some(value) = args.get(index) else {
                    eprintln!("missing path after --root");
                    return ExitCode::from(2);
                };
                root = Some(PathBuf::from(value));
            }
            other => {
                eprintln!("unknown argument: {other}");
                return ExitCode::from(2);
            }
        }
        index += 1;
    }
    if command.as_deref() != Some("lint-comments") {
        eprintln!("usage: cargo xtask lint-comments [--root PATH]");
        return ExitCode::from(2);
    }
    let root = root.unwrap_or_else(default_root);
    match run_lint(&root) {
        Ok(report) => {
            for violation in &report.violations {
                println!(
                    "{}:{}:{}: inline comment",
                    violation.path, violation.line, violation.column
                );
            }
            if report.violations.is_empty() {
                println!("comment lint passed: {} Rust files checked", report.files);
                ExitCode::SUCCESS
            } else {
                eprintln!(
                    "comment lint failed: {} inline comments across {} Rust files",
                    report.violations.len(),
                    report.files
                );
                ExitCode::from(1)
            }
        }
        Err(error) => {
            eprintln!("comment lint could not run: {error}");
            ExitCode::from(1)
        }
    }
}

fn default_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

struct Violation {
    path: String,
    line: usize,
    column: usize,
}

struct Report {
    files: usize,
    violations: Vec<Violation>,
}

fn run_lint(root: &Path) -> Result<Report, String> {
    if !root.is_dir() {
        return Err(format!("{} is not a directory", root.display()));
    }
    let mut files = Vec::new();
    collect_files(root, &mut files)?;
    files.sort();
    let mut report = Report {
        files: 0,
        violations: Vec::new(),
    };
    for file in files {
        let bytes = fs::read(&file).map_err(|error| format!("{}: {error}", file.display()))?;
        let text = String::from_utf8(bytes)
            .map_err(|error| format!("{}: invalid UTF-8: {error}", file.display()))?;
        report.files += 1;
        let relative = file
            .strip_prefix(root)
            .unwrap_or(&file)
            .to_string_lossy()
            .replace('\\', "/");
        for found in Lexer::new(&text).find_comments() {
            report.violations.push(Violation {
                path: relative.clone(),
                line: found.line,
                column: found.column,
            });
        }
    }
    Ok(report)
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("{}: {error}", dir.display()))?;
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let file_type = entry
            .file_type()
            .map_err(|error| format!("{}: {error}", path.display()))?;
        if file_type.is_dir() {
            if SKIP_DIRS.contains(&name.as_ref()) {
                continue;
            }
            collect_files(&path, out)?;
        } else if file_type.is_file() && path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
    Ok(())
}

struct FoundComment {
    line: usize,
    column: usize,
}

struct Lexer<'a> {
    text: &'a str,
    bytes: &'a [u8],
    index: usize,
    line: usize,
    line_start: usize,
}

impl<'a> Lexer<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            text,
            bytes: text.as_bytes(),
            index: 0,
            line: 1,
            line_start: 0,
        }
    }

    fn find_comments(mut self) -> Vec<FoundComment> {
        let mut found = Vec::new();
        while self.index < self.bytes.len() {
            let byte = self.bytes[self.index];
            if byte == SLASH {
                if self.peek(1) == Some(SLASH) {
                    found.push(self.position());
                    self.skip_line();
                    continue;
                }
                if self.peek(1) == Some(STAR) {
                    found.push(self.position());
                    self.skip_block_comment();
                    continue;
                }
                self.advance(1);
                continue;
            }
            if byte == QUOTE {
                self.skip_string();
                continue;
            }
            if byte == APOSTROPHE {
                self.skip_apostrophe();
                continue;
            }
            if is_ident_start(byte) {
                self.consume_identifier_or_literal();
                continue;
            }
            if byte == NEWLINE {
                self.newline();
                self.index += 1;
                continue;
            }
            self.advance(1);
        }
        found
    }

    fn position(&self) -> FoundComment {
        FoundComment {
            line: self.line,
            column: self.index - self.line_start + 1,
        }
    }

    fn peek(&self, offset: usize) -> Option<u8> {
        self.bytes.get(self.index + offset).copied()
    }

    fn advance(&mut self, count: usize) {
        self.index = (self.index + count).min(self.bytes.len());
    }

    fn newline(&mut self) {
        self.line += 1;
        self.line_start = self.index + 1;
    }

    fn skip_line(&mut self) {
        while self.index < self.bytes.len() {
            if self.bytes[self.index] == NEWLINE {
                self.newline();
                self.index += 1;
                return;
            }
            self.index += 1;
        }
    }

    fn skip_block_comment(&mut self) {
        let mut depth = 0usize;
        while self.index < self.bytes.len() {
            if self.peek(0) == Some(SLASH) && self.peek(1) == Some(STAR) {
                depth += 1;
                self.index += 2;
                continue;
            }
            if self.peek(0) == Some(STAR) && self.peek(1) == Some(SLASH) {
                depth = depth.saturating_sub(1);
                self.index += 2;
                if depth == 0 {
                    return;
                }
                continue;
            }
            if self.bytes[self.index] == NEWLINE {
                self.newline();
            }
            self.index += 1;
        }
    }

    fn skip_string(&mut self) {
        self.index += 1;
        while self.index < self.bytes.len() {
            match self.bytes[self.index] {
                BACKSLASH => {
                    self.index += 1;
                    if self.index < self.bytes.len() {
                        if self.bytes[self.index] == NEWLINE {
                            self.newline();
                        }
                        self.index += 1;
                    }
                }
                QUOTE => {
                    self.index += 1;
                    return;
                }
                NEWLINE => {
                    self.newline();
                    self.index += 1;
                }
                _ => self.index += 1,
            }
        }
    }

    fn skip_raw_string(&mut self, prefix_len: usize, hashes: usize) {
        self.index += prefix_len + hashes + 1;
        while self.index < self.bytes.len() {
            let byte = self.bytes[self.index];
            if byte == QUOTE {
                let mut matched = true;
                for offset in 1..=hashes {
                    if self.peek(offset) != Some(HASH) {
                        matched = false;
                        break;
                    }
                }
                if matched {
                    self.index += hashes + 1;
                    return;
                }
            }
            if byte == NEWLINE {
                self.newline();
            }
            self.index += 1;
        }
    }

    fn skip_apostrophe(&mut self) {
        if self.is_char_literal() {
            self.skip_char_literal();
        } else {
            self.index += 1;
        }
    }

    fn is_char_literal(&self) -> bool {
        let Some(next) = self.peek(1) else {
            return false;
        };
        if next == BACKSLASH {
            return true;
        }
        let rest = &self.text[self.index + 1..];
        let Some(ch) = rest.chars().next() else {
            return false;
        };
        self.bytes.get(self.index + 1 + ch.len_utf8()) == Some(&APOSTROPHE)
    }

    fn skip_char_literal(&mut self) {
        self.index += 1;
        if self.index >= self.bytes.len() {
            return;
        }
        if self.bytes[self.index] == BACKSLASH {
            self.index += 1;
            if self.index < self.bytes.len() && self.bytes[self.index] == b'u' {
                while self.index < self.bytes.len() && self.bytes[self.index] != b'}' {
                    self.index += 1;
                }
                if self.index < self.bytes.len() {
                    self.index += 1;
                }
            } else if self.index < self.bytes.len() {
                let ch = self.text[self.index..].chars().next();
                self.index += ch.map(char::len_utf8).unwrap_or(1);
            }
        } else {
            let ch = self.text[self.index..].chars().next();
            self.index += ch.map(char::len_utf8).unwrap_or(1);
        }
        if self.peek(0) == Some(APOSTROPHE) {
            self.index += 1;
        }
    }

    fn consume_identifier_or_literal(&mut self) {
        let start = self.index;
        let first = self.bytes[start];
        if first == b'r'
            && let Some(hashes) = self.raw_hashes(start + 1)
        {
            self.skip_raw_string(1, hashes);
            return;
        }
        if (first == b'b' || first == b'c')
            && self.peek(1) == Some(b'r')
            && let Some(hashes) = self.raw_hashes(start + 2)
        {
            self.skip_raw_string(2, hashes);
            return;
        }
        if (first == b'b' || first == b'c') && self.peek(1) == Some(QUOTE) {
            self.index += 1;
            self.skip_string();
            return;
        }
        if first == b'b' && self.peek(1) == Some(APOSTROPHE) {
            self.index += 1;
            self.skip_char_literal();
            return;
        }
        while self.index < self.bytes.len() && is_ident_continue(self.bytes[self.index]) {
            self.index += 1;
        }
    }

    fn raw_hashes(&self, mut cursor: usize) -> Option<usize> {
        let mut hashes = 0usize;
        while self.bytes.get(cursor) == Some(&HASH) {
            hashes += 1;
            cursor += 1;
        }
        if self.bytes.get(cursor) == Some(&QUOTE) {
            Some(hashes)
        } else {
            None
        }
    }
}

fn is_ident_start(byte: u8) -> bool {
    byte == b'_' || byte.is_ascii_alphabetic() || byte >= 0x80
}

fn is_ident_continue(byte: u8) -> bool {
    is_ident_start(byte) || byte.is_ascii_digit()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(source: &str) -> Vec<(usize, usize)> {
        Lexer::new(source)
            .find_comments()
            .into_iter()
            .map(|found| (found.line, found.column))
            .collect()
    }

    #[test]
    fn flags_line_doc_and_block_comments() {
        let source = "fn main() {\n    let x = 1;\n    let y = 2;\n}\n";
        assert!(lines(source).is_empty());
        assert_eq!(lines("fn a() {}\n"), vec![]);
        assert_eq!(lines("let a = 1; // trailing\n"), vec![(1, 12)]);
        assert_eq!(lines("let a = 1;\n/// doc\n"), vec![(2, 1)]);
        assert_eq!(lines("let a = 1;\n//! inner\n"), vec![(2, 1)]);
        assert_eq!(lines("/* block */ let a = 1;\n"), vec![(1, 1)]);
        assert_eq!(
            lines("/* outer /* nested */ still */\nlet a = 1;\n"),
            vec![(1, 1)]
        );
    }

    #[test]
    fn ignores_comment_markers_in_strings_raw_strings_and_chars() {
        let source = concat!(
            "let a = \"// not a comment\";\n",
            "let b = \"/* not a comment */\";\n",
            "let c = r#\"// raw \" still raw\"#;\n",
            "let d = br##\"/* raw bytes */\"##;\n",
            "let e = b\"// bytes\";\n",
            "let f = c\"// cstr\";\n",
            "let g = '\\'';\n",
            "let h = '/';\n",
            "let i = b'/';\n",
            "let j: &'static str = \"// ok\";\n",
            "let k = r\"// raw\";\n",
        );
        assert!(lines(source).is_empty(), "{:?}", lines(source));
    }

    #[test]
    fn finds_comments_after_strings_and_lifetimes() {
        let source = concat!(
            "let a = \"text\"; // one\n",
            "let b = r#\"raw\"#; /* two */\n",
            "fn f<'a>(x: &'a str) {} // three\n",
            "let ch = 'x'; // four\n",
        );
        assert_eq!(lines(source), vec![(1, 17), (2, 19), (3, 25), (4, 15)]);
    }

    #[test]
    fn ignores_unicode_identifiers_and_literals() {
        let source = "let স্টপ = 'অ'; let বাংলা = \"মিশ্র // অক্ষর\";\n";
        assert!(lines(source).is_empty(), "{:?}", lines(source));
        assert_eq!(lines("let স্টপ = 'অ'; // মন্তব্য\n"), vec![(1, 27)]);
    }
}
