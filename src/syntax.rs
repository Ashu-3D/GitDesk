//! The parts of a line of code that a diff colours: comments, strings, numbers and keywords.
//!
//! shortcut: each line is read alone, as a diff shows it, so the inside of a comment or a
//! string that began on an earlier line is not coloured. Upgrade to a real grammar if that
//! starts to matter more than the size of one.

use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Token {
    Comment,
    String,
    Number,
    Keyword,
}

/// What a language's lines are made of, as far as a diff needs to know.
pub struct Language {
    /// What starts a comment that runs to the end of the line.
    comment: &'static [&'static str],
    /// What opens and closes a comment inside a line.
    block: Option<(&'static str, &'static str)>,
    /// The characters that open and close a string.
    quotes: &'static str,
    /// Whether a single quote holds one character, as in `'a'`. Alone it is something else,
    /// such as a Rust lifetime.
    chars: bool,
    keywords: &'static [&'static str],
}

const SLASHES: Option<(&str, &str)> = Some(("/*", "*/"));

const RUST: Language = Language {
    comment: &["//"],
    block: SLASHES,
    quotes: "\"",
    chars: true,
    keywords: &[
        "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum",
        "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move",
        "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait",
        "true", "type", "unsafe", "use", "where", "while",
    ],
};
const C: Language = Language {
    comment: &["//"],
    block: SLASHES,
    quotes: "\"",
    chars: true,
    keywords: &[
        "auto", "bool", "break", "case", "catch", "char", "class", "const", "constexpr",
        "continue", "default", "delete", "do", "double", "else", "enum", "extern", "false",
        "float", "for", "if", "inline", "int", "long", "namespace", "new", "nullptr", "private",
        "protected", "public", "return", "short", "signed", "sizeof", "static", "struct",
        "switch", "template", "this", "throw", "true", "try", "typedef", "union", "unsigned",
        "using", "virtual", "void", "volatile", "while",
    ],
};
/// Java and the languages that read like it: Kotlin, C#, Scala, Swift, Dart.
const JAVA: Language = Language {
    comment: &["//"],
    block: SLASHES,
    quotes: "\"",
    chars: true,
    keywords: &[
        "abstract", "as", "async", "await", "boolean", "break", "case", "catch", "class",
        "const", "continue", "default", "do", "else", "enum", "extends", "false", "final",
        "finally", "for", "fun", "func", "if", "implements", "import", "in", "interface",
        "internal", "is", "let", "namespace", "new", "null", "object", "override", "package",
        "private", "protected", "public", "return", "static", "super", "switch", "this", "throw",
        "true", "try", "using", "val", "var", "void", "when", "while",
    ],
};
/// JavaScript, TypeScript and PHP.
const SCRIPT: Language = Language {
    comment: &["//"],
    block: SLASHES,
    quotes: "\"'`",
    chars: false,
    keywords: &[
        "as", "async", "await", "break", "case", "catch", "class", "const", "continue",
        "default", "delete", "do", "else", "enum", "export", "extends", "false", "finally", "for",
        "from", "function", "if", "implements", "import", "in", "instanceof", "interface", "let",
        "new", "null", "of", "private", "protected", "public", "return", "static", "super",
        "switch", "this", "throw", "true", "try", "type", "typeof", "undefined", "var", "void",
        "while", "yield",
    ],
};
const GO: Language = Language {
    comment: &["//"],
    block: SLASHES,
    quotes: "\"`",
    chars: true,
    keywords: &[
        "break", "case", "chan", "const", "continue", "default", "defer", "else", "false",
        "fallthrough", "for", "func", "go", "goto", "if", "import", "interface", "map", "nil",
        "package", "range", "return", "select", "struct", "switch", "true", "type", "var",
    ],
};
const PYTHON: Language = Language {
    comment: &["#"],
    block: None,
    quotes: "\"'",
    chars: false,
    keywords: &[
        "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class",
        "continue", "def", "del", "elif", "else", "except", "finally", "for", "from", "global",
        "if", "import", "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return",
        "try", "while", "with", "yield",
    ],
};
const RUBY: Language = Language {
    comment: &["#"],
    block: None,
    quotes: "\"'",
    chars: false,
    keywords: &[
        "begin", "break", "case", "class", "def", "do", "else", "elsif", "end", "ensure", "false",
        "for", "if", "in", "module", "next", "nil", "not", "or", "and", "require", "rescue",
        "return", "self", "then", "true", "unless", "until", "when", "while", "yield",
    ],
};
/// POSIX shells and PowerShell.
const SHELL: Language = Language {
    comment: &["#"],
    block: None,
    quotes: "\"'",
    chars: false,
    keywords: &[
        "case", "do", "done", "elif", "else", "elseif", "esac", "export", "fi", "for", "foreach",
        "function", "if", "in", "local", "param", "return", "then", "until", "while",
    ],
};
/// Settings files: TOML, YAML, INI and the like.
const SETTINGS: Language = Language {
    comment: &["#"],
    block: None,
    quotes: "\"'",
    chars: false,
    keywords: &["false", "null", "true"],
};
const JSON: Language = Language {
    comment: &["//"],
    block: SLASHES,
    quotes: "\"",
    chars: false,
    keywords: &["false", "null", "true"],
};
const STYLES: Language = Language {
    comment: &[],
    block: SLASHES,
    quotes: "\"'",
    chars: false,
    keywords: &[],
};
const MARKUP: Language = Language {
    comment: &[],
    block: Some(("<!--", "-->")),
    quotes: "\"'",
    chars: false,
    keywords: &[],
};
const SQL: Language = Language {
    comment: &["--"],
    block: SLASHES,
    quotes: "'",
    chars: false,
    keywords: &[],
};
const LUA: Language = Language {
    comment: &["--"],
    block: None,
    quotes: "\"'",
    chars: false,
    keywords: &[
        "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "if", "in",
        "local", "nil", "not", "or", "repeat", "return", "then", "true", "until", "while",
    ],
};

/// The language a file is written in, going by its name. Only the end of `path` is read.
pub fn language(path: &str) -> Option<&'static Language> {
    let name = path.rsplit(['/', '\\']).next()?;
    let extension = name.rsplit_once('.').map_or(name, |(_, extension)| extension);
    Some(match extension.to_ascii_lowercase().as_str() {
        "rs" => &RUST,
        "c" | "h" | "cc" | "cpp" | "cxx" | "hpp" | "hh" | "m" | "mm" => &C,
        "java" | "kt" | "kts" | "cs" | "scala" | "swift" | "dart" => &JAVA,
        "js" | "jsx" | "mjs" | "cjs" | "ts" | "tsx" | "mts" | "cts" | "php" => &SCRIPT,
        "go" => &GO,
        "py" | "pyi" | "pyw" => &PYTHON,
        "rb" | "rake" | "gemspec" => &RUBY,
        "sh" | "bash" | "zsh" | "fish" | "ps1" | "psm1" => &SHELL,
        "toml" | "yaml" | "yml" | "ini" | "cfg" | "conf" | "properties" | "env" | "dockerfile"
        | "makefile" | "mk" | "gitignore" | "gitattributes" => &SETTINGS,
        "json" | "jsonc" | "json5" => &JSON,
        "css" | "scss" | "less" => &STYLES,
        "html" | "htm" | "xml" | "svg" | "vue" | "xaml" | "plist" => &MARKUP,
        "sql" => &SQL,
        "lua" => &LUA,
        _ => return None,
    })
}

/// Where a string that opened just before `at` ends: past its closing quote, or with the line.
fn closing(bytes: &[u8], mut at: usize, quote: u8) -> usize {
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 2,
            byte if byte == quote => return at + 1,
            _ => at += 1,
        }
    }
    bytes.len()
}

/// The coloured parts of one line, in order. Everything between them is plain code.
pub fn tokens(line: &str, language: &Language) -> Vec<(Range<usize>, Token)> {
    let bytes = line.as_bytes();
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(first) = line[at..].chars().next() {
        let rest = &line[at..];
        let start = at;
        // `#` only starts a comment at the start of a word: `$#` and `${#list}` are shell.
        let comment = language.comment.iter().any(|mark| {
            rest.starts_with(mark)
                && (*mark != "#" || at == 0 || bytes[at - 1].is_ascii_whitespace())
        });
        if comment {
            found.push((at..line.len(), Token::Comment));
            break;
        }
        if let Some((open, close)) = language.block
            && rest.starts_with(open)
        {
            at = rest[open.len()..]
                .find(close)
                .map_or(line.len(), |end| at + open.len() + end + close.len());
            found.push((start..at, Token::Comment));
        } else if first.is_ascii() && language.quotes.contains(first) {
            at = closing(bytes, at + 1, first as u8);
            found.push((start..at, Token::String));
        } else if first == '\'' && language.chars {
            // An escape, or one character, and then the closing quote.
            let end = if bytes.get(at + 1) == Some(&b'\\') {
                rest.get(3..)
                    .and_then(|after| after.find('\''))
                    .filter(|end| *end < 8)
                    .map(|end| at + 3 + end + 1)
            } else {
                rest[1..]
                    .chars()
                    .next()
                    .map(|c| at + 1 + c.len_utf8())
                    .filter(|end| bytes.get(*end) == Some(&b'\''))
                    .map(|end| end + 1)
            };
            if let Some(end) = end {
                found.push((start..end, Token::String));
            }
            at = end.unwrap_or(at + 1);
        } else if first.is_ascii_digit() {
            at += 1;
            while at < bytes.len()
                && (bytes[at].is_ascii_alphanumeric()
                    || bytes[at] == b'_'
                    || (bytes[at] == b'.' && bytes.get(at + 1).is_some_and(u8::is_ascii_digit)))
            {
                at += 1;
            }
            found.push((start..at, Token::Number));
        } else if word(first) {
            at += rest.find(|c| !word(c)).unwrap_or(rest.len());
            if language.keywords.contains(&&line[start..at]) {
                found.push((start..at, Token::Keyword));
            }
        } else {
            at += first.len_utf8();
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::{Token, Token::*, language, tokens};

    fn read<'a>(path: &str, line: &'a str) -> Vec<(&'a str, Token)> {
        tokens(line, language(path).expect("a known language"))
            .into_iter()
            .map(|(range, token)| (&line[range], token))
            .collect()
    }

    #[test]
    fn a_line_of_code_is_split_into_its_coloured_parts() {
        assert_eq!(
            read("src/main.rs", r#"let name: &'a str = "a // b"; // 'tis 1"#),
            [("let", Keyword), (r#""a // b""#, String), ("// 'tis 1", Comment)]
        );
        // A character is a string of one; a range is two numbers.
        assert_eq!(
            read("a.rs", r"if x == '\n' || y == 'é' { 0x1f..=1_000 } else { 1.5e3 }"),
            [
                ("if", Keyword),
                (r"'\n'", String),
                ("'é'", String),
                ("0x1f", Number),
                ("1_000", Number),
                ("else", Keyword),
                ("1.5e3", Number)
            ]
        );
        // A keyword inside a longer name is not one, and neither is a number.
        assert_eq!(read("a.rs", "format!(\"é\\\"\", iffy, x2)"), [("\"é\\\"\"", String)]);
        assert_eq!(
            read("tool.py", "x = 'it''s' if y else None # no $#"),
            [
                ("'it'", String),
                ("'s'", String),
                ("if", Keyword),
                ("else", Keyword),
                ("None", Keyword),
                ("# no $#", Comment)
            ]
        );
        assert_eq!(read("run.sh", "echo ${#list[@]} $# # count"), [("# count", Comment)]);
        assert_eq!(
            read("a.css", "a { color: #fff; /* note */ width: 1.5em } /* open"),
            [("/* note */", Comment), ("1.5em", Number), ("/* open", Comment)]
        );
        assert_eq!(
            read("index.html", "<p class=\"a\"><!-- open"),
            [("\"a\"", String), ("<!-- open", Comment)]
        );
        // A string left open ends with the line, even on a trailing backslash.
        assert_eq!(read("a.js", "const s = `open \\"), [("const", Keyword), ("`open \\", String)]);
    }

    #[test]
    fn the_language_comes_from_the_end_of_the_name() {
        assert!(language("README.md").is_none());
        assert!(language("no extension").is_none());
        for known in ["Makefile", "a/b/.gitignore", "diff --git a/x y.RS b/x y.RS", r"C:\x\App.tsx"] {
            assert!(language(known).is_some(), "{known}");
        }
    }
}
