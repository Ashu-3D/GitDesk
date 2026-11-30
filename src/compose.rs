//! Help with writing a commit message: suggestions for the `:emoji:`, `@mention` or `#issue`
//! being typed, and the words the system's spell checker does not know.

use crate::github;
use std::ops::Range;

/// What suggestions are drawn from, for one github.com repository.
#[derive(Default)]
pub struct Helpers {
    pub slug: String,
    /// GitHub's emoji names, without colons.
    pub emoji: Vec<String>,
    /// Logins of the repository's contributors.
    pub people: Vec<String>,
    /// The repository's issues and pull requests, most recently updated first: number and title.
    pub issues: Vec<(String, String)>,
}

/// Asks GitHub for the suggestions of `slug`. A list GitHub does not give stays empty.
pub fn load(session: &github::Session, slug: &str) -> Helpers {
    Helpers {
        slug: slug.to_owned(),
        emoji: github::emoji(session).unwrap_or_default(),
        people: github::people(session, slug).unwrap_or_default(),
        issues: github::issues(session, slug).unwrap_or_default(),
    }
}

/// The word being typed at `cursor` when it begins with `:`, `@` or `#`: where it begins,
/// the sign, and what follows the sign. The sign counts only at the start of the text or
/// after a space or an opening bracket, so that `a@b.c` and `12:30` are left alone.
pub fn token(text: &str, cursor: usize) -> Option<(usize, char, &str)> {
    let before = text.get(..cursor)?;
    let start = before.rfind(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '-' | '+')))?;
    let sign = before[start..].chars().next()?;
    let free = before[..start]
        .chars()
        .next_back()
        .is_none_or(|c| c.is_whitespace() || "([{\"'".contains(c));
    let query = &before[start + 1..];
    (free && matches!(sign, ':' | '@' | '#') && (sign != ':' || !query.is_empty()))
        .then_some((start, sign, query))
}

/// Up to six suggestions for `query` after `sign`: what the button says, and the text that
/// replaces the word.
pub fn suggest(sign: char, query: &str, helpers: &Helpers) -> Vec<(String, String)> {
    let query = query.to_lowercase();
    // What begins with the query comes before what only contains it.
    let ranked = |names: &[String]| {
        let lower: Vec<_> = names.iter().map(|name| name.to_lowercase()).collect();
        let (starts, contains): (Vec<_>, Vec<_>) = names
            .iter()
            .zip(&lower)
            .filter(|(_, lower)| lower.contains(&query))
            .partition(|(_, lower)| lower.starts_with(&query));
        starts.into_iter().chain(contains).map(|(name, _)| name.clone()).take(6).collect::<Vec<_>>()
    };
    match sign {
        ':' => ranked(&helpers.emoji)
            .into_iter()
            .map(|name| (format!(":{name}:"), format!(":{name}: ")))
            .collect(),
        '@' => ranked(&helpers.people)
            .into_iter()
            .map(|login| (format!("@{login}"), format!("@{login} ")))
            .collect(),
        _ => helpers
            .issues
            .iter()
            .filter(|(number, title)| number.starts_with(&query) || title.to_lowercase().contains(&query))
            .take(6)
            .map(|(number, title)| (format!("#{number} {title}"), format!("#{number} ")))
            .collect(),
    }
}

/// A word the spell checker does not know: where it is, the word, and the checker's first
/// suggestion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Misspelling {
    pub range: Range<usize>,
    pub word: String,
    /// The spell checker's fixes, best first; at most three.
    pub suggestions: Vec<String>,
}

/// Whether the word at `range` is prose: not in backticks, not part of a mention, issue,
/// emoji, path or name, made of letters and apostrophes alone and not a CamelCase name.
fn prose(text: &str, range: &Range<usize>) -> bool {
    let word = &text[range.clone()];
    let before = text[..range.start].chars().next_back();
    let after = text[range.end..].chars().next();
    let code = text[..range.start].matches('`').count() % 2 == 1;
    !code
        && word.chars().all(|c| c.is_alphabetic() || APOSTROPHES.contains(c))
        && !word.chars().skip(1).any(char::is_uppercase)
        && !before.is_some_and(|c| "@#:/_.\\-".contains(c))
        && !after.is_some_and(|c| ":/_\\".contains(c))
}

/// The words in `text` that the system's spell checker, in the user's language, does not know.
#[cfg(windows)]
pub fn misspelled(text: &str) -> Vec<Misspelling> {
    use windows::{
        Win32::{
            Globalization::{
                CORRECTIVE_ACTION_GET_SUGGESTIONS, CORRECTIVE_ACTION_REPLACE, GetUserDefaultLocaleName,
                ISpellCheckerFactory, SpellCheckerFactory,
            },
            System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree},
        },
        core::{HSTRING, PWSTR},
    };
    let taken = |text: PWSTR| unsafe {
        let owned = text.to_string().ok();
        CoTaskMemFree(Some(text.0 as _));
        owned
    };
    let mut found = Vec::new();
    unsafe {
        // The thread may already be in an apartment, which serves as well.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(factory) = CoCreateInstance::<_, ISpellCheckerFactory>(&SpellCheckerFactory, None, CLSCTX_INPROC_SERVER)
        else {
            return found;
        };
        let mut locale = [0u16; 85];
        let length = GetUserDefaultLocaleName(&mut locale).max(1) as usize - 1;
        let mine = HSTRING::from_wide(&locale[..length]);
        let known = factory.IsSupported(&mine).is_ok_and(|known| known.as_bool());
        let language = if known { mine } else { HSTRING::from("en-US") };
        let Ok(checker) = factory.CreateSpellChecker(&language) else {
            return found;
        };
        let Ok(errors) = checker.Check(&HSTRING::from(text)) else {
            return found;
        };
        let wide: Vec<u16> = text.encode_utf16().collect();
        // The checker counts in UTF-16 units, and the text is measured in bytes.
        let bytes = |units: usize| wide.get(..units).map(|prefix| String::from_utf16_lossy(prefix).len());
        loop {
            let mut error = None;
            if errors.Next(&mut error).0 != 0 {
                break;
            }
            let Some(error) = error else {
                break;
            };
            let (Ok(start), Ok(length)) = (error.StartIndex(), error.Length()) else {
                continue;
            };
            let (start, end) = (start as usize, (start + length) as usize);
            let (Some(from), Some(to)) = (bytes(start), bytes(end)) else {
                continue;
            };
            let range = from..to;
            if !text.is_char_boundary(from) || !text.is_char_boundary(to) || !prose(text, &range) {
                continue;
            }
            let word = text[range.clone()].to_owned();
            let suggestions = match error.CorrectiveAction() {
                Ok(CORRECTIVE_ACTION_REPLACE) => error.Replacement().ok().and_then(taken).into_iter().collect(),
                Ok(CORRECTIVE_ACTION_GET_SUGGESTIONS) => {
                    let mut fixes = Vec::new();
                    if let Ok(list) = checker.Suggest(&HSTRING::from(&word)) {
                        let mut next = [PWSTR::null()];
                        while fixes.len() < 3 && list.Next(&mut next, None).0 == 0 {
                            fixes.extend(taken(next[0]));
                        }
                    }
                    fixes
                }
                _ => Vec::new(),
            };
            found.push(Misspelling { range, word, suggestions });
        }
    }
    found
}

const APOSTROPHES: &str = "'’";

/// The words in `text` that the system's spell checker does not know: NSSpellChecker on
/// macOS, and Hunspell or else Aspell on Linux. Without a checker, none.
#[cfg(not(windows))]
pub fn misspelled(text: &str) -> Vec<Misspelling> {
    let words = words(text);
    let mut asked: Vec<&str> = words.iter().map(|range| &text[range.clone()]).collect();
    asked.sort_unstable();
    asked.dedup();
    if asked.is_empty() {
        return Vec::new();
    }
    let unknown = ispell(&check(&asked).unwrap_or_default());
    words
        .into_iter()
        .filter_map(|range| {
            let word = &text[range.clone()];
            let suggestions = unknown.get(word)?.clone();
            Some(Misspelling { range, word: word.to_owned(), suggestions })
        })
        .collect()
}

/// The prose words of `text` longer than a letter, for a checker that is handed words.
#[cfg_attr(windows, allow(dead_code))]
fn words(text: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut start = None;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        // An apostrophe between letters is part of the word, as in "isn't".
        let joined = start.is_some()
            && APOSTROPHES.contains(c)
            && chars.peek().is_some_and(|(_, next)| next.is_alphabetic());
        match (c.is_alphabetic() || joined, start) {
            (true, None) => start = Some(at),
            (false, Some(from)) => {
                found.push(from..at);
                start = None;
            }
            _ => {}
        }
    }
    found.extend(start.map(|from| from..text.len()));
    found.retain(|range| text[range.clone()].chars().nth(1).is_some() && prose(text, range));
    found
}

/// The unknown words in the answer of an ispell-compatible checker in `-a` mode, each with
/// the first three fixes it offers.
#[cfg_attr(windows, allow(dead_code))]
fn ispell(answer: &str) -> std::collections::HashMap<String, Vec<String>> {
    answer
        .lines()
        .filter_map(|line| {
            let (kind, rest) = line.split_once(' ')?;
            let word = rest.split(' ').next()?.to_owned();
            match kind {
                // "& word count offset: fix, fix" or, without fixes, "# word offset".
                "&" | "?" => {
                    let fixes = rest.split_once(": ").map_or("", |(_, fixes)| fixes);
                    Some((word, fixes.split(", ").filter(|fix| !fix.is_empty()).take(3).map(str::to_owned).collect()))
                }
                "#" => Some((word, Vec::new())),
                _ => None,
            }
        })
        .collect()
}

/// Asks macOS's spell checker about `words`, answering as ispell would.
#[cfg(target_os = "macos")]
fn check(words: &[&str]) -> Option<String> {
    const SCRIPT: &str = r#"ObjC.import('AppKit');
function run(argv) {
  var checker = $.NSSpellChecker.sharedSpellChecker;
  return argv.map(function (word) {
    var range = checker.checkSpellingOfStringStartingAt(word, 0);
    if (range.length == 0) return '*';
    var fix = ObjC.unwrap(checker.correctionForWordRangeInStringLanguageInSpellDocumentWithTag(range, word, checker.language, 0));
    return fix ? '& ' + word + ' 1 0: ' + fix : '# ' + word + ' 0';
  }).join('\n');
}"#;
    let mut command = crate::git::process("osascript", &std::env::temp_dir());
    command.args(["-l", "JavaScript", "-e", SCRIPT]).args(words);
    let output = command.output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Asks Hunspell about `words`, in the user's language or else American English, and then
/// Aspell.
#[cfg(all(unix, not(target_os = "macos")))]
fn check(words: &[&str]) -> Option<String> {
    // The caret keeps a word from being read as a command.
    let input: String = words.iter().map(|word| format!("^{word}\n")).collect();
    let checkers: [(&str, &[&str]); 3] = [
        ("hunspell", &["-a", "-i", "utf-8"]),
        ("hunspell", &["-a", "-i", "utf-8", "-d", "en_US"]),
        ("aspell", &["-a", "--encoding=utf-8"]),
    ];
    checkers.into_iter().find_map(|(program, args)| {
        let mut command = crate::git::process(program, &std::env::temp_dir());
        command.args(args);
        crate::git::feed(command, program, &input).ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_word_being_typed_is_found_after_its_sign() {
        assert_eq!(token("Fix :smi", 8), Some((4, ':', "smi")));
        assert_eq!(token("@oct", 4), Some((0, '@', "oct")));
        assert_eq!(token("Closes (#1", 10), Some((8, '#', "1")));
        assert_eq!(token("Thanks @", 8), Some((7, '@', "")));
        // Times, addresses and a bare colon are not suggestions.
        for (text, cursor) in [("at 12:30", 8), ("mail a@b", 8), ("Note:", 5), ("plain words", 11)] {
            assert_eq!(token(text, cursor), None, "{text}");
        }
        // Only what is before the cursor counts.
        assert_eq!(token("@octo cat", 3), Some((0, '@', "oc")));
    }

    #[test]
    fn suggestions_that_begin_with_the_word_come_first() {
        let helpers = Helpers {
            emoji: ["tada", "smile", "smiley_cat", "grinning_smile"].map(String::from).to_vec(),
            people: ["octocat", "hubot"].map(String::from).to_vec(),
            issues: vec![("12".into(), "Export fails".into()), ("31".into(), "Theme".into())],
            ..Helpers::default()
        };
        let labels = |sign, query| suggest(sign, query, &helpers).into_iter().map(|(label, _)| label).collect::<Vec<_>>();
        assert_eq!(labels(':', "smi"), [":smile:", ":smiley_cat:", ":grinning_smile:"]);
        assert_eq!(suggest('@', "OCT", &helpers), [("@octocat".to_owned(), "@octocat ".to_owned())]);
        assert_eq!(labels('#', "exp"), ["#12 Export fails"]);
        assert_eq!(labels('#', "3"), ["#31 Theme"]);
    }

    #[test]
    fn only_prose_is_spell_checked() {
        let text = "Fix teh `confg` for @octocat in src/mian.rs and v2 of GitDesk";
        let at = |word: &str| text.find(word).map(|start| start..start + word.len()).unwrap();
        assert!(prose(text, &at("teh")));
        for word in ["confg", "octocat", "mian", "v2", "GitDesk"] {
            assert!(!prose(text, &at(word)), "{word}");
        }
    }

    #[test]
    fn words_are_handed_to_the_checker_whole() {
        let text = "It isn’t teh `confg`, it's a v2 fix for @octocat";
        let words: Vec<_> = words(text).into_iter().map(|range| &text[range]).collect();
        assert_eq!(words, ["It", "isn’t", "teh", "it's", "fix", "for"]);
        let answer = "@(#) International Ispell Version 3.2.06 (but really Hunspell 1.7.2)\n*\n\n& teh 4 0: the, ten, tea, eh\n\n# xyzzy 0\n\n";
        let unknown = ispell(answer);
        assert_eq!(unknown.len(), 2);
        assert_eq!(unknown["teh"], ["the", "ten", "tea"]);
        assert!(unknown["xyzzy"].is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn windows_knows_a_misspelled_word() {
        let found = misspelled("This is teh message");
        assert_eq!(found.iter().map(|m| m.word.as_str()).collect::<Vec<_>>(), ["teh"]);
        assert_eq!(found[0].range, 8..11);
    }
}
