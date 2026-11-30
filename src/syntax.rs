//! The parts of a line of code that a diff colours: comments, strings, numbers, keywords,
//! types, function names and operators.
//! A comment or string left open at the end of a line is carried into the next.

use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Token {
    Comment,
    String,
    Number,
    Keyword,
    Type,
    Function,
    Operator,
}

/// A comment or string that a line leaves open, by what closes it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Open {
    #[default]
    Code,
    Comment(&'static str),
    String(&'static str),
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
    /// What opens and closes a string that may run onto later lines. Any other string ends
    /// with its line.
    long: &'static [(&'static str, &'static str)],
    /// Whether a capitalised name is a type, as in `Vec` or `HashMap`.
    types: bool,
    /// Whether a name just before `(` is a function.
    calls: bool,
    /// The characters operators are made of.
    operators: &'static str,
    keywords: &'static [&'static str],
}

/// Keywords whose next name is a function they define.
const DEFINES: &[&str] = &["def", "defmacro", "defn", "defp", "defun", "fn", "func", "function", "sub"];
/// Keywords whose next name is a type they define.
const TYPES: &[&str] = &["class", "data", "enum", "interface", "newtype", "record", "struct", "trait", "type", "union"];

/// A name that reads as a type: capitalised, and not all capitals like a constant, unless it is
/// one letter, as a type parameter is.
fn is_type(name: &str) -> bool {
    name.starts_with(char::is_uppercase) && (name.len() == 1 || name.contains(char::is_lowercase))
}

const SLASHES: Option<(&str, &str)> = Some(("/*", "*/"));

const RUST: Language = Language {
    comment: &["//"],
    block: SLASHES,
    quotes: "\"",
    chars: true,
    long: &[("r#\"", "\"#"), ("r##\"", "\"##"), ("\"", "\"")],
    types: true,
    calls: true,
    operators: "+-*/%=<>!&|^~?",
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
    long: &[],
    types: true,
    calls: true,
    operators: "+-*/%=<>!&|^~?",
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
    long: &[("\"\"\"", "\"\"\"")],
    types: true,
    calls: true,
    operators: "+-*/%=<>!&|^~?",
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
    long: &[("`", "`")],
    types: true,
    calls: true,
    operators: "+-*/%=<>!&|^~?",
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
    long: &[("`", "`")],
    types: true,
    calls: true,
    operators: "+-*/%=<>!&|^~?",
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
    long: &[("\"\"\"", "\"\"\""), ("'''", "'''")],
    types: true,
    calls: true,
    operators: "+-*/%=<>!&|^~",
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
    long: &[],
    types: true,
    calls: true,
    operators: "+-*/%=<>!&|^~?",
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
    long: &[],
    types: false,
    calls: true,
    operators: "|&<>=!",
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
    long: &[("\"\"\"", "\"\"\""), ("'''", "'''")],
    types: false,
    calls: false,
    operators: "",
    keywords: &["false", "null", "true"],
};
const JSON: Language = Language {
    comment: &["//"],
    block: SLASHES,
    quotes: "\"",
    chars: false,
    long: &[],
    types: false,
    calls: false,
    operators: "",
    keywords: &["false", "null", "true"],
};
const STYLES: Language = Language {
    comment: &[],
    block: SLASHES,
    quotes: "\"'",
    chars: false,
    long: &[],
    types: false,
    calls: true,
    operators: "",
    keywords: &[],
};
const MARKUP: Language = Language {
    comment: &[],
    block: Some(("<!--", "-->")),
    quotes: "\"'",
    chars: false,
    long: &[],
    types: false,
    calls: false,
    operators: "",
    keywords: &[],
};
const SQL: Language = Language {
    comment: &["--"],
    block: SLASHES,
    quotes: "'",
    chars: false,
    long: &[],
    types: false,
    calls: true,
    operators: "=<>+-*/%!|",
    keywords: &[],
};
const LUA: Language = Language {
    comment: &["--"],
    block: Some(("--[[", "]]")),
    quotes: "\"'",
    chars: false,
    long: &[("[[", "]]")],
    types: false,
    calls: true,
    operators: "+-*/%=<>~^",
    keywords: &[
        "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "if", "in",
        "local", "nil", "not", "or", "repeat", "return", "then", "true", "until", "while",
    ],
};

const HASKELL: Language = Language {
    comment: &["--"],
    block: Some(("{-", "-}")),
    quotes: "\"",
    chars: true,
    long: &[],
    types: true,
    calls: false,
    operators: "+-*/=<>!&|^$",
    keywords: &[
        "case", "class", "data", "deriving", "do", "else", "if", "import", "in", "instance",
        "let", "module", "newtype", "of", "then", "type", "where",
    ],
};
const ELIXIR: Language = Language {
    comment: &["#"],
    block: None,
    quotes: "\"'",
    chars: false,
    long: &[("\"\"\"", "\"\"\"")],
    types: true,
    calls: true,
    operators: "+-*/=<>!&|^~",
    keywords: &[
        "alias", "case", "cond", "def", "defmodule", "defp", "defstruct", "do", "else", "end",
        "false", "fn", "if", "import", "nil", "quote", "require", "true", "unless", "use", "when",
        "with",
    ],
};
const ERLANG: Language = Language {
    comment: &["%"],
    block: None,
    quotes: "\"",
    chars: false,
    long: &[],
    types: false,
    calls: true,
    operators: "+-*/=<>!|",
    keywords: &[
        "after", "begin", "case", "catch", "end", "fun", "if", "of", "receive", "try", "when",
    ],
};
const PERL: Language = Language {
    comment: &["#"],
    block: None,
    quotes: "\"'",
    chars: false,
    long: &[],
    types: false,
    calls: true,
    operators: "+-*/=<>!&|^~",
    keywords: &[
        "else", "elsif", "for", "foreach", "if", "last", "local", "my", "next", "our", "package",
        "return", "sub", "unless", "until", "use", "while",
    ],
};
const R: Language = Language {
    comment: &["#"],
    block: None,
    quotes: "\"'",
    chars: false,
    long: &[],
    types: false,
    calls: true,
    operators: "+-*/=<>!&|^~",
    keywords: &[
        "FALSE", "Inf", "NA", "NULL", "TRUE", "break", "else", "for", "function", "if", "in",
        "next", "repeat", "return", "while",
    ],
};
const JULIA: Language = Language {
    comment: &["#"],
    block: Some(("#=", "=#")),
    quotes: "\"",
    chars: true,
    long: &[("\"\"\"", "\"\"\"")],
    types: true,
    calls: true,
    operators: "+-*/%=<>!&|^~",
    keywords: &[
        "begin", "do", "else", "elseif", "end", "false", "for", "function", "if", "import", "let",
        "module", "mutable", "nothing", "return", "struct", "true", "using", "while",
    ],
};
const ZIG: Language = Language {
    comment: &["//"],
    block: None,
    quotes: "\"",
    chars: true,
    long: &[],
    types: true,
    calls: true,
    operators: "+-*/%=<>!&|^~",
    keywords: &[
        "break", "catch", "comptime", "const", "continue", "defer", "else", "enum", "errdefer",
        "false", "fn", "for", "if", "null", "orelse", "pub", "return", "struct", "switch", "true",
        "try", "undefined", "union", "var", "while",
    ],
};
/// Clojure, Common Lisp, Scheme, Racket and Emacs Lisp.
const LISP: Language = Language {
    comment: &[";"],
    block: None,
    quotes: "\"",
    chars: false,
    long: &[],
    types: false,
    calls: false,
    operators: "",
    keywords: &[
        "cond", "def", "define", "defmacro", "defn", "defun", "do", "fn", "if", "lambda", "let",
        "loop", "nil", "ns", "setq", "when",
    ],
};
/// OCaml and F#.
const ML: Language = Language {
    comment: &["//"],
    block: Some(("(*", "*)")),
    quotes: "\"",
    chars: true,
    long: &[],
    types: true,
    calls: false,
    operators: "+-*/=<>!&|^",
    keywords: &[
        "begin", "else", "end", "false", "fun", "function", "if", "in", "let", "match", "module",
        "mutable", "of", "open", "rec", "then", "true", "type", "with",
    ],
};
/// Terraform and the HashiCorp configuration language.
const HCL: Language = Language {
    comment: &["#", "//"],
    block: SLASHES,
    quotes: "\"",
    chars: false,
    long: &[],
    types: false,
    calls: true,
    operators: "=<>!&|?+-*/%",
    keywords: &[
        "data", "false", "locals", "module", "null", "output", "provider", "resource", "terraform",
        "true", "variable",
    ],
};
const ASSEMBLY: Language = Language {
    comment: &[";", "#"],
    block: SLASHES,
    quotes: "\"'",
    chars: false,
    long: &[],
    types: false,
    calls: false,
    operators: "",
    keywords: &[],
};

impl Language {
    /// Whether a comment or string can run from one line onto the next.
    pub fn spans_lines(&self) -> bool {
        self.block.is_some() || !self.long.is_empty()
    }
}

/// The language a file is written in, going by its name. Only the end of `path` is read.
pub fn language(path: &str) -> Option<&'static Language> {
    let name = path.rsplit(['/', '\\']).next()?;
    let extension = name.rsplit_once('.').map_or(name, |(_, extension)| extension);
    Some(match extension.to_ascii_lowercase().as_str() {
        "rs" => &RUST,
        "c" | "h" | "cc" | "cpp" | "cxx" | "hpp" | "hh" | "m" | "mm" | "cu" | "cuh" | "ino"
        | "glsl" | "hlsl" | "vert" | "frag" | "metal" => &C,
        "java" | "kt" | "kts" | "cs" | "scala" | "sc" | "swift" | "dart" | "groovy" | "gradle" => &JAVA,
        "js" | "jsx" | "mjs" | "cjs" | "ts" | "tsx" | "mts" | "cts" | "php" => &SCRIPT,
        "go" => &GO,
        "py" | "pyi" | "pyw" | "pyx" | "gd" => &PYTHON,
        "rb" | "rake" | "gemspec" => &RUBY,
        "sh" | "bash" | "zsh" | "fish" | "ps1" | "psm1" | "psd1" => &SHELL,
        "toml" | "yaml" | "yml" | "ini" | "cfg" | "conf" | "properties" | "env" | "dockerfile"
        | "containerfile" | "makefile" | "mk" | "cmake" | "gitignore" | "gitattributes"
        | "gitmodules" | "editorconfig" | "graphql" | "gql" => &SETTINGS,
        "json" | "jsonc" | "json5" | "jsonl" | "ipynb" => &JSON,
        "css" | "scss" | "sass" | "less" => &STYLES,
        "html" | "htm" | "xhtml" | "xml" | "svg" | "vue" | "svelte" | "astro" | "xaml" | "plist"
        | "csproj" | "fsproj" | "vbproj" | "vcxproj" | "props" | "targets" | "resx" | "xsd"
        | "xsl" => &MARKUP,
        "sql" => &SQL,
        "lua" => &LUA,
        "hs" | "lhs" => &HASKELL,
        "ex" | "exs" => &ELIXIR,
        "erl" | "hrl" => &ERLANG,
        "pl" | "pm" => &PERL,
        "r" => &R,
        "jl" => &JULIA,
        "zig" => &ZIG,
        "clj" | "cljs" | "cljc" | "edn" | "lisp" | "lsp" | "el" | "scm" | "ss" | "rkt" => &LISP,
        "ml" | "mli" | "fs" | "fsi" | "fsx" => &ML,
        "tf" | "tfvars" | "hcl" => &HCL,
        "asm" | "s" | "nasm" => &ASSEMBLY,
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

/// Where a string that may span lines ends: past `close` from `at` on, skipping escapes.
fn long_closing(bytes: &[u8], mut at: usize, close: &str) -> Option<usize> {
    while at < bytes.len() {
        if bytes[at..].starts_with(close.as_bytes()) {
            return Some(at + close.len());
        }
        at += if bytes[at] == b'\\' { 2 } else { 1 };
    }
    None
}

/// The coloured parts of one line, in order. Everything between them is plain code. `open`
/// is what an earlier line left open, and becomes what this one leaves open.
pub fn tokens(line: &str, language: &Language, open: &mut Open) -> Vec<(Range<usize>, Token)> {
    let bytes = line.as_bytes();
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let mut found = Vec::new();
    let mut at = 0;
    let carried = match *open {
        Open::Code => None,
        Open::Comment(close) => Some((line.find(close).map(|end| end + close.len()), Token::Comment)),
        Open::String(close) => Some((long_closing(bytes, 0, close), Token::String)),
    };
    if let Some((end, token)) = carried {
        let Some(end) = end else {
            found.extend((!line.is_empty()).then(|| (0..line.len(), token)));
            return found;
        };
        found.push((0..end, token));
        at = end;
        *open = Open::Code;
    }
    while let Some(first) = line[at..].chars().next() {
        let rest = &line[at..];
        let start = at;
        // Before line comments, since Lua's `--[[` and Julia's `#=` begin with one.
        if let Some((opener, close)) = language.block
            && rest.starts_with(opener)
        {
            at = match rest[opener.len()..].find(close) {
                Some(end) => at + opener.len() + end + close.len(),
                None => {
                    *open = Open::Comment(close);
                    line.len()
                }
            };
            found.push((start..at, Token::Comment));
            continue;
        }
        // `#` only starts a comment at the start of a word: `$#` and `${#list}` are shell.
        let comment = language.comment.iter().any(|mark| {
            rest.starts_with(mark)
                && (*mark != "#" || at == 0 || bytes[at - 1].is_ascii_whitespace())
        });
        if comment {
            found.push((at..line.len(), Token::Comment));
            break;
        }
        if let Some(&(opener, close)) = language.long.iter().find(|(opener, _)| rest.starts_with(opener)) {
            at = long_closing(bytes, at + opener.len(), close).unwrap_or_else(|| {
                *open = Open::String(close);
                line.len()
            });
            found.push((start..at, Token::String));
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
            let name = &line[start..at];
            let next = bytes.get(at).copied();
            // The keyword just before this name, with nothing but spaces between them.
            let after = found
                .last()
                .filter(|(range, token)| *token == Token::Keyword && line[range.end..start].trim().is_empty())
                .map(|(range, _)| &line[range.clone()]);
            let token = if language.keywords.contains(&name) {
                Some(Token::Keyword)
            } else if after.is_some_and(|keyword| DEFINES.contains(&keyword)) && !matches!(next, Some(b'.' | b':')) {
                // Lua's `function M.name` defines `name`, not `M`.
                Some(Token::Function)
            } else if after.is_some_and(|keyword| TYPES.contains(&keyword)) {
                Some(Token::Type)
            } else if language.calls && next == Some(b'(') {
                Some(Token::Function)
            } else if language.types && is_type(name) {
                Some(Token::Type)
            } else {
                None
            };
            found.extend(token.map(|token| (start..at, token)));
        } else if first.is_ascii() && language.operators.contains(first) {
            // A run of operator characters is one operator, up to a comment that starts in it.
            let operator = |at: usize| {
                let rest = &line[at..];
                rest.starts_with(|c: char| c.is_ascii() && language.operators.contains(c))
                    && !language.comment.iter().any(|mark| rest.starts_with(mark))
                    && !language.block.is_some_and(|(opener, _)| rest.starts_with(opener))
            };
            at += 1;
            while operator(at) {
                at += 1;
            }
            found.push((start..at, Token::Operator));
        } else {
            at += first.len_utf8();
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::{Token, Token::*, language, tokens};

    /// Every coloured part of one line.
    fn read_all<'a>(path: &str, line: &'a str) -> Vec<(&'a str, Token)> {
        tokens(line, language(path).expect("a known language"), &mut super::Open::Code)
            .into_iter()
            .map(|(range, token)| (&line[range], token))
            .collect()
    }

    /// Whether a part is a comment, a string, a number or a keyword.
    fn basic(token: &Token) -> bool {
        matches!(token, Comment | String | Number | Keyword)
    }

    /// The comments, strings, numbers and keywords of one line.
    fn read<'a>(path: &str, line: &'a str) -> Vec<(&'a str, Token)> {
        read_all(path, line).into_iter().filter(|(_, token)| basic(token)).collect()
    }

    #[test]
    fn names_and_operators_are_coloured_by_what_they_are() {
        assert_eq!(
            read_all("a.rs", "fn parse<T>(s: &str) -> Vec<T> { Vec::new() }"),
            [
                ("fn", Keyword),
                ("parse", Function),
                ("<", Operator),
                ("T", Type),
                (">", Operator),
                ("&", Operator),
                ("->", Operator),
                ("Vec", Type),
                ("<", Operator),
                ("T", Type),
                (">", Operator),
                ("Vec", Type),
                ("new", Function)
            ]
        );
        // A name defined as a class is a type even before `(`; a constant is not a type.
        assert_eq!(
            read_all("a.py", "class Point(Base): MAX = 2 ** 8"),
            [("class", Keyword), ("Point", Type), ("Base", Type), ("=", Operator), ("2", Number), ("**", Operator), ("8", Number)]
        );
        // Go and C# capitalise functions too.
        assert_eq!(read_all("a.go", "fmt.Println(x != nil)"), [("Println", Function), ("!=", Operator), ("nil", Keyword)]);
        // An operator stops where a comment starts.
        assert_eq!(read_all("a.c", "a =/* c */ b;"), [("=", Operator), ("/* c */", Comment)]);
        // In shell a dash starts a flag, and a capitalised word is a word.
        assert_eq!(
            read_all("run.sh", "deploy() { ls -la | grep Done > out; }"),
            [("deploy", Function), ("|", Operator), (">", Operator)]
        );
        assert_eq!(read_all("a.lua", "function M.run(x)"), [("function", Keyword), ("run", Function)]);
        // In Erlang a capitalised name is a variable.
        assert_eq!(read_all("a.erl", "X = foo(Y)"), [("=", Operator), ("foo", Function)]);
        assert_eq!(read_all("a.css", "a { color: rgb(0 0 0) }"), [("rgb", Function), ("0", Number), ("0", Number), ("0", Number)]);
    }

    /// Each line of `text` with its coloured parts, carrying what one line leaves open.
    fn read_lines<'a>(path: &str, text: &'a str) -> Vec<Vec<(&'a str, Token)>> {
        let mut open = super::Open::Code;
        text.lines()
            .map(|line| {
                tokens(line, language(path).unwrap(), &mut open)
                    .into_iter()
                    .map(|(range, token)| (&line[range], token))
                    .filter(|(_, token)| basic(token))
                    .collect()
            })
            .collect()
    }

    #[test]
    fn a_comment_or_string_carries_on_to_the_lines_after_it() {
        assert_eq!(
            read_lines("a.c", "int a; /* one\ntwo\nthree */ int b;"),
            [
                vec![("int", Keyword), ("/* one", Comment)],
                vec![("two", Comment)],
                vec![("three */", Comment), ("int", Keyword)]
            ]
        );
        assert_eq!(
            read_lines("a.py", "def f():\n    \"\"\"Say \"hi\".\n\n    if not\"\"\"\n    return 1"),
            [
                vec![("def", Keyword)],
                vec![("\"\"\"Say \"hi\".", String)],
                vec![],
                vec![("    if not\"\"\"", String)],
                vec![("return", Keyword), ("1", Number)]
            ]
        );
        assert_eq!(
            read_lines("a.rs", "let s = \"one\n\\\"two\\\" for\"; if\nlet r = r#\"a \"b\"#; if"),
            [
                vec![("let", Keyword), ("\"one", String)],
                vec![("\\\"two\\\" for\"", String), ("if", Keyword)],
                vec![("let", Keyword), ("r#\"a \"b\"#", String), ("if", Keyword)]
            ]
        );
        assert_eq!(
            read_lines("a.lua", "--[[ note\nend ]] local x"),
            [vec![("--[[ note", Comment)], vec![("end ]]", Comment), ("local", Keyword)]]
        );
        // A string that cannot span lines still ends with its line.
        assert_eq!(read_lines("a.c", "s = \"open\nint"), [vec![("\"open", String)], vec![("int", Keyword)]]);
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
        assert_eq!(
            read("Main.hs", "main = do {- note -} putStrLn \"hi\" -- done"),
            [("do", Keyword), ("{- note -}", Comment), ("\"hi\"", String), ("-- done", Comment)]
        );
        assert_eq!(
            read("core.clj", "(defn add [a b] (+ a 1)) ; sum"),
            [("defn", Keyword), ("1", Number), ("; sum", Comment)]
        );
        assert_eq!(
            read("main.tf", "resource \"x\" { count = 2 } # note"),
            [("resource", Keyword), ("\"x\"", String), ("2", Number), ("# note", Comment)]
        );
        // A string left open ends with the line, even on a trailing backslash.
        assert_eq!(read("a.js", "const s = `open \\"), [("const", Keyword), ("`open \\", String)]);
    }

    #[test]
    fn the_language_comes_from_the_end_of_the_name() {
        assert!(language("README.md").is_none());
        assert!(language("no extension").is_none());
        for known in ["Makefile", "a/b/.gitignore", "diff --git a/x y.RS b/x y.RS", r"C:\x\App.tsx", "lib/a.ex", "x.zig"] {
            assert!(language(known).is_some(), "{known}");
        }
    }
}
