use std::ffi::OsStr;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

pub type Result<T> = std::result::Result<T, String>;

pub struct AccountDetails {
    pub profile: Result<(String, String)>,
    pub saved_logins: Vec<String>,
    pub author_name: String,
    pub author_email: String,
}

pub fn account_details(root: Option<&Path>) -> AccountDetails {
    let temp = std::env::temp_dir();
    let dir = root.unwrap_or(&temp);
    let profile = run(
        "gh",
        &temp,
        &[
            "api",
            "--hostname",
            "github.com",
            "user",
            "--template",
            r#"{{.login}}{{"\n"}}{{with .name}}{{.}}{{end}}"#,
        ],
    )
    .and_then(|text| {
        let mut lines = text.lines();
        let login = lines.next().unwrap_or("").trim();
        if login.is_empty() {
            return Err("GitHub returned an empty account profile.".into());
        }
        Ok((
            login.to_owned(),
            lines.next().unwrap_or("").trim().to_owned(),
        ))
    })
    .map_err(|error| {
        if error.contains("gh auth login") || error.contains("401") {
            "GitHub CLI needs sign-in. Run gh auth login, then refresh.".to_owned()
        } else if error.starts_with("Could not start gh.") {
            "GitHub CLI is unavailable. Install gh to verify your GitHub profile.".to_owned()
        } else {
            "Could not verify the GitHub profile. Check your connection and refresh.".to_owned()
        }
    });
    // GCM lists saved account names without retrieving credentials.
    let saved_logins = git(dir, &["credential-manager", "github", "list", "--no-ui"])
        .map(lines)
        .unwrap_or_default();
    let author = |key| {
        git(dir, &["config", "--get", key])
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    AccountDetails {
        profile,
        saved_logins,
        author_name: author("user.name"),
        author_email: author("user.email"),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileChange {
    pub path: String,
    pub index: char,
    pub work_tree: char,
}

impl FileChange {
    pub fn has_staged(&self) -> bool {
        !matches!(self.index, ' ' | '?')
    }
    pub fn has_work(&self) -> bool {
        self.work_tree != ' '
    }
    pub fn has_conflict(&self) -> bool {
        matches!(
            (self.index, self.work_tree),
            ('U', _) | (_, 'U') | ('A', 'A') | ('D', 'D')
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileRow {
    pub index: usize,
    pub staged: bool,
}

#[derive(Default)]
pub struct ChangedFiles {
    pub entries: Vec<FileChange>,
    paths_lowercase: Vec<String>,
    rows: Vec<FileRow>,
    matches: Vec<FileRow>,
    query: String,
    pub staged_count: usize,
    pub conflict_count: usize,
}

impl ChangedFiles {
    fn new(entries: Vec<FileChange>) -> Self {
        let mut rows = Vec::with_capacity(entries.len());
        let mut staged_count = 0;
        let mut conflict_count = 0;
        for (index, file) in entries.iter().enumerate() {
            if file.has_conflict() {
                conflict_count += 1;
            } else if file.has_staged() {
                rows.push(FileRow {
                    index,
                    staged: true,
                });
                staged_count += 1;
            }
            // A mixed file has a second, independently selectable working-tree patch.
            if file.has_work() {
                rows.push(FileRow {
                    index,
                    staged: false,
                });
            }
        }
        let paths_lowercase = entries.iter().map(|f| f.path.to_lowercase()).collect();
        Self {
            entries,
            paths_lowercase,
            rows,
            staged_count,
            conflict_count,
            ..Self::default()
        }
    }

    pub fn filter(&mut self, query: &str) -> bool {
        if self.query == query {
            return false;
        }
        self.query.clear();
        self.query.push_str(query);
        self.matches.clear();
        if !query.is_empty() {
            let needle = query.to_lowercase();
            self.matches.extend(
                self.rows
                    .iter()
                    .copied()
                    .filter(|row| self.paths_lowercase[row.index].contains(&needle)),
            );
        }
        true
    }

    pub fn visible(&self) -> &[FileRow] {
        if self.query.is_empty() {
            &self.rows
        } else {
            &self.matches
        }
    }
}

#[derive(Clone)]
pub struct Commit {
    pub id: String,
    pub short: String,
    pub author: String,
    pub date: String,
    pub subject: String,
    pub parents: Vec<String>,
}

#[derive(Default)]
pub struct Snapshot {
    pub root: PathBuf,
    pub branch: String,
    pub upstream: String,
    pub origin: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub files: ChangedFiles,
    pub commits: Vec<Commit>,
    pub local: Vec<String>,
    pub remote: Vec<String>,
    pub stashes: Vec<(String, String)>,
    pub worktrees: Vec<String>,
    pub tags: Vec<String>,
    pub operation: Option<&'static str>,
}

pub fn process(program: &str, directory: &Path) -> Command {
    let mut command = Command::new(program);
    command.current_dir(directory).stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    command
}

fn result(output: Output, program: &str) -> Result<String> {
    if output.status.success() {
        return String::from_utf8(output.stdout)
            .map_err(|_| format!("{program} returned text that is not valid UTF-8."));
    }
    let error = String::from_utf8_lossy(&output.stderr);
    let message = if error.trim().is_empty() {
        String::from_utf8_lossy(&output.stdout)
    } else {
        error
    };
    let message = message.trim();
    Err(if message.is_empty() {
        format!("{program} exited with {}.", output.status)
    } else {
        message.chars().take(3500).collect()
    })
}

pub fn run(program: &str, directory: &Path, args: &[&str]) -> Result<String> {
    let mut command = process(program, directory);
    if program == "git" {
        command.args(["--no-pager", "--literal-pathspecs"]);
        command.env("GIT_TERMINAL_PROMPT", "0");
    }
    result(
        command
            .args(args)
            .output()
            .map_err(|error| format!("Could not start {program}. {error}"))?,
        program,
    )
}

pub fn git(directory: &Path, args: &[&str]) -> Result<String> {
    run("git", directory, args)
}

fn lines(output: String) -> Vec<String> {
    output
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

fn ref_list(root: &Path, namespace: &str) -> Result<Vec<String>> {
    let output = git(
        root,
        &[
            "for-each-ref",
            "--format=%(refname:short)%09%(symref)",
            namespace,
        ],
    )?;
    Ok(lines(output)
        .into_iter()
        .filter_map(|line| {
            let (name, symbolic) = line.split_once('\t')?;
            symbolic.is_empty().then(|| name.to_owned())
        })
        .collect())
}

fn worktree_status(output: &str) -> Vec<FileChange> {
    output
        .split_terminator('\0')
        .filter_map(|entry| {
            let (status, path) = entry.split_at_checked(3)?;
            let mut codes = status.chars();
            Some(FileChange {
                path: path.to_owned(),
                index: codes.next()?,
                work_tree: codes.next()?,
            })
        })
        .collect()
}

fn operation(root: &Path) -> Option<&'static str> {
    [
        "rebase-merge",
        "rebase-apply",
        "MERGE_HEAD",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
    ]
    .into_iter()
    .zip(["Rebase", "Rebase", "Merge", "Cherry-pick", "Revert"])
    .find_map(|(marker, label)| {
        let location = git(root, &["rev-parse", "--git-path", marker]).ok()?;
        root.join(location.trim_end_matches(['\r', '\n']))
            .exists()
            .then_some(label)
    })
}

fn display_remote(remote: &str) -> String {
    let Some((_, address)) = remote.split_once("://") else {
        return remote.to_owned();
    };
    let address = address.split(['?', '#']).next().unwrap_or(address);
    let (host, path) = address.split_once('/').unwrap_or((address, ""));
    let host = host.rsplit('@').next().unwrap_or(host);
    if path.is_empty() {
        host.to_owned()
    } else {
        format!("{host}/{path}")
    }
}

pub fn snapshot(path: &Path) -> Result<Snapshot> {
    let output = git(path, &["rev-parse", "--show-toplevel"])?;
    let root = PathBuf::from(output.trim_end_matches(['\r', '\n']));
    let head = git(&root, &["rev-parse", "--verify", "--quiet", "HEAD"]).ok();
    let branch = git(&root, &["symbolic-ref", "--quiet", "--short", "HEAD"])
        .map(|v| v.trim_end().to_owned())
        .or_else(|_| {
            git(&root, &["rev-parse", "--short", "HEAD"])
                .map(|v| format!("Detached at {}", v.trim_end()))
        })?;
    let upstream = git(
        &root,
        &[
            "rev-parse",
            "--abbrev-ref",
            "--symbolic-full-name",
            "@{upstream}",
        ],
    )
    .map(|v| v.trim_end().to_owned())
    .unwrap_or_default();
    let mut counts = (0, 0);
    if !upstream.is_empty() {
        let output = git(
            &root,
            &["rev-list", "--left-right", "--count", "HEAD...@{upstream}"],
        )?;
        let mut fields = output.split_whitespace().filter_map(|v| v.parse().ok());
        counts = (
            fields.next().unwrap_or_default(),
            fields.next().unwrap_or_default(),
        );
    }
    let mut commits = Vec::new();
    if head.is_some() {
        let output = git(
            &root,
            &[
                "log",
                "-n",
                "200",
                "-z",
                "--topo-order",
                "--format=%H%x00%h%x00%an%x00%as%x00%s%x00%P",
            ],
        )?;
        commits = output
            .split_terminator('\0')
            .collect::<Vec<_>>()
            .chunks_exact(6)
            .map(|fields| Commit {
                id: fields[0].to_owned(),
                short: fields[1].to_owned(),
                author: fields[2].to_owned(),
                date: fields[3].to_owned(),
                subject: fields[4].to_owned(),
                parents: fields[5].split_whitespace().map(str::to_owned).collect(),
            })
            .collect();
    }
    let status = git(
        &root,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=all",
            "--no-renames",
        ],
    )?;
    let stashes = lines(git(&root, &["stash", "list", "--format=%gd%x09%gs"])?)
        .into_iter()
        .filter_map(|line| {
            let (reference, subject) = line.split_once('\t')?;
            Some((reference.to_owned(), subject.to_owned()))
        })
        .collect();
    Ok(Snapshot {
        branch,
        upstream,
        origin: git(&root, &["remote", "get-url", "origin"])
            .ok()
            .map(|origin| display_remote(origin.trim_end())),
        ahead: counts.0,
        behind: counts.1,
        commits,
        stashes,
        files: ChangedFiles::new(worktree_status(&status)),
        local: ref_list(&root, "refs/heads")?,
        remote: ref_list(&root, "refs/remotes")?,
        tags: ref_list(&root, "refs/tags")?,
        worktrees: lines(git(&root, &["worktree", "list", "--porcelain"])?)
            .into_iter()
            .filter_map(|line| line.strip_prefix("worktree ").map(str::to_owned))
            .collect(),
        operation: operation(&root),
        root,
    })
}

pub const PREVIEW_LINES: usize = 2500;
const PREVIEW_BYTES: usize = 1024 * 1024;
pub struct Preview {
    pub text: String,
    pub truncated: bool,
}

impl From<String> for Preview {
    fn from(text: String) -> Self {
        Self {
            text,
            truncated: false,
        }
    }
}

fn read_preview(reader: impl Read) -> io::Result<(Vec<u8>, bool)> {
    let mut reader = BufReader::new(reader);
    let mut out = Vec::new();
    let mut lines = 0;
    while lines < PREVIEW_LINES && out.len() < PREVIEW_BYTES {
        let remaining = PREVIEW_BYTES - out.len();
        let read = (&mut reader)
            .take(remaining as u64)
            .read_until(b'\n', &mut out)?;
        if read == 0 {
            return Ok((out, false));
        }
        lines += 1;
    }
    let truncated = !reader.fill_buf()?.is_empty();
    if truncated && !out.ends_with(b"\n") {
        out.truncate(
            out.iter()
                .rposition(|&byte| byte == b'\n')
                .map_or(0, |i| i + 1),
        );
    }
    Ok((out, truncated))
}

pub fn preview(root: &Path, args: &[&str]) -> Result<Preview> {
    let mut child = process("git", root)
        .args(["--no-pager", "--literal-pathspecs"])
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut stderr = child.stderr.take().expect("piped stderr");
    std::thread::scope(|scope| {
        let errors = scope.spawn(move || -> io::Result<Vec<u8>> {
            let mut bytes = Vec::new();
            (&mut stderr).take(8192).read_to_end(&mut bytes)?;
            io::copy(&mut stderr, &mut io::sink())?;
            Ok(bytes)
        });
        let output = read_preview(child.stdout.take().expect("piped stdout"));
        if !matches!(output, Ok((_, false))) {
            let _ = child.kill();
        }
        let status = child.wait().map_err(|e| e.to_string())?;
        let errors = errors
            .join()
            .map_err(|_| "Reading Git diagnostics failed.")?
            .map_err(|e| e.to_string())?;
        let (bytes, truncated) = output.map_err(|e| e.to_string())?;
        if !truncated
            && !status.success()
            && !(args.contains(&"--no-index") && status.code() == Some(1))
        {
            return Err(format!(
                "Git exited with {status}. {}",
                String::from_utf8_lossy(&errors).trim()
            ));
        }
        let text =
            String::from_utf8(bytes).map_err(|_| "This file cannot be previewed as UTF-8 text.")?;
        Ok(Preview { text, truncated })
    })
}

pub fn diff(root: &Path, file: &FileChange, staged: bool, whitespace: bool) -> Result<Preview> {
    let mut args = vec!["diff", "--no-ext-diff", "--no-textconv", "--no-color"];
    if whitespace {
        args.push("--ignore-all-space");
    }
    if file.index == '?' {
        args.extend([
            "--no-index",
            "--",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
            &file.path,
        ]);
    } else {
        if staged {
            args.push("--cached");
        }
        args.extend(["--", &file.path]);
    }
    preview(root, &args)
}

pub fn stage_patch(root: &Path, patch: &str) -> Result<String> {
    let mut child = process("git", root)
        .args(["apply", "--cached", "--whitespace=nowarn", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let write = child
        .stdin
        .take()
        .ok_or("Git did not accept patch input.")?
        .write_all(patch.as_bytes());
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    let response = result(output, "git")?;
    write.map_err(|e| e.to_string())?;
    Ok(response)
}

pub fn unstage(root: &Path, path: &str) -> Result<String> {
    if git(root, &["rev-parse", "--verify", "--quiet", "HEAD"]).is_ok() {
        git(root, &["restore", "--staged", "--", path])
    } else {
        git(root, &["rm", "--cached", "-f", "--", path])
    }
}

pub fn new_repo(parent: &Path, name: &str) -> Result<PathBuf> {
    let path = new_path(parent, name)?;
    git(
        parent,
        &[
            "init",
            "--initial-branch=main",
            "--",
            path.to_str().ok_or("Unsupported directory name.")?,
        ],
    )?;
    Ok(path)
}

pub fn new_path(parent: &Path, name: &str) -> Result<PathBuf> {
    let valid = matches!(Path::new(name).components().collect::<Vec<_>>().as_slice(),
        [std::path::Component::Normal(component)] if component == &OsStr::new(name));
    if !valid {
        return Err("Enter a single folder name.".to_owned());
    }
    let path = parent.join(name);
    if path.exists() {
        return Err(format!("{} already exists.", path.display()));
    }
    Ok(path)
}

#[derive(Clone)]
pub struct PullRequest {
    pub number: String,
    pub title: String,
    pub head: String,
    pub base: String,
}

pub fn pull_requests(root: &Path) -> Result<Vec<PullRequest>> {
    let format = r#"{{range .}}{{.number}}{{"\x1f"}}{{.title}}{{"\x1f"}}{{.headRefName}}{{"\x1f"}}{{.baseRefName}}{{"\n"}}{{end}}"#;
    let output = run(
        "gh",
        root,
        &[
            "pr",
            "list",
            "--limit",
            "100",
            "--json",
            "number,title,headRefName,baseRefName",
            "--template",
            format,
        ],
    )?;
    Ok(output
        .lines()
        .filter_map(|row| {
            let mut fields = row.split('\x1f');
            Some(PullRequest {
                number: fields.next()?.to_owned(),
                title: fields.next()?.to_owned(),
                head: fields.next()?.to_owned(),
                base: fields.next()?.to_owned(),
            })
        })
        .collect())
}

pub fn push_current(root: &Path) -> Result<String> {
    let branch = git(root, &["symbolic-ref", "--quiet", "--short", "HEAD"])
        .map_err(|_| "Check out a branch before pushing.".to_owned())?;
    let branch = branch.trim_end_matches(['\r', '\n']);
    let remote_key = format!("branch.{branch}.remote");
    let merge_key = format!("branch.{branch}.merge");
    let remote = git(root, &["config", "--get", &remote_key]).ok();
    let merge = git(root, &["config", "--get", &merge_key]).ok();
    match (
        remote.as_deref().map(str::trim_end),
        merge.as_deref().map(str::trim_end),
    ) {
        (Some(remote), Some(destination))
            if destination.starts_with("refs/heads/") && remote != "." =>
        {
            let refspec = format!("HEAD:{destination}");
            git(
                root,
                &[
                    "-c",
                    "push.followTags=false",
                    "push",
                    "--",
                    remote,
                    &refspec,
                ],
            )
        }
        (None, None) => {
            let refspec = format!("HEAD:refs/heads/{branch}");
            git(
                root,
                &[
                    "-c",
                    "push.followTags=false",
                    "push",
                    "--set-upstream",
                    "--",
                    "origin",
                    &refspec,
                ],
            )
        }
        _ => Err(
            "This branch has an incomplete or local upstream. Choose a remote upstream in Git."
                .into(),
        ),
    }
}

pub fn conflict_sides(root: &Path, path: &str) -> Result<(String, String)> {
    let stages = git(root, &["ls-files", "--unmerged", "-z", "--", path])?;
    let load = |stage: u8| -> Result<String> {
        let suffix = format!(" {stage}");
        if !stages.split_terminator('\0').any(|entry| {
            entry
                .split_once('\t')
                .is_some_and(|(header, _)| header.ends_with(&suffix))
        }) {
            return Ok("This side deleted the file.".into());
        }
        preview(root, &["show", &format!(":{stage}:{path}")])
            .map(|p| {
                if p.truncated {
                    format!("{}\n[Preview limited]", p.text)
                } else {
                    p.text
                }
            })
            .or_else(|_| Ok("This side cannot be displayed as text.".into()))
    };
    Ok((load(2)?, load(3)?))
}

pub fn line_patch(file_header: &str, hunk: &str, index: usize) -> Option<String> {
    let mut source = hunk.split_terminator('\n');
    let range = source
        .next()?
        .split_whitespace()
        .nth(1)?
        .strip_prefix('-')?;
    let start: u32 = range.split(',').next()?.parse().ok()?;
    if start == 0
        || hunk.contains("\\ No newline at end of file")
        || file_header.contains("\nold mode ")
        || file_header.contains("\nnew mode ")
    {
        return None;
    }
    let mut body = String::new();
    let (mut old_count, mut new_count, mut context) = (0, 0, 0);
    let mut selected = false;
    for (line_index, line) in source.enumerate() {
        let (prefix, text) = line.split_at_checked(1)?;
        let keep = match (prefix, line_index == index) {
            (" ", _) | ("-", false) => " ",
            ("-", true) | ("+", true) => {
                selected = true;
                prefix
            }
            ("+", false) => continue,
            _ => return None,
        };
        old_count += u32::from(keep != "+");
        new_count += u32::from(keep != "-");
        context += u32::from(keep == " ");
        body.push_str(keep);
        body.push_str(text);
        body.push('\n');
    }
    if !selected || context == 0 {
        return None;
    }
    let new_start = if new_count == 0 {
        start.saturating_sub(1)
    } else {
        start
    };
    Some(format!(
        "{file_header}@@ -{start},{old_count} +{new_start},{new_count} @@\n{body}"
    ))
}

#[cfg(test)]
mod preview_tests {
    use super::*;
    #[test]
    fn exact_limits_are_complete_and_partial_lines_are_never_returned() {
        let lines = "a\n".repeat(PREVIEW_LINES);
        assert_eq!(
            read_preview(lines.as_bytes()).unwrap(),
            (lines.as_bytes().to_vec(), false)
        );
        assert_eq!(
            read_preview(format!("{lines}more\n").as_bytes()).unwrap(),
            (lines.into_bytes(), true)
        );
        let long = "x".repeat(PREVIEW_BYTES);
        assert_eq!(
            read_preview(long.as_bytes()).unwrap(),
            (long.as_bytes().to_vec(), false)
        );
        assert_eq!(
            read_preview(format!("ok\n{long}").as_bytes()).unwrap(),
            (b"ok\n".to_vec(), true)
        );
    }
}

#[cfg(test)]
mod changed_files_tests {
    use super::{ChangedFiles, FileRow, worktree_status};

    #[test]
    fn filtering_preserves_original_indices_and_separate_index_worktree_rows() {
        let mut files = ChangedFiles::new(worktree_status(
            "MM src/Ä.rs\0UU conflict\0?? new\0D  deleted\0",
        ));
        assert_eq!((files.staged_count, files.conflict_count), (2, 1));
        assert_eq!(files.visible().len(), 5);
        assert!(files.filter("ä.RS"));
        assert_eq!(
            files.visible(),
            [
                FileRow {
                    index: 0,
                    staged: true
                },
                FileRow {
                    index: 0,
                    staged: false
                }
            ]
        );
        assert!(!files.filter("ä.RS"));
        assert!(files.filter("conflict"));
        assert_eq!(
            files.visible(),
            [FileRow {
                index: 1,
                staged: false
            }]
        );
        files.filter("missing");
        assert!(files.visible().is_empty());
        files.filter("");
        assert_eq!(
            files.visible().last(),
            Some(&FileRow {
                index: 3,
                staged: true
            })
        );
    }
}
