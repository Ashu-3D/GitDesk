//! GitHub.com without GitHub CLI.
//!
//! The sign-in is the credential Git itself uses for github.com. Git's credential helper
//! keeps it, so GitDesk never writes a token to disk, and fetch, pull and push use the same
//! account. Requests go to the GitHub REST API through curl.

use crate::git::{self, Result};
use serde_json::{Value, json};
use std::path::Path;

const HOST: &str = "github.com";
const API: &str = "https://api.github.com";

pub const SIGNED_OUT: &str = "Sign in to GitHub to use this.";
const NO_HELPER: &str = if cfg!(target_os = "macos") {
    // macOS's own helper, osxkeychain, keeps a sign-in but cannot make one.
    "Git's credential helper on this Mac, the keychain, cannot sign in to GitHub by itself. Install Git Credential Manager with `brew install --cask git-credential-manager`, or run `gh auth login` in Terminal, then sign in again. Or sign in with a token."
} else {
    "Git has no credential helper that can sign in to GitHub on this computer. Install Git Credential Manager, or sign in with a token."
};

/// Where a sign-in is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Git's credential helper. GitDesk can sign in to it and out of it.
    Git,
    /// GitHub CLI, used when Git has nothing saved.
    Cli,
}

/// A GitHub sign-in. The token is private to this module and is never logged or stored.
#[derive(Clone)]
pub struct Session {
    token: String,
    pub source: Source,
}

/// Login and display name of the signed-in account.
pub type Profile = (String, String);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PullRequest {
    pub number: String,
    pub title: String,
    pub head: String,
    pub base: String,
    /// The commit its checks ran on.
    pub sha: String,
    /// Whether the head branch lives in this repository rather than in a fork.
    pub same_repository: bool,
    /// The login of the account that opened it.
    pub author: String,
}

/// Runs `git credential <action>` for github.com and returns what Git answers.
fn credential(
    directory: &Path,
    action: &str,
    fields: &[(&str, &str)],
    interactive: bool,
) -> Result<String> {
    credential_for(HOST, directory, action, fields, interactive)
}

/// Runs `git credential <action>` for a secret kept under `host`.
pub fn credential_for(
    host: &str,
    directory: &Path,
    action: &str,
    fields: &[(&str, &str)],
    interactive: bool,
) -> Result<String> {
    let mut command = git::process("git", directory);
    command
        .args(["credential", action])
        // Only a credential helper may answer. A terminal or askpass prompt would ask for a
        // password, which is not a GitHub sign-in.
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_ASKPASS", "")
        .env("SSH_ASKPASS", "");
    if !interactive {
        // Git Credential Manager then answers from what it has saved and opens no window.
        command.env("GCM_INTERACTIVE", "never");
    }
    let mut input = format!("protocol=https\nhost={host}\n");
    for (key, value) in fields {
        input.push_str(&format!("{key}={value}\n"));
    }
    input.push('\n');
    git::feed(command, "git", &input)
}

pub fn field<'a>(reply: &'a str, key: &str) -> Option<&'a str> {
    reply
        .lines()
        .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
        .filter(|value| !value.is_empty())
}

/// The saved sign-in, if there is one. Never opens a window.
pub fn session(directory: &Path) -> Option<Session> {
    if let Some(token) = credential(directory, "fill", &[], false)
        .ok()
        .as_deref()
        .and_then(|reply| field(reply, "password"))
    {
        return Some(Session {
            token: token.to_owned(),
            source: Source::Git,
        });
    }
    cli_session(directory)
}

/// GitHub CLI's sign-in, when it has one.
fn cli_session(directory: &Path) -> Option<Session> {
    let token = git::run("gh", directory, &["auth", "token", "--hostname", HOST]).ok()?;
    let token = token.trim();
    (!token.is_empty()).then(|| Session {
        token: token.to_owned(),
        source: Source::Cli,
    })
}

/// Signs in through Git's credential helper. A helper that can sign in, such as Git
/// Credential Manager, opens its own browser window. The credential it returns is checked
/// with GitHub and then confirmed to Git, which is what makes the helper keep it.
pub fn sign_in(directory: &Path) -> Result<(Session, Profile)> {
    let reply = match credential(directory, "fill", &[], true) {
        Ok(reply) => reply,
        Err(error) if error.contains("terminal prompts disabled") => return cli_or_no_helper(directory),
        Err(error) => return Err(format!("The sign-in did not finish. {error}")),
    };
    let Some(token) = field(&reply, "password") else {
        return cli_or_no_helper(directory);
    };
    let session = Session {
        token: token.to_owned(),
        source: Source::Git,
    };
    let username = field(&reply, "username").unwrap_or_default();
    match profile(&session) {
        Ok(profile) => {
            credential(
                directory,
                "approve",
                &[("username", &profile.0), ("password", token)],
                false,
            )?;
            Ok((session, profile))
        }
        Err(error) if error == EXPIRED => {
            // A saved credential that GitHub no longer accepts is removed, so the next
            // attempt opens the sign-in window instead of returning it again.
            let _ = credential(
                directory,
                "reject",
                &[("username", username), ("password", token)],
                false,
            );
            Err("The saved GitHub sign-in no longer works and was removed. Sign in again.".into())
        }
        Err(error) => Err(error),
    }
}

/// When Git's helper cannot sign in, as macOS's keychain cannot, GitHub CLI's sign-in is used
/// if it has one.
fn cli_or_no_helper(directory: &Path) -> Result<(Session, Profile)> {
    let session = cli_session(directory).ok_or(NO_HELPER)?;
    let profile = profile(&session)?;
    Ok((session, profile))
}

/// Signs in with a personal access token, kept by Git's credential helper from then on.
pub fn sign_in_with_token(directory: &Path, token: &str) -> Result<(Session, Profile)> {
    if token.is_empty() || token.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("Paste the token on its own, without spaces or line breaks.".into());
    }
    let session = Session {
        token: token.to_owned(),
        source: Source::Git,
    };
    let profile = profile(&session).map_err(|error| {
        if error == EXPIRED {
            "GitHub did not accept that token. Check that it has not expired.".to_owned()
        } else {
            error
        }
    })?;
    credential(
        directory,
        "approve",
        &[("username", &profile.0), ("password", token)],
        false,
    )?;
    // Git accepts a credential even when no helper is set up to keep it.
    let kept = credential(directory, "fill", &[], false)
        .ok()
        .is_some_and(|reply| field(&reply, "password") == Some(token));
    if !kept {
        return Err("Git has no credential helper to keep the token, so the sign-in would be lost when GitDesk closes. Install Git Credential Manager, then try again.".into());
    }
    Ok((session, profile))
}

/// Removes the github.com credential from Git's credential helper. `login` names the
/// account when it is known, for a helper that keeps more than one.
pub fn sign_out(directory: &Path, login: &str) -> Result<()> {
    let account = [("username", login)];
    let fields = if login.is_empty() { &[][..] } else { &account[..] };
    credential(directory, "reject", fields, false).map(|_| ())
}

const EXPIRED: &str = "GitHub did not accept the saved sign-in. Sign in again from Settings.";

fn failure(error: &str) -> String {
    let status = |code: &str| error.contains(&format!("error: {code}"));
    if error.starts_with("Could not start curl.") {
        "curl is unavailable. Install curl to use GitHub from GitDesk.".into()
    } else if status("401") {
        EXPIRED.into()
    } else if status("403") {
        "GitHub refused the request. The signed-in account may not have access to this repository, or the hourly request limit was reached.".into()
    } else if status("404") {
        "GitHub could not find this for the signed-in account.".into()
    } else if status("422") {
        "GitHub could not accept the request. The name may already be taken.".into()
    } else {
        format!("Could not reach GitHub. {error}")
    }
}

/// A value inside double quotes in a curl config file.
pub fn quoted(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

/// What curl reads on its standard input for one request. The token travels here, so it
/// never appears in a command line that other programs on this computer can read.
fn curl_config(token: Option<&str>, method: &str, path: &str, body: Option<&Value>) -> String {
    let mut config = format!(
        "url = \"{API}{}\"\nrequest = \"{method}\"\nuser-agent = \"GitDesk\"\nheader = \"Accept: application/vnd.github+json\"\nheader = \"X-GitHub-Api-Version: 2022-11-28\"\n",
        quoted(path),
    );
    if let Some(token) = token {
        config.push_str(&format!("header = \"Authorization: Bearer {}\"\n", quoted(token)));
    }
    if let Some(body) = body {
        config.push_str(&format!(
            "header = \"Content-Type: application/json\"\ndata = \"{}\"\n",
            quoted(&body.to_string())
        ));
    }
    config
}

/// Sends one request to the GitHub API and returns the JSON it answers with.
fn request(session: &Session, method: &str, path: &str, body: Option<&Value>) -> Result<Value> {
    send(Some(&session.token), method, path, body)
}

/// Sends one request, signed in with `token` when there is one.
fn send(token: Option<&str>, method: &str, path: &str, body: Option<&Value>) -> Result<Value> {
    let mut command = git::process("curl", &std::env::temp_dir());
    command.args([
        "--fail",
        "--silent",
        "--show-error",
        "--proto",
        "=https",
        "--max-time",
        "30",
        "--config",
        "-",
    ]);
    let text = git::feed(
        command,
        "curl",
        &curl_config(token, method, path, body),
    )
    .map_err(|error| failure(&error))?;
    if text.trim().is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(&text)
        .map_err(|_| "GitHub sent an answer GitDesk could not read.".to_owned())
}

/// What a ruleset's pattern rule looks at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Subject {
    Message,
    AuthorEmail,
    CommitterEmail,
}

/// A ruleset's rule on what a commit message or email must look like.
#[derive(Clone, Debug, PartialEq)]
pub struct Pattern {
    pub of: Subject,
    /// What the ruleset calls the rule, if anything.
    name: String,
    operator: String,
    pattern: String,
    negate: bool,
}

impl Pattern {
    /// Whether `text` breaks the rule. A pattern GitDesk cannot read is not held against it.
    pub fn broken_by(&self, text: &str) -> bool {
        let hit = match self.operator.as_str() {
            "starts_with" => text.starts_with(&self.pattern),
            "ends_with" => text.ends_with(&self.pattern),
            "contains" => text.contains(&self.pattern),
            "regex" => match regex::Regex::new(&self.pattern) {
                Ok(pattern) => pattern.is_match(text),
                Err(_) => return false,
            },
            _ => return false,
        };
        hit == self.negate
    }

    /// What the rule asks for, as a sentence.
    pub fn describe(&self) -> String {
        let of = match self.of {
            Subject::Message => "The commit message",
            Subject::AuthorEmail => "Your author email",
            Subject::CommitterEmail => "Your committer email",
        };
        let not = if self.negate { " not" } else { "" };
        let verb = match self.operator.as_str() {
            "starts_with" => "start with",
            "ends_with" => "end with",
            "contains" => "contain",
            _ => "match",
        };
        let name = if self.name.is_empty() { String::new() } else { format!(" ({})", self.name) };
        format!("{of} must{not} {verb} “{}”{name}.", self.pattern)
    }
}

/// What GitHub asks of commits on a branch, from its protection and the rulesets on it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BranchRules {
    /// A push straight to the branch may be refused: it is protected, or a ruleset lets
    /// changes in only through a pull request, passing checks, or not at all.
    pub guarded: bool,
    /// Commits must be signed.
    pub signed: bool,
    pub patterns: Vec<Pattern>,
}

/// The rules on `branch` of `slug`, without the rulesets the signed-in account may bypass.
pub fn branch_rules(session: &Session, slug: &str, branch: &str) -> Result<BranchRules> {
    let name = encoded(branch);
    let list = request(session, "GET", &format!("/repos/{slug}/rules/branches/{name}"), None)?;
    // A branch GitHub does not have yet has no protection of its own.
    let on_github = request(session, "GET", &format!("/repos/{slug}/branches/{name}"), None).ok();
    let ids: std::collections::BTreeSet<i64> = list
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|rule| rule["ruleset_id"].as_i64())
        .collect();
    let bypassed: Vec<i64> = ids
        .into_iter()
        .filter(|id| {
            request(session, "GET", &format!("/repos/{slug}/rulesets/{id}?includes_parents=true"), None)
                .is_ok_and(|ruleset| ruleset["current_user_can_bypass"] == "always")
        })
        .collect();
    Ok(rules(&list, on_github.as_ref(), &bypassed))
}

/// The rules in GitHub's `list` for a branch, as GitHub has the branch, leaving out the
/// rulesets in `bypassed`.
fn rules(list: &Value, branch: Option<&Value>, bypassed: &[i64]) -> BranchRules {
    let mut found = BranchRules {
        guarded: branch.is_some_and(|branch| branch["protected"] == true),
        ..BranchRules::default()
    };
    for rule in list.as_array().into_iter().flatten() {
        if rule["ruleset_id"].as_i64().is_some_and(|id| bypassed.contains(&id)) {
            continue;
        }
        let parameters = &rule["parameters"];
        let of = match rule["type"].as_str().unwrap_or_default() {
            "update" | "pull_request" | "required_status_checks" | "required_deployments" | "merge_queue" => {
                found.guarded = true;
                continue;
            }
            "creation" => {
                found.guarded |= branch.is_none();
                continue;
            }
            "required_signatures" => {
                found.signed = true;
                continue;
            }
            "commit_message_pattern" => Subject::Message,
            "commit_author_email_pattern" => Subject::AuthorEmail,
            "committer_email_pattern" => Subject::CommitterEmail,
            _ => continue,
        };
        let text = |key: &str| parameters[key].as_str().unwrap_or_default().to_owned();
        found.patterns.push(Pattern {
            of,
            name: text("name"),
            operator: text("operator"),
            pattern: text("pattern"),
            negate: parameters["negate"] == true,
        });
    }
    found
}

/// `owner/name` of a github.com remote URL.
pub fn slug(remote: &str) -> Option<String> {
    let remote = remote.trim();
    let path = [
        "https://github.com/",
        "ssh://git@github.com/",
        "git@github.com:",
        "git://github.com/",
        // An HTTPS address as a snapshot keeps it: without its scheme and sign-in.
        "github.com/",
    ]
    .iter()
    .find_map(|prefix| {
        let (head, tail) = remote.split_at_checked(prefix.len())?;
        head.eq_ignore_ascii_case(prefix).then_some(tail)
    })?;
    let path = path.trim_end_matches('/');
    let (owner, name) = path.strip_suffix(".git").unwrap_or(path).split_once('/')?;
    let valid = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    };
    (valid(owner) && valid(name)).then(|| format!("{owner}/{name}"))
}

/// A branch or tag name as part of a github.com address. Slashes stay as they are.
pub fn encoded(name: &str) -> String {
    name.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                char::from(b).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Address of a page of the repository `slug` on github.com.
pub fn page(slug: &str, path: &str) -> String {
    format!("https://{HOST}/{slug}{path}")
}

pub fn profile(session: &Session) -> Result<Profile> {
    let user = request(session, "GET", "/user", None)?;
    let login = user["login"]
        .as_str()
        .filter(|login| !login.is_empty())
        .ok_or("GitHub returned an empty account profile.")?;
    Ok((
        login.to_owned(),
        user["name"].as_str().unwrap_or_default().to_owned(),
    ))
}

/// The account's repositories, most recently pushed first, as name and clone address.
pub fn repositories(session: &Session) -> Result<Vec<(String, String)>> {
    let list = request(session, "GET", "/user/repos?per_page=100&sort=pushed", None)?;
    Ok(list
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|repository| {
            Some((
                repository["full_name"].as_str()?.to_owned(),
                repository["clone_url"].as_str()?.to_owned(),
            ))
        })
        .collect())
}

fn pulls(list: &Value, slug: &str) -> Vec<PullRequest> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|pull| {
            Some(PullRequest {
                number: pull["number"].as_u64()?.to_string(),
                title: pull["title"].as_str()?.to_owned(),
                head: pull["head"]["ref"].as_str()?.to_owned(),
                base: pull["base"]["ref"].as_str()?.to_owned(),
                sha: pull["head"]["sha"].as_str()?.to_owned(),
                same_repository: pull["head"]["repo"]["full_name"]
                    .as_str()
                    .is_some_and(|name| name.eq_ignore_ascii_case(slug)),
                author: pull["user"]["login"].as_str().unwrap_or_default().to_owned(),
            })
        })
        .collect()
}

pub fn pull_requests(session: &Session, slug: &str) -> Result<Vec<PullRequest>> {
    let list = request(
        session,
        "GET",
        &format!("/repos/{slug}/pulls?state=open&per_page=100"),
        None,
    )?;
    Ok(pulls(&list, slug))
}

/// One line per check: name, state, outcome (`pass`, `fail`, `cancel` or `pending`) and
/// link, separated by tabs. `runs` are check runs; `statuses` are the older commit statuses.
fn check_lines(runs: &Value, statuses: &Value) -> String {
    let outcome = |state: &str| match state {
        "SUCCESS" => "pass",
        "FAILURE" | "ERROR" | "TIMED_OUT" | "ACTION_REQUIRED" | "STARTUP_FAILURE" => "fail",
        "CANCELLED" => "cancel",
        _ => "pending",
    };
    let clean = |text: &str| text.replace(['\t', '\n', '\r'], " ");
    let mut lines = String::new();
    let mut line = |name: &str, state: &str, link: &str| {
        let state = state.to_uppercase();
        lines.push_str(&format!(
            "{}\t{state}\t{}\t{}\n",
            clean(name),
            outcome(&state),
            clean(link)
        ));
    };
    for run in runs["check_runs"].as_array().into_iter().flatten() {
        line(
            run["name"].as_str().unwrap_or("Check"),
            run["conclusion"]
                .as_str()
                .or(run["status"].as_str())
                .unwrap_or("UNKNOWN"),
            run["details_url"].as_str().unwrap_or_default(),
        );
    }
    for status in statuses["statuses"].as_array().into_iter().flatten() {
        line(
            status["context"].as_str().unwrap_or("Check"),
            status["state"].as_str().unwrap_or("UNKNOWN"),
            status["target_url"].as_str().unwrap_or_default(),
        );
    }
    lines
}

/// The checks of one commit, in the form the pull request page reads.
pub fn checks(session: &Session, slug: &str, sha: &str) -> Result<String> {
    let runs = request(
        session,
        "GET",
        &format!("/repos/{slug}/commits/{sha}/check-runs?per_page=100"),
        None,
    )?;
    let statuses = request(
        session,
        "GET",
        &format!("/repos/{slug}/commits/{sha}/status?per_page=100"),
        None,
    )?;
    Ok(check_lines(&runs, &statuses))
}

/// GitHub's `.gitignore` template names, and its licenses as key and name. Neither needs a
/// sign-in, though one raises GitHub's hourly limit.
pub fn starters(session: Option<&Session>) -> Result<(Vec<String>, Vec<(String, String)>)> {
    let token = session.map(|session| session.token.as_str());
    let names = send(token, "GET", "/gitignore/templates", None)?;
    let licenses = send(token, "GET", "/licenses?per_page=100", None)?;
    Ok((
        names.as_array().into_iter().flatten().filter_map(|name| Some(name.as_str()?.to_owned())).collect(),
        licenses
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|license| Some((license["key"].as_str()?.to_owned(), license["name"].as_str()?.to_owned())))
            .collect(),
    ))
}

/// The text of GitHub's `.gitignore` template `name`.
pub fn gitignore(session: Option<&Session>, name: &str) -> Result<String> {
    let token = session.map(|session| session.token.as_str());
    let template = send(token, "GET", &format!("/gitignore/templates/{}", encoded(name)), None)?;
    template["source"].as_str().map(str::to_owned).ok_or_else(|| format!("GitHub sent no {name} template."))
}

/// The text of the license GitHub knows as `key`, with blanks such as `[year]` to fill in.
pub fn license(session: Option<&Session>, key: &str) -> Result<String> {
    let token = session.map(|session| session.token.as_str());
    let license = send(token, "GET", &format!("/licenses/{}", encoded(key)), None)?;
    license["body"].as_str().map(str::to_owned).ok_or_else(|| format!("GitHub sent no {key} license."))
}

/// GitHub's emoji names, without colons, in order.
pub fn emoji(session: &Session) -> Result<Vec<String>> {
    let list = request(session, "GET", "/emojis", None)?;
    let mut names: Vec<_> = list.as_object().into_iter().flatten().map(|(name, _)| name.clone()).collect();
    names.sort();
    Ok(names)
}

/// Logins of the people who committed to `slug`, most commits first, without bots.
pub fn people(session: &Session, slug: &str) -> Result<Vec<String>> {
    let list = request(session, "GET", &format!("/repos/{slug}/contributors?per_page=100"), None)?;
    Ok(list
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|person| person["login"].as_str())
        .filter(|login| !login.ends_with("[bot]"))
        .map(str::to_owned)
        .collect())
}

/// The issues and pull requests of `slug`, open or closed, most recently updated first:
/// number and title.
pub fn issues(session: &Session, slug: &str) -> Result<Vec<(String, String)>> {
    let list = request(session, "GET", &format!("/repos/{slug}/issues?state=all&sort=updated&per_page=100"), None)?;
    Ok(list
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|issue| Some((issue["number"].as_u64()?.to_string(), issue["title"].as_str()?.to_owned())))
        .collect())
}

/// The names of the checks that failed, from lines as [`checks`] writes them.
pub fn failed(lines: &str) -> Vec<String> {
    lines
        .lines()
        .filter_map(|line| {
            let fields: Vec<_> = line.split('\t').collect();
            (fields.get(2) == Some(&"fail")).then(|| fields[0].to_owned())
        })
        .collect()
}

/// The reviews of a pull request, oldest first: id, the reviewer's login and the state, such
/// as `APPROVED`.
pub fn reviews(session: &Session, slug: &str, number: &str) -> Result<Vec<(String, String, String)>> {
    let list = request(session, "GET", &format!("/repos/{slug}/pulls/{number}/reviews?per_page=100"), None)?;
    Ok(list
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|review| {
            Some((
                review["id"].as_u64()?.to_string(),
                review["user"]["login"].as_str()?.to_owned(),
                review["state"].as_str()?.to_owned(),
            ))
        })
        .collect())
}

/// Runs the failed jobs of a workflow run again.
pub fn rerun_failed(session: &Session, slug: &str, run: &str) -> Result<()> {
    request(
        session,
        "POST",
        &format!("/repos/{slug}/actions/runs/{run}/rerun-failed-jobs"),
        None,
    )
    .map(|_| ())
}

/// Each commit's id and the address of its author's picture, as GitHub lists them. A commit
/// whose author has no GitHub account is left out, and so is a picture on any other host.
fn faces(list: &Value) -> Vec<(String, String)> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|commit| {
            let picture = commit["author"]["avatar_url"].as_str()?;
            picture
                .starts_with("https://avatars.githubusercontent.com/")
                .then_some((commit["sha"].as_str()?.to_owned(), picture.to_owned()))
        })
        .collect()
}

/// The pictures of the authors of the hundred commits that end at `tip`: which picture each
/// commit has, and the pictures as the bytes GitHub sent.
/// shortcut: one page of a hundred commits, so older rows of History show no picture; ask
/// for a second page when that is missed.
pub fn avatars(session: &Session, slug: &str, tip: &str) -> Result<(Vec<(String, usize)>, Vec<Vec<u8>>)> {
    let path = format!("/repos/{slug}/commits?sha={tip}&per_page=100");
    let listed = faces(&request(session, "GET", &path, None)?);
    let mut addresses: Vec<&str> = Vec::new();
    let commits = listed
        .iter()
        .map(|(sha, address)| {
            let known = addresses.iter().position(|known| known == address);
            let at = known.unwrap_or_else(|| {
                addresses.push(address);
                addresses.len() - 1
            });
            (sha.clone(), at)
        })
        .collect();
    // The pictures are public, so the sign-in token is not sent with these requests.
    let fetch = |address: &&str| {
        let small = format!("{address}{}s=64", if address.contains('?') { '&' } else { '?' });
        let mut command = git::process("curl", &std::env::temp_dir());
        command.args(["--fail", "--silent", "--proto", "=https", "--max-time", "15"]);
        command.args(["--max-filesize", "1000000", "--", &small]);
        command.output().map(|output| output.stdout).unwrap_or_default()
    };
    Ok((commits, addresses.iter().map(fetch).collect()))
}

/// Forks `slug` to the signed-in account and returns the fork's clone address. GitHub
/// answers with the fork the account already has, when it has one.
pub fn fork(session: &Session, slug: &str) -> Result<String> {
    let fork = request(session, "POST", &format!("/repos/{slug}/forks"), None)?;
    fork["clone_url"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| "GitHub forked the repository but did not return its address.".to_owned())
}

/// Creates a private repository on the signed-in account and returns its clone address.
pub fn create_repository(session: &Session, name: &str) -> Result<String> {
    let created = request(
        session,
        "POST",
        "/user/repos",
        Some(&json!({ "name": name, "private": true })),
    )?;
    created["clone_url"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| "GitHub created the repository but did not return its address.".to_owned())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_branch_is_read_from_its_rules() {
        use super::{BranchRules, rules};
        use serde_json::json;
        let list = json!([
            {"type": "update", "ruleset_id": 1},
            {"type": "pull_request", "parameters": {}, "ruleset_id": 2},
            {"type": "required_signatures", "ruleset_id": 1},
            {"type": "commit_message_pattern", "ruleset_id": 1, "parameters":
                {"name": "Conventional", "negate": false, "operator": "regex", "pattern": "^(feat|fix): "}},
            {"type": "commit_author_email_pattern", "ruleset_id": 1, "parameters":
                {"negate": false, "operator": "ends_with", "pattern": "@example.com"}},
            {"type": "deletion", "ruleset_id": 1}
        ]);
        let found = rules(&list, Some(&json!({"protected": false})), &[]);
        assert!(found.guarded && found.signed);
        let [message, email] = &found.patterns[..] else { panic!("{found:?}") };
        assert!(message.broken_by("Update docs") && !message.broken_by("fix: typo"));
        assert_eq!(message.describe(), "The commit message must match “^(feat|fix): ” (Conventional).");
        assert!(email.broken_by("me@elsewhere.org") && !email.broken_by("me@example.com"));
        assert_eq!(email.describe(), "Your author email must end with “@example.com”.");
        // The rules of rulesets the account may bypass are left out.
        assert_eq!(rules(&list, Some(&json!({"protected": false})), &[1, 2]), BranchRules::default());
        // Protection counts on its own.
        assert!(rules(&json!([]), Some(&json!({"protected": true})), &[]).guarded);
        // Creating a branch only matters while GitHub does not have it.
        let creation = json!([{"type": "creation", "ruleset_id": 3}]);
        assert!(rules(&creation, None, &[]).guarded);
        assert!(!rules(&creation, Some(&json!({"protected": false})), &[]).guarded);
        // A negated pattern, and one GitDesk cannot read, which is not held against a commit.
        let others = json!([
            {"type": "commit_message_pattern", "parameters": {"negate": true, "operator": "contains", "pattern": "WIP"}},
            {"type": "commit_message_pattern", "parameters": {"negate": false, "operator": "regex", "pattern": "(?<=x)y"}}
        ]);
        let [wip, unreadable] = &rules(&others, None, &[]).patterns[..] else { panic!() };
        assert!(wip.broken_by("WIP: start") && !wip.broken_by("Start"));
        assert_eq!(wip.describe(), "The commit message must not contain “WIP”.");
        assert!(!unreadable.broken_by("anything"));
    }

    use super::*;

    #[test]
    fn only_pictures_from_github_s_own_host_are_listed() {
        let list = json!([
            { "sha": "a1", "author": { "avatar_url": "https://avatars.githubusercontent.com/u/1?v=4" } },
            { "sha": "b2", "author": null },
            { "sha": "c3", "author": { "avatar_url": "https://example.com/u/1" } },
        ]);
        let expected = ("a1".to_owned(), "https://avatars.githubusercontent.com/u/1?v=4".to_owned());
        assert_eq!(faces(&list), [expected]);
    }

    #[test]
    fn reads_the_repository_from_github_remotes_only() {
        for remote in [
            "https://github.com/Jarvis095/GitDesk.git",
            "https://GitHub.com/Jarvis095/GitDesk/",
            "git@github.com:Jarvis095/GitDesk.git",
            "ssh://git@github.com/Jarvis095/GitDesk",
            "github.com/Jarvis095/GitDesk.git",
        ] {
            assert_eq!(slug(remote).as_deref(), Some("Jarvis095/GitDesk"), "{remote}");
        }
        for remote in [
            "https://gitlab.com/owner/name.git",
            "https://github.com.evil.example/owner/name",
            "https://github.com/owner",
            "https://github.com/owner/name/extra",
            "https://github.com/owner/na me",
            "",
        ] {
            assert_eq!(slug(remote), None, "{remote}");
        }
    }

    #[test]
    fn encodes_branch_names_for_an_address() {
        assert_eq!(encoded("feature/a b#1"), "feature/a%20b%231");
        assert_eq!(page("o/r", "/pull/7"), "https://github.com/o/r/pull/7");
    }

    #[test]
    fn keeps_the_token_and_the_body_inside_their_quotes() {
        let config = curl_config(
            Some("t\"ok\\en"),
            "POST",
            "/user/repos",
            Some(&json!({ "name": "a\"b" })),
        );
        assert!(config.contains("url = \"https://api.github.com/user/repos\"\n"));
        assert!(config.contains("header = \"Authorization: Bearer t\\\"ok\\\\en\"\n"));
        assert!(config.contains("data = \"{\\\"name\\\":\\\"a\\\\\\\"b\\\"}\"\n"));
        assert!(!curl_config(Some("t"), "GET", "/user", None).contains("data ="));
        assert!(!curl_config(None, "GET", "/licenses", None).contains("Authorization"));
    }

    #[test]
    fn reads_open_pull_requests() {
        let list = json!([
            {
                "number": 12,
                "title": "Add sign-in",
                "head": { "ref": "sign-in", "sha": "abc123", "repo": { "full_name": "Owner/Repo" } },
                "base": { "ref": "main" }
            },
            {
                "number": 13,
                "title": "From a fork",
                "head": { "ref": "patch-1", "sha": "def456", "repo": { "full_name": "someone/repo" } },
                "base": { "ref": "main" }
            },
            { "number": 14, "title": "Head repository deleted", "head": { "ref": "gone", "sha": "0", "repo": null }, "base": { "ref": "main" } },
            { "title": "No number" }
        ]);
        let pulls = pulls(&list, "owner/repo");
        assert_eq!(pulls.len(), 3);
        assert_eq!(pulls[0].number, "12");
        assert_eq!((pulls[0].head.as_str(), pulls[0].base.as_str()), ("sign-in", "main"));
        assert_eq!(pulls[0].sha, "abc123");
        assert!(pulls[0].same_repository);
        assert!(!pulls[1].same_repository);
        assert!(!pulls[2].same_repository);
    }

    #[test]
    fn lists_check_runs_and_commit_statuses() {
        let runs = json!({ "check_runs": [
            { "name": "build", "status": "completed", "conclusion": "success", "details_url": "https://github.com/o/r/actions/runs/1/job/2" },
            { "name": "test\tall", "status": "completed", "conclusion": "failure", "details_url": "https://github.com/o/r/actions/runs/9/job/3" },
            { "name": "deploy", "status": "in_progress", "conclusion": null, "details_url": null },
            { "name": "lint", "status": "completed", "conclusion": "cancelled" }
        ]});
        let statuses = json!({ "statuses": [
            { "context": "ci/legacy", "state": "error", "target_url": "https://ci.example/1" }
        ]});
        assert_eq!(
            check_lines(&runs, &statuses),
            "build\tSUCCESS\tpass\thttps://github.com/o/r/actions/runs/1/job/2\n\
             test all\tFAILURE\tfail\thttps://github.com/o/r/actions/runs/9/job/3\n\
             deploy\tIN_PROGRESS\tpending\t\n\
             lint\tCANCELLED\tcancel\t\n\
             ci/legacy\tERROR\tfail\thttps://ci.example/1\n"
        );
        assert_eq!(check_lines(&Value::Null, &Value::Null), "");
    }

    #[test]
    fn explains_refused_requests() {
        assert_eq!(
            failure("curl: (22) The requested URL returned error: 401"),
            EXPIRED
        );
        assert!(failure("Could not start curl. not found").starts_with("curl is unavailable"));
        assert!(failure("curl: (6) Could not resolve host").starts_with("Could not reach GitHub."));
    }
}
