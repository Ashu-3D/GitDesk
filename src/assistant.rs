//! Claude, asked for two things: a commit message for the staged changes, and a way to
//! resolve a conflicted file.
//!
//! Nothing is sent until one of the two is asked for, and then only the text it needs. The
//! API key is kept by Git's credential helper, as the GitHub sign-in is, so GitDesk never
//! writes it to disk. Requests go to the Anthropic API through curl.

use crate::git::{self, Result};
use crate::github::{credential_for, field, quoted};
use serde_json::{Value, json};
use std::path::Path;

const HOST: &str = "api.anthropic.com";
const MODEL: &str = "claude-opus-5-5";
/// Lets the API answer with another model when this one declines a request.
const FALLBACK: &str = "server-side-fallback-2026-07-01";
/// More of a diff than this is cut short, and a larger file is not sent at all.
const SENT_BYTES: usize = 200_000;

pub const NO_KEY: &str = "Add an Anthropic API key in Settings, under Integrations, to use this.";
const UNREADABLE: &str = "Claude sent an answer GitDesk could not read.";

/// The saved API key, if there is one. Never opens a window.
pub fn key(directory: &Path) -> Option<String> {
    let reply = credential_for(HOST, directory, "fill", &[], false).ok()?;
    field(&reply, "password").map(str::to_owned)
}

/// Checks the key with Anthropic, then hands it to Git's credential helper to keep.
pub fn save_key(directory: &Path, key: &str) -> Result<()> {
    if key.is_empty() || key.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("Paste the key on its own, without spaces or line breaks.".into());
    }
    // Asking about the model costs nothing, and shows that this key may use it.
    send(key, &format!("/v1/models/{MODEL}"), None, false, 30)?;
    let fields = [("username", "gitdesk"), ("password", key)];
    credential_for(HOST, directory, "approve", &fields, false)?;
    // Git accepts a credential even when no helper is set up to keep it.
    if self::key(directory).as_deref() != Some(key) {
        return Err("Git has no credential helper to keep the key, so it would be lost when GitDesk closes. Install Git Credential Manager, then try again.".into());
    }
    Ok(())
}

/// Removes the key from Git's credential helper.
pub fn forget_key(directory: &Path) -> Result<()> {
    credential_for(HOST, directory, "reject", &[("username", "gitdesk")], false).map(|_| ())
}

/// What curl reads on its standard input for one request. The key travels here, so it never
/// appears in a command line that other programs on this computer can read.
fn config(key: &str, path: &str, body: Option<&Path>, fallback: bool) -> String {
    let mut config = format!(
        "url = \"https://{HOST}{}\"\nuser-agent = \"GitDesk\"\nheader = \"x-api-key: {}\"\nheader = \"anthropic-version: 2026-10-21\"\n",
        quoted(path),
        quoted(key),
    );
    if fallback {
        config.push_str(&format!("header = \"anthropic-beta: {FALLBACK}\"\n"));
    }
    if let Some(body) = body {
        config.push_str(&format!(
            "header = \"content-type: application/json\"\ndata-binary = \"@{}\"\n",
            quoted(&body.to_string_lossy())
        ));
    }
    config
}

/// Why the API turned a request down, in words for the person at the keyboard.
fn refusal(kind: &str, message: &str) -> String {
    match kind {
        "authentication_error" => {
            "Anthropic did not accept the API key. Replace it in Settings, under Integrations.".into()
        }
        "permission_error" | "not_found_error" => {
            format!("This API key cannot use {MODEL}. {message}")
        }
        "billing_error" => format!("Anthropic reports a billing problem for this key. {message}"),
        "request_too_large" => "That is too much text to send in one request.".into(),
        "rate_limit_error" => {
            "Anthropic is limiting requests for this key. Try again in a moment.".into()
        }
        "api_error" | "overloaded_error" => {
            "Anthropic is busy right now. Try again in a moment.".into()
        }
        _ => format!("Anthropic did not accept the request. {message}"),
    }
}

/// Sends one request to the Anthropic API and returns the JSON it answers with.
fn send(key: &str, path: &str, body: Option<&Value>, fallback: bool, seconds: u32) -> Result<Value> {
    // The body goes by file: it can be longer than one line of what curl reads may be.
    let file = std::env::temp_dir().join(format!("gitdesk-claude-{}.json", std::process::id()));
    if let Some(body) = body {
        std::fs::write(&file, body.to_string()).map_err(|error| error.to_string())?;
    }
    let mut command = git::process("curl", &std::env::temp_dir());
    // No `--fail`: the API explains an error in the body it sends with it.
    command.args(["--silent", "--show-error", "--proto", "=https", "--max-time"]);
    command.args([&seconds.to_string(), "--config", "-"]);
    let reply = git::feed(command, "curl", &config(key, path, body.map(|_| file.as_path()), fallback));
    let _ = std::fs::remove_file(&file);
    let reply = reply.map_err(|error| {
        if error.starts_with("Could not start curl.") {
            "curl is unavailable. Install curl to use Claude from GitDesk.".into()
        } else if error.contains("(28)") {
            "Claude took too long to answer. Try again.".into()
        } else {
            format!("Could not reach Anthropic. {error}")
        }
    })?;
    let reply: Value = serde_json::from_str(&reply).map_err(|_| UNREADABLE)?;
    if reply["type"] == "error" {
        let error = &reply["error"];
        return Err(refusal(
            error["type"].as_str().unwrap_or_default(),
            error["message"].as_str().unwrap_or_default(),
        ));
    }
    Ok(reply)
}

/// The JSON object a reply was told to hold, or why it holds none.
fn answer(reply: &Value) -> Result<Value> {
    match reply["stop_reason"].as_str() {
        Some("refusal") => return Err("Claude declined to answer this one.".into()),
        Some("max_tokens") => {
            return Err("Claude's answer was too long to finish. Try with less text.".into());
        }
        _ => {}
    }
    // Blocks of other kinds, such as the model's thinking, come before the answer.
    let text = reply["content"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|block| block["type"] == "text")
        .and_then(|block| block["text"].as_str())
        .ok_or(UNREADABLE)?;
    serde_json::from_str(text).map_err(|_| UNREADABLE.to_owned())
}

/// Asks Claude one question and returns the JSON object it answers with, shaped by `schema`.
fn ask(key: &str, system: &str, question: String, effort: &str, schema: Value) -> Result<Value> {
    let mut body = json!({
        "model": MODEL,
        "max_tokens": 16000,
        "system": system,
        "messages": [{"role": "user", "content": question}],
        "output_config": {
            "effort": effort,
            "format": {"type": "json_schema", "schema": schema},
        },
        "fallbacks": "default",
    });
    let reply = match send(key, "/v1/messages", Some(&body), true, 180) {
        // An account that has no fallback to offer gets the same request without one.
        Err(error) if error.contains("anthropic-beta") || error.contains("fallbacks") => {
            body.as_object_mut().expect("the body is an object").remove("fallbacks");
            send(key, "/v1/messages", Some(&body), false, 180)?
        }
        reply => reply?,
    };
    answer(&reply)
}

/// A commit message for the composer.
#[derive(Debug, PartialEq, Eq)]
pub struct Message {
    pub summary: String,
    pub description: String,
    /// Whether the changes were too long to send whole, so only their start was read.
    pub shortened: bool,
}

const MESSAGE_SYSTEM: &str = "You write the commit message for changes staged in a Git repository. The person committing reads your message in a Git client and can edit it before the commit is made.

Give a summary and a description. The summary is one line of at most 72 characters that says what the commit does, written the way this repository's recent subjects are written: their mood, their capitalisation and any prefix they share. The description is plain text wrapped at 72 characters that says what changed and why in a few lines at most. Leave the description empty when the summary already says everything. Describe only what the diff shows.";

/// Asks Claude for a commit message that fits what is staged.
pub fn commit_message(root: &Path) -> Result<Message> {
    let key = key(root).ok_or(NO_KEY)?;
    let staged = ["diff", "--cached", "--no-ext-diff", "--no-textconv", "--no-color"];
    let mut diff = git::git(root, &staged)?;
    if diff.trim().is_empty() {
        return Err("Stage the changes the message should describe.".into());
    }
    let files = git::git(root, &["diff", "--cached", "--stat", "--no-color"])?;
    // A repository with no commits yet has no subjects to match.
    let subjects = git::git(root, &["log", "-n", "10", "--format=%s"]).unwrap_or_default();
    let shortened = diff.len() > SENT_BYTES;
    if shortened {
        let mut end = SENT_BYTES;
        while !diff.is_char_boundary(end) {
            end -= 1;
        }
        diff.truncate(diff[..end].rfind('\n').map_or(end, |line| line + 1));
    }
    let note = if shortened {
        "The diff below is cut short because it is long. The list of files above is complete.\n\n"
    } else {
        ""
    };
    let question = format!(
        "Recent commit subjects in this repository, newest first:\n<subjects>\n{subjects}</subjects>\n\nFiles changed:\n<files>\n{files}</files>\n\n{note}The staged changes:\n<diff>\n{diff}</diff>"
    );
    let schema = json!({
        "type": "object",
        "properties": {"summary": {"type": "string"}, "description": {"type": "string"}},
        "required": ["summary", "description"],
        "additionalProperties": false,
    });
    let reply = ask(&key, MESSAGE_SYSTEM, question, "low", schema)?;
    let line = |name: &str| reply[name].as_str().unwrap_or_default().trim().to_owned();
    let summary = line("summary").lines().next().unwrap_or_default().to_owned();
    if summary.is_empty() {
        return Err(UNREADABLE.into());
    }
    Ok(Message {
        summary,
        description: line("description"),
        shortened,
    })
}

/// A way to resolve every conflict in one file.
pub struct Suggestion {
    /// The file as it was read, to tell whether it has changed since.
    pub original: String,
    /// The file with each conflict replaced.
    pub resolved: String,
    /// Claude's own words on what it chose.
    pub explanation: String,
}

const RESOLVE_SYSTEM: &str = "You resolve merge conflicts in one file of a Git repository. The file is given as it stands on disk, with Git's conflict markers: the lines between `<<<<<<<` and `=======` are the current branch's side, the lines between `=======` and `>>>>>>>` are the incoming side, and a `|||||||` section, when there is one, is what both sides started from.

For each conflict, in the order they appear, give the text that replaces everything from its `<<<<<<<` line through its `>>>>>>>` line: the lines that belong in the finished file, with no markers, indented as the file is. Combine what both sides intended where they can be combined. Where they cannot, take the choice the rest of the file supports.

Then explain in one or two plain sentences what you chose. The person who reviews the file reads that before accepting it, so say so when a conflict needs a decision only they can make.";

/// The file with each conflict replaced by its resolution, in order. Nothing when there is
/// not exactly one resolution for each conflict.
fn resolve(text: &str, resolutions: &[&str]) -> Option<String> {
    let mut resolved = String::with_capacity(text.len());
    let mut next = resolutions.iter();
    let mut open = false;
    for line in text.split_inclusive('\n') {
        match git::conflict_marker(line.trim_end_matches('\n')) {
            Some('<') if !open => open = true,
            Some('>') if open => {
                open = false;
                // The answer takes the line endings of the file it goes into.
                let ending = if line.ends_with("\r\n") { "\r\n" } else { "\n" };
                for line in next.next()?.lines() {
                    resolved.push_str(line);
                    resolved.push_str(ending);
                }
            }
            _ if open => {}
            _ => resolved.push_str(line),
        }
    }
    (!open && next.next().is_none()).then_some(resolved)
}

/// Asks Claude how to resolve the conflicts in one file. Nothing on disk is changed.
pub fn resolution(root: &Path, path: &str) -> Result<Suggestion> {
    let key = key(root).ok_or(NO_KEY)?;
    let original = std::fs::read_to_string(root.join(path))
        .map_err(|_| "This file cannot be read as UTF-8 text.")?;
    if !original.lines().any(|line| git::conflict_marker(line) == Some('<')) {
        return Err("This file has no conflict markers left.".into());
    }
    if original.len() > SENT_BYTES {
        return Err("This file is too large to send to Claude whole.".into());
    }
    let schema = json!({
        "type": "object",
        "properties": {
            "resolutions": {"type": "array", "items": {"type": "string"}},
            "explanation": {"type": "string"},
        },
        "required": ["resolutions", "explanation"],
        "additionalProperties": false,
    });
    let question = format!("The file is {path}.\n\n<file>\n{original}</file>");
    let reply = ask(&key, RESOLVE_SYSTEM, question, "medium", schema)?;
    let resolutions: Vec<&str> = reply["resolutions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let resolved = resolve(&original, &resolutions)
        .ok_or("Claude's answer did not match the conflicts in this file. Ask again.")?;
    Ok(Suggestion {
        resolved,
        explanation: reply["explanation"].as_str().unwrap_or_default().trim().to_owned(),
        original,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_and_the_body_stay_inside_their_quotes() {
        let config = config("sk\"x\\", "/v1/messages", Some(Path::new(r"C:\tmp\b.json")), true);
        assert!(config.contains("header = \"x-api-key: sk\\\"x\\\\\"\n"), "{config}");
        assert!(config.contains("data-binary = \"@C:\\\\tmp\\\\b.json\"\n"), "{config}");
        assert!(config.contains("header = \"anthropic-beta: server-side-fallback-2026-07-01\"\n"));
        // A question about a model has no body, and nothing to fall back from.
        let config = super::config("sk", "/v1/models/x", None, false);
        assert!(!config.contains("anthropic-beta") && !config.contains("data-binary"), "{config}");
        assert!(config.starts_with("url = \"https://api.anthropic.com/v1/models/x\"\n"));
    }

    #[test]
    fn the_answer_is_the_json_in_the_text_block() {
        let reply = json!({
            "stop_reason": "end_turn",
            "content": [
                {"type": "thinking", "thinking": ""},
                {"type": "text", "text": "{\"summary\": \"Fix the widget\", \"description\": \"\"}"},
            ],
        });
        assert_eq!(answer(&reply).unwrap()["summary"], "Fix the widget");
        let declined = json!({"stop_reason": "refusal", "content": []});
        assert!(answer(&declined).unwrap_err().contains("declined"));
        let cut = json!({"stop_reason": "max_tokens", "content": [{"type": "text", "text": "{\"sum"}]});
        assert!(answer(&cut).unwrap_err().contains("too long"));
        assert_eq!(answer(&json!({"content": []})), Err(UNREADABLE.to_owned()));
        assert!(refusal("authentication_error", "invalid x-api-key").contains("Settings"));
        // The retry without a fallback looks for the header's name in this.
        assert!(refusal("invalid_request_error", "Unexpected value(s) for the `anthropic-beta` header.")
            .contains("anthropic-beta"));
    }

    #[test]
    fn each_conflict_is_replaced_by_its_resolution() {
        let file = "one\r\n<<<<<<< HEAD\r\nours\r\n||||||| base\r\nold\r\n=======\r\ntheirs\r\n>>>>>>> topic\r\ntwo\n<<<<<<< HEAD\na\n=======\nb\n>>>>>>> topic\nend\n";
        assert_eq!(
            resolve(file, &["ours\ntheirs", ""]).as_deref(),
            Some("one\r\nours\r\ntheirs\r\ntwo\nend\n")
        );
        // One answer too few or too many is no answer.
        assert_eq!(resolve(file, &["x"]), None);
        assert_eq!(resolve(file, &["x", "y", "z"]), None);
        // A conflict that never closes is not half replaced.
        assert_eq!(resolve("<<<<<<< HEAD\nours\n", &["x"]), None);
    }
}
