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
    pub suggestion: Option<String>,
}

/// Whether the word at `range` is prose: not in backticks, not part of a mention, issue,
/// emoji, path or name, made of letters alone and not a CamelCase name.
#[cfg_attr(not(windows), allow(dead_code))]
fn prose(text: &str, range: &Range<usize>) -> bool {
    let word = &text[range.clone()];
    let before = text[..range.start].chars().next_back();
    let after = text[range.end..].chars().next();
    let code = text[..range.start].matches('`').count() % 2 == 1;
    !code
        && word.chars().all(char::is_alphabetic)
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
            let suggestion = match error.CorrectiveAction() {
                Ok(CORRECTIVE_ACTION_REPLACE) => error.Replacement().ok().and_then(taken),
                Ok(CORRECTIVE_ACTION_GET_SUGGESTIONS) => checker.Suggest(&HSTRING::from(&word)).ok().and_then(|list| {
                    let mut first = [PWSTR::null()];
                    (list.Next(&mut first, None).0 == 0).then(|| taken(first[0])).flatten()
                }),
                _ => None,
            };
            found.push(Misspelling { range, word, suggestion });
        }
    }
    found
}

/// The words in `text` that the system's spell checker does not know.
/// shortcut: only Windows has a checker here; NSSpellChecker on macOS and Hunspell on Linux
/// can answer this when spelling is wanted there.
#[cfg(not(windows))]
pub fn misspelled(_text: &str) -> Vec<Misspelling> {
    Vec::new()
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

    #[cfg(windows)]
    #[test]
    fn windows_knows_a_misspelled_word() {
        let found = misspelled("This is teh message");
        assert_eq!(found.iter().map(|m| m.word.as_str()).collect::<Vec<_>>(), ["teh"]);
        assert_eq!(found[0].range, 8..11);
    }
}
