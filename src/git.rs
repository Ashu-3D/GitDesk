use std::collections::{HashMap, HashSet};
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

/// What the Accounts page shows. `profile` is the GitHub account, looked up by the caller.
pub fn account_details(root: Option<&Path>, profile: Result<(String, String)>) -> AccountDetails {
    let temp = std::env::temp_dir();
    let dir = root.unwrap_or(&temp);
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

/// Lines added and removed by one patch.
pub type LineCount = (u32, u32);

/// Counting lines reads every changed file, so a larger change set goes without counts.
const COUNTED_FILES: usize = 400;

#[derive(Default)]
pub struct ChangedFiles {
    pub entries: Vec<FileChange>,
    paths_lowercase: Vec<String>,
    rows: Vec<FileRow>,
    matches: Vec<FileRow>,
    query: String,
    pub staged_count: usize,
    pub conflict_count: usize,
    /// Per entry: the lines in its staged patch, then in its working-tree patch.
    lines: Vec<[Option<LineCount>; 2]>,
    /// The lines in every staged patch together. `None` when nothing was counted.
    pub staged_lines: Option<LineCount>,
}

/// What `git diff --numstat` reports per path. Binary files have no counts and are left out.
fn line_counts(root: &Path, staged: bool) -> HashMap<String, LineCount> {
    let mut args = vec!["diff", "--numstat", "-z", "--no-renames"];
    if staged {
        args.push("--cached");
    }
    let Ok(output) = git(root, &args) else {
        return HashMap::new();
    };
    output
        .split_terminator('\0')
        .filter_map(|entry| {
            let mut fields = entry.splitn(3, '\t');
            let added = fields.next()?.parse().ok()?;
            let removed = fields.next()?.parse().ok()?;
            Some((fields.next()?.to_owned(), (added, removed)))
        })
        .collect()
}

impl ChangedFiles {
    fn count_lines(&mut self, root: &Path) {
        if self.entries.is_empty() || self.entries.len() > COUNTED_FILES {
            return;
        }
        let count = |staged: bool, any: bool| {
            if any {
                line_counts(root, staged)
            } else {
                HashMap::new()
            }
        };
        let staged = count(true, self.staged_count > 0);
        let work = count(false, self.entries.iter().any(FileChange::has_work));
        let mut total = (0, 0);
        self.lines = self
            .entries
            .iter()
            .map(|file| {
                let lines = [staged.get(&file.path).copied(), work.get(&file.path).copied()];
                if let (Some((added, removed)), false) = (lines[0], file.has_conflict()) {
                    total = (total.0 + added, total.1 + removed);
                }
                lines
            })
            .collect();
        self.staged_lines = Some(total);
    }

    /// Lines added and removed by the patch a row stands for.
    pub fn lines(&self, row: FileRow) -> Option<LineCount> {
        self.lines.get(row.index)?[usize::from(!row.staged)]
    }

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
    /// Commits on this branch that its upstream does not have yet.
    pub unpushed: HashSet<String>,
}

pub fn process(program: &str, directory: &Path) -> Command {
    let mut command = Command::new(program);
    command.current_dir(directory).stdin(Stdio::null());
    if program == "git" {
        // Reading status must not take the index lock from a Git command running in a terminal.
        command.env("GIT_OPTIONAL_LOCKS", "0");
    }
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

/// Git as GitDesk runs it: paths are taken literally and it never waits for typed input.
fn git_process(directory: &Path) -> Command {
    let mut command = process("git", directory);
    command.args(["--no-pager", "--literal-pathspecs"]);
    // Git for Windows stops at 260 characters unless told otherwise, and then cannot create
    // or even see a file whose path is longer.
    if cfg!(windows) {
        command.args(["-c", "core.longpaths=true"]);
    }
    command.env("GIT_TERMINAL_PROMPT", "0");
    command
}

/// The newest line Git reported while talking to a remote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transfer {
    pub text: String,
    pub percent: Option<u8>,
}

/// Shared between the thread running Git and the window that shows its progress.
pub type Progress = std::sync::Arc<std::sync::Mutex<Option<Transfer>>>;

pub fn latest(progress: &Progress) -> Option<Transfer> {
    progress.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn clear(progress: &Progress) {
    *progress.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Reads one report such as `Receiving objects:  45% (123/270), 1.20 MiB | 500 KiB/s`.
fn transfer_line(line: &[u8]) -> Option<Transfer> {
    let line = String::from_utf8_lossy(line);
    let text = line.split_whitespace().collect::<Vec<_>>().join(" ");
    let percent = text
        .split(' ')
        .find_map(|word| word.strip_suffix('%')?.parse().ok())
        .filter(|percent| *percent <= 100);
    (!text.is_empty()).then_some(Transfer { text, percent })
}

/// The process id of the transfer that is running, so the window can stop it. The window
/// runs one job at a time, so there is never more than one.
static TRANSFER: std::sync::Mutex<Option<u32>> = std::sync::Mutex::new(None);

fn running() -> std::sync::MutexGuard<'static, Option<u32>> {
    TRANSFER.lock().unwrap_or_else(|e| e.into_inner())
}

/// Stops the running transfer, if there is one. `transfer` then answers "Cancelled."
pub fn cancel() {
    let Some(id) = running().take() else {
        return;
    };
    // Git leaves the network to helper programs that keep waiting after Git itself is gone,
    // so they are ended with it: its process tree on Windows, its process group elsewhere.
    let (program, args) = if cfg!(windows) {
        ("taskkill", vec!["/T".into(), "/F".into(), "/PID".into(), id.to_string()])
    } else {
        ("kill", vec!["--".into(), format!("-{id}")])
    };
    let _ = process(program, &std::env::temp_dir()).args(args).output();
}

/// Runs a Git command that talks to a remote, publishing each progress report as it arrives.
/// `args` must include `--progress`, because Git stays quiet when no terminal is attached.
pub fn transfer(root: &Path, args: &[&str], progress: &Progress) -> Result<String> {
    let mut command = git_process(root);
    // Its own process group, which is what `cancel` ends.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = command
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("Could not start git. {error}"))?;
    *running() = Some(child.id());
    let mut stdout = child.stdout.take().expect("piped stdout");
    let stderr = child.stderr.take().expect("piped stderr");
    let outcome = std::thread::scope(|scope| {
        let output = scope.spawn(move || {
            let mut bytes = Vec::new();
            stdout.read_to_end(&mut bytes).map(|_| bytes)
        });
        // Finished lines end with \n and are kept for the error message. A counter that is
        // still running is redrawn with \r.
        let mut messages = String::new();
        let mut line = Vec::new();
        for byte in BufReader::new(stderr).bytes() {
            let byte = byte.map_err(|error| error.to_string())?;
            if !matches!(byte, b'\r' | b'\n') {
                line.push(byte);
                continue;
            }
            if let Some(report) = transfer_line(&line) {
                if byte == b'\n' && report.percent.is_none() && !report.text.ends_with("done.") {
                    messages.push_str(&report.text);
                    messages.push('\n');
                }
                *progress.lock().unwrap_or_else(|e| e.into_inner()) = Some(report);
            }
            line.clear();
        }
        messages.push_str(&String::from_utf8_lossy(&line));
        let status = child.wait().map_err(|error| error.to_string())?;
        let stdout = output
            .join()
            .map_err(|_| "Reading Git output failed.")?
            .map_err(|error| error.to_string())?;
        result(
            Output {
                status,
                stdout,
                stderr: messages.into_bytes(),
            },
            "git",
        )
    });
    // `cancel` empties the slot before it stops Git.
    if running().take().is_none() {
        return Err("Cancelled.".into());
    }
    outcome
}

pub fn run(program: &str, directory: &Path, args: &[&str]) -> Result<String> {
    let mut command = if program == "git" {
        git_process(directory)
    } else {
        process(program, directory)
    };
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

/// Local branches, remote branches and tags by short name, read in one Git call. Symbolic
/// refs such as `origin/HEAD` are left out.
fn ref_lists(root: &Path) -> Result<[Vec<String>; 3]> {
    const SPACES: [&str; 3] = ["refs/heads/", "refs/remotes/", "refs/tags/"];
    let format = "--format=%(refname)%09%(refname:short)%09%(symref)";
    let output = git(root, &[&["for-each-ref", format][..], &SPACES].concat())?;
    let mut lists = [Vec::new(), Vec::new(), Vec::new()];
    for line in output.lines() {
        let mut fields = line.split('\t');
        if let (Some(full), Some(name), Some("")) = (fields.next(), fields.next(), fields.next())
            && let Some(space) = SPACES.iter().position(|space| full.starts_with(space))
        {
            lists[space].push(name.to_owned());
        }
    }
    Ok(lists)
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
    const STATES: [(&str, &str); 6] = [
        ("rebase-merge", "Rebase"),
        ("rebase-apply", "Rebase"),
        ("MERGE_HEAD", "Merge"),
        ("CHERRY_PICK_HEAD", "Cherry-pick"),
        ("REVERT_HEAD", "Revert"),
        ("BISECT_LOG", "Bisect"),
    ];
    // One Git call answers with a line for each marker, in the order asked.
    let mut args = vec!["rev-parse"];
    for (marker, _) in STATES {
        args.extend(["--git-path", marker]);
    }
    let locations = git(root, &args).ok()?;
    locations
        .lines()
        .zip(STATES)
        .find_map(|(location, (_, label))| root.join(location).exists().then_some(label))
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
    // Git cannot start in a folder that is gone, and says so in the system's words.
    if !path.is_dir() {
        let name = path.file_name().unwrap_or(path.as_os_str());
        return Err(format!(
            "The folder {} no longer exists. Remove it from the list, or open another folder.",
            name.to_string_lossy()
        ));
    }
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
    let mut files = ChangedFiles::new(worktree_status(&status));
    files.count_lines(&root);
    let unpushed = if counts.0 > 0 {
        lines(git(&root, &["rev-list", "-n", "200", "@{upstream}..HEAD"])?)
            .into_iter()
            .collect()
    } else {
        HashSet::new()
    };
    let [local, remote, tags] = ref_lists(&root)?;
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
        files,
        unpushed,
        local,
        remote,
        tags,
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
    let mut child = git_process(root)
        .args(args)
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
    // Hunks and lines are staged by applying this text, which needs the usual a/ and b/
    // before each path whatever `diff.noprefix` and its relatives say.
    let mut args = vec![
        "diff",
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
        "--src-prefix=a/",
        "--dst-prefix=b/",
    ];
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
    apply_patch(root, patch, "--cached")
}

/// Removes a working-tree patch from the files on disk.
pub fn discard_patch(root: &Path, patch: &str) -> Result<String> {
    apply_patch(root, patch, "--reverse")
}

/// Runs a command that reads `input` on its standard input.
pub fn feed(mut command: Command, program: &str, input: &str) -> Result<String> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("Could not start {program}. {error}"))?;
    let write = child
        .stdin
        .take()
        .ok_or_else(|| format!("{program} did not accept input."))?
        .write_all(input.as_bytes());
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    let response = result(output, program)?;
    write.map_err(|e| e.to_string())?;
    Ok(response)
}

fn apply_patch(root: &Path, patch: &str, mode: &str) -> Result<String> {
    let mut command = git_process(root);
    command.args(["apply", mode, "--whitespace=nowarn", "-"]);
    feed(command, "git", patch)
}

/// Runs one Git command over many paths, a batch at a time so a large selection stays under
/// the operating system's command-line length limit.
fn for_paths<'a>(
    root: &Path,
    command: &[&str],
    paths: impl IntoIterator<Item = &'a str>,
) -> Result<String> {
    let paths: Vec<&str> = paths.into_iter().collect();
    for batch in paths.chunks(100) {
        git(root, &[command, &["--"], batch].concat())?;
    }
    Ok(String::new())
}

pub fn stage(root: &Path, paths: &[String]) -> Result<String> {
    for_paths(root, &["add"], paths.iter().map(String::as_str))
}

pub fn unstage(root: &Path, paths: &[String]) -> Result<String> {
    let command: &[&str] = if git(root, &["rev-parse", "--verify", "--quiet", "HEAD"]).is_ok() {
        &["restore", "--staged"]
    } else {
        &["rm", "--cached", "-r", "-f"]
    };
    for_paths(root, command, paths.iter().map(String::as_str))
}

/// Throws away the working-tree side of each file. Staged content is kept.
/// Copies the working tree and the index into a hidden ref before throwing changes away, so
/// GitDesk can put them back. shortcut: `git stash create` cannot include untracked files, so
/// a discard of untracked files stays without a backup; upgrade when that has to survive too.
/// A clean worktree answers with nothing, and then there is nothing to protect.
pub fn backup(root: &Path) -> Result<Option<String>> {
    // A file rewritten back to its committed content leaves a stale index entry, and
    // `git stash create` then exits 1 with nothing to say, which would block the discard.
    git(root, &["update-index", "-q", "--refresh"])?;
    let created = git(root, &["stash", "create"])?.trim().to_owned();
    if created.is_empty() {
        return Ok(None);
    }
    git(root, &["update-ref", "refs/gitdesk/undo", &created])?;
    Ok(Some(created))
}

pub fn discard(root: &Path, files: &[FileChange]) -> Result<String> {
    let paths = |untracked: bool| {
        files
            .iter()
            .filter(move |file| (file.index == '?') == untracked)
            .map(|file| file.path.as_str())
    };
    backup(root)?;
    for_paths(root, &["clean", "-f"], paths(true))?;
    for_paths(root, &["restore", "--worktree"], paths(false))
}

/// Puts each file back as the last commit has it, throwing away its staged changes and any
/// unstaged edits with them. A file the commit would add has nothing to go back to, so it
/// is deleted.
pub fn discard_staged(root: &Path, files: &[FileChange]) -> Result<String> {
    let paths = |added: bool| {
        files
            .iter()
            .filter(move |file| (file.index == 'A') == added)
            .map(|file| file.path.as_str())
    };
    backup(root)?;
    for_paths(root, &["rm", "--quiet", "-f"], paths(true))?;
    for_paths(root, &["restore", "--staged", "--worktree"], paths(false))
}

/// The `.gitignore` line that matches exactly this repository-relative path.
pub fn ignore_pattern(path: &str) -> String {
    let mut pattern = String::from("/");
    for character in path.chars() {
        if matches!(character, '\\' | '*' | '?' | '[' | ']') {
            pattern.push('\\');
        }
        pattern.push(character);
    }
    if pattern.ends_with(' ') {
        pattern.insert(pattern.len() - 1, '\\');
    }
    pattern
}

pub fn ignore(root: &Path, pattern: &str) -> Result<String> {
    let file = root.join(".gitignore");
    let mut rules = match std::fs::read_to_string(&file) {
        Ok(rules) => rules,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(format!("Could not read .gitignore. {error}")),
    };
    if !rules.is_empty() && !rules.ends_with('\n') {
        rules.push('\n');
    }
    rules.push_str(pattern);
    rules.push('\n');
    std::fs::write(&file, rules).map_err(|error| format!("Could not update .gitignore. {error}"))?;
    Ok(format!("Added {pattern} to .gitignore."))
}

/// Names who last changed every line of one file, one blame row per line.
pub fn blame(root: &Path, path: &str) -> Result<String> {
    Ok(format_blame(&git(
        root,
        &["blame", "--porcelain", "--", path],
    )?))
}

/// The report of a finished bisect, naming the commit that introduced the trouble. Newer Git
/// puts the marked side in quotes; older spellings without them stay covered too.
pub fn first_bad_commit(output: &str) -> Option<&str> {
    const SUFFIXES: [&str; 3] = [
        " is the first bad commit",
        " is the first 'bad' commit",
        " is the first \"bad\" commit",
    ];
    output.lines().find_map(|line| {
        SUFFIXES
            .iter()
            .find_map(|suffix| line.strip_suffix(suffix))
            .map(str::trim_start)
    })
}

/// Fits text into a column: cut longer text, pad shorter to it.
fn fit(text: &str, width: usize) -> String {
    let mut fitted: String = text.chars().take(width).collect();
    let pad = width - fitted.chars().count();
    fitted.push_str(&" ".repeat(pad));
    fitted
}

/// Days since the Unix epoch to a UTC date, without a calendar dependency.
fn blame_date(epoch: i64) -> String {
    let days = epoch.div_euclid(86_400);
    // The civil-date algorithm of Howard Hinnant: the year 0 starts on March 1st, so February
    // sits inside the leap rule of the era, and an era is 400 years.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = era as i64 * 400 + yoe as i64 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Turns `git blame --porcelain` output into readable rows: the date, then the commit, then
/// its author, then the line. The columns stay narrow so the line itself keeps the room.
/// Git names the author and time once for each commit, so a later block of the same commit
/// takes them from the first.
fn format_blame(output: &str) -> String {
    use std::collections::HashMap;
    let mut rows = Vec::new();
    let mut sha = String::new();
    let mut commits: HashMap<String, (&str, i64)> = HashMap::new();
    for line in output.lines() {
        if let Some(content) = line.strip_prefix('\t') {
            let (author, epoch) = commits.get(&sha).copied().unwrap_or_default();
            rows.push(format!(
                "{} {} {} {}",
                blame_date(epoch),
                fit(&sha[..7.min(sha.len())], 7),
                // Wide enough for Git's own "Not Committed Yet".
                fit(author, 17),
                content,
            ));
        } else {
            // A block header for a new commit: the raw line number makes the columns.
            if line.split(' ').next().map(str::len) == Some(40) {
                sha = line[..40].to_owned();
            }
            if let Some(name) = line.strip_prefix("author ") {
                commits.entry(sha.clone()).or_default().0 = name;
            }
            if let Some(seconds) = line.strip_prefix("author-time ") {
                commits.entry(sha.clone()).or_default().1 = seconds.parse().unwrap_or_default();
            }
        }
    }
    if rows.is_empty() {
        // An empty file blames to nothing, and a truncated blame still names every line it has.
        String::new()
    } else {
        let mut out = rows.join("\n");
        out.push('\n');
        out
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

/// Checks out the branch of a pull request on `origin`. A branch of this repository is
/// switched to as itself, so pushing updates the pull request. A branch from a fork becomes
/// the local branch `pr/<number>`.
pub fn checkout_pull_request(
    root: &Path,
    number: &str,
    head: &str,
    same_repository: bool,
) -> Result<String> {
    if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
        return Err("That is not a pull request number.".into());
    }
    if same_repository {
        git(root, &["fetch", "origin", "--", head])?;
        return git(root, &["switch", "--", head])
            .or_else(|_| git(root, &["switch", "--track", &format!("origin/{head}")]));
    }
    let branch = format!("pr/{number}");
    git(root, &["fetch", "origin", &format!("pull/{number}/head")])?;
    if git(root, &["switch", "-c", &branch, "FETCH_HEAD"]).is_ok() {
        return Ok(String::new());
    }
    // The branch is there from an earlier checkout: move to it and take the new commits.
    git(root, &["switch", "--", &branch])?;
    git(root, &["merge", "--ff-only", "FETCH_HEAD"])
}

/// Points `origin` at a newly created repository and pushes the current branch to it.
pub fn publish(root: &Path, url: &str) -> Result<String> {
    git(root, &["remote", "add", "origin", "--", url])?;
    git(root, &["push", "--set-upstream", "origin", "HEAD"])
}

/// Splits a remote-tracking name such as `origin/feature/x` into its remote and branch.
pub fn remote_branch(root: &Path, branch: &str) -> Result<(String, String)> {
    let remotes = git(root, &["remote"])?;
    // Remote names may contain slashes, so the longest configured prefix owns the branch.
    remotes
        .lines()
        .filter_map(|remote| Some((remote, branch.strip_prefix(remote)?.strip_prefix('/')?)))
        .max_by_key(|(remote, _)| remote.len())
        .map(|(remote, name)| (remote.to_owned(), name.to_owned()))
        .ok_or_else(|| "This branch does not belong to a configured remote.".to_owned())
}

pub fn delete_remote_branch(root: &Path, branch: &str) -> Result<String> {
    let (remote, name) = remote_branch(root, branch)?;
    let reference = format!("refs/heads/{name}");
    git(root, &["push", "--delete", "--", &remote, &reference])
}

/// Pushes the current branch. `force` overwrites the upstream only if it has not moved since
/// the last fetch.
pub fn push_current(root: &Path, force: bool, progress: &Progress) -> Result<String> {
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
            let mut args = vec!["-c", "push.followTags=false", "push", "--progress"];
            if force {
                args.push("--force-with-lease");
            }
            args.extend(["--", remote, &refspec]);
            transfer(root, &args, progress)
        }
        (None, None) => {
            let refspec = format!("HEAD:refs/heads/{branch}");
            transfer(
                root,
                &[
                    "-c",
                    "push.followTags=false",
                    "push",
                    "--progress",
                    "--set-upstream",
                    "--",
                    "origin",
                    &refspec,
                ],
                progress,
            )
        }
        _ => Err(
            "This branch has an incomplete or local upstream. Choose a remote upstream in Git."
                .into(),
        ),
    }
}

/// Whether `git ls-files --unmerged -z` lists a version of the file for this side: stage 2
/// is the current branch, stage 3 the incoming one.
fn has_side(stages: &str, stage: u8) -> bool {
    let suffix = format!(" {stage}");
    stages.split_terminator('\0').any(|entry| {
        entry
            .split_once('\t')
            .is_some_and(|(header, _)| header.ends_with(&suffix))
    })
}

/// Makes a conflicted file what one side has. A side that deleted the file has no version
/// to check out, so taking it removes the file.
pub fn take_side(root: &Path, path: &str, incoming: bool) -> Result<String> {
    let stages = git(root, &["ls-files", "--unmerged", "-z", "--", path])?;
    if has_side(&stages, if incoming { 3 } else { 2 }) {
        let side = if incoming { "--theirs" } else { "--ours" };
        git(root, &["checkout", side, "--", path])
    } else {
        git(root, &["rm", "--quiet", "--", path])
    }
}

pub fn conflict_sides(root: &Path, path: &str) -> Result<(String, String)> {
    let stages = git(root, &["ls-files", "--unmerged", "-z", "--", path])?;
    let load = |stage: u8| -> Result<String> {
        if !has_side(&stages, stage) {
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

/// Lines of a conflicted file the window shows.
const WORKING_LINES: usize = 1200;

/// A conflicted file as it is on disk, with Git's conflict markers still in it.
#[derive(Default, PartialEq)]
pub struct WorkingCopy {
    /// The start of the file: at most `WORKING_LINES` lines and a preview's worth of bytes.
    pub text: String,
    /// Conflicts still marked in the whole file, not only in `text`.
    pub conflicts: usize,
    pub truncated: bool,
}

/// Which conflict marker a line is: `<` opens a conflict, `|` starts the common ancestor,
/// `=` divides the two sides and `>` closes it. Git writes each as seven characters at the
/// start of the line, followed by nothing or a space.
pub fn conflict_marker(line: &str) -> Option<char> {
    marker(line.as_bytes()).map(char::from)
}

fn marker(line: &[u8]) -> Option<u8> {
    let mark = *line.first()?;
    if !b"<|=>".contains(&mark) || line.len() < 7 || line[..7].iter().any(|byte| *byte != mark) {
        return None;
    }
    let rest = &line[7..];
    (rest.first() == Some(&b' ') || rest.iter().all(u8::is_ascii_whitespace)).then_some(mark)
}

/// Reads a conflicted file once, a line at a time: every line is counted, only the start of
/// the file is kept. A side that deleted the file leaves nothing on disk, which reads as empty.
pub fn working_copy(root: &Path, path: &str) -> WorkingCopy {
    let mut copy = WorkingCopy::default();
    let Ok(file) = std::fs::File::open(root.join(path)) else {
        return copy;
    };
    let mut reader = BufReader::new(file);
    let (mut line, mut kept, mut lines) = (Vec::new(), Vec::new(), 0);
    loop {
        line.clear();
        match reader.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        if marker(&line) == Some(b'<') {
            copy.conflicts += 1;
        }
        if copy.truncated {
            continue;
        }
        if lines == WORKING_LINES || kept.len() + line.len() > PREVIEW_BYTES {
            copy.truncated = true;
        } else {
            kept.extend_from_slice(&line);
            lines += 1;
        }
    }
    copy.text = String::from_utf8_lossy(&kept).into_owned();
    copy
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
    fn a_folder_that_is_gone_is_named_in_plain_words() {
        let gone = std::env::temp_dir().join(format!("gitdesk-gone-{}", std::process::id()));
        let error = snapshot(&gone).err().expect("no folder, no repository");
        assert!(error.starts_with("The folder gitdesk-gone-"), "{error}");
        assert!(error.contains("no longer exists"), "{error}");
    }
    #[test]
    fn a_conflicted_file_is_counted_whole_and_kept_only_in_part() {
        // Look-alikes in ordinary text are not markers.
        assert_eq!(conflict_marker("<<<<<<<< eight"), None);
        assert_eq!(conflict_marker("<<<<<<<HEAD"), None);
        assert_eq!(conflict_marker("======="), Some('='));
        assert_eq!(conflict_marker("=======\r"), Some('='));
        assert_eq!(conflict_marker(">>>>>>> topic"), Some('>'));
        assert_eq!(conflict_marker("|||||||"), Some('|'));

        let root = std::env::temp_dir().join(format!("gitdesk-working-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let conflict = "<<<<<<< HEAD\r\nours\r\n||||||| base\r\nold\r\n=======\r\ntheirs\r\n>>>>>>> topic\r\n";
        let long = format!("{conflict}{}{conflict}", "line\n".repeat(WORKING_LINES));
        std::fs::write(root.join("long.txt"), &long).unwrap();
        let copy = working_copy(&root, "long.txt");
        // The second conflict is past what is kept, and is still counted.
        assert_eq!(copy.conflicts, 2);
        assert!(copy.truncated);
        assert_eq!(copy.text.lines().count(), WORKING_LINES);

        std::fs::write(root.join("clean.txt"), "all resolved\n").unwrap();
        let copy = working_copy(&root, "clean.txt");
        assert_eq!((copy.conflicts, copy.truncated), (0, false));
        assert_eq!(copy.text, "all resolved\n");
        assert!(working_copy(&root, "deleted.txt") == WorkingCopy::default());
        std::fs::remove_dir_all(root).unwrap();
    }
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
    use super::{
        ChangedFiles, FileRow, Transfer, backup, first_bad_commit, fit, format_blame,
        ignore_pattern, transfer_line, worktree_status,
    };

    #[test]
    fn transfer_publishes_progress_and_returns_what_git_said_on_failure() {
        let root = std::env::temp_dir().join(format!("gitdesk-transfer-{}", std::process::id()));
        let source = root.join("source");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(source.join("file.txt"), "text").unwrap();
        let commit = [
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.com",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--quiet",
            "-m",
            "First",
        ];
        for args in [&["init", "--quiet"][..], &["add", "--", "file.txt"], &commit] {
            super::git(&source, args).unwrap();
        }
        // A file URL makes Git transfer a pack, as it does over the network.
        let url = |folder: &str| {
            let path = root.join(folder).to_str().unwrap().replace('\\', "/");
            format!("file:///{}", path.trim_start_matches('/'))
        };
        let progress = super::Progress::default();
        let clone = |from: &str, to: &str| {
            let args = ["clone", "--progress", "--", &url(from), to];
            super::transfer(&root, &args, &progress)
        };
        clone("source", "copy").unwrap();
        assert!(root.join("copy").join("file.txt").is_file());
        assert!(super::latest(&progress).is_some());
        assert!(clone("missing", "none").unwrap_err().contains("missing"));

        // A server that accepts the connection and never answers: the transfer waits for
        // good, until it is cancelled.
        let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/none.git", silent.local_addr().unwrap());
        let (done, waiting) = std::sync::mpsc::channel();
        let (folder, progress) = (root.clone(), progress.clone());
        std::thread::spawn(move || {
            let args = ["clone", "--progress", "--", &address, "stuck"];
            let _ = done.send(super::transfer(&folder, &args, &progress));
        });
        // Long enough for Git to hand the connection to its helper program.
        std::thread::sleep(std::time::Duration::from_secs(2));
        super::cancel();
        let ended = waiting.recv_timeout(std::time::Duration::from_secs(30));
        assert_eq!(ended.expect("the transfer did not stop"), Err("Cancelled.".into()));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A new repository that can commit, with one committed file.
    fn repository(name: &str, file: &str, text: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!("gitdesk-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join(file), text).unwrap();
        for args in [
            &["init", "--quiet", "--initial-branch=main"][..],
            &["config", "user.name", "Test"],
            &["config", "user.email", "test@example.com"],
            &["config", "commit.gpgsign", "false"],
            &["config", "core.autocrlf", "false"],
            &["add", "--", file],
            &["commit", "--quiet", "-m", "First"],
        ] {
            super::git(&root, args).unwrap();
        }
        root
    }

    #[test]
    fn blame_names_the_day_and_author_of_every_line() {
        let porcelain = [
            "9a8b7c6d5e4f3a2b1c0f9e8d7c6b5a4f3e2d1c00 1 1 1",
            "author Jarvis095",
            "author-time 1709164800",
            "author-tz +0000",
            "summary Fix the widget",
            "\tfirst line",
            "1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e 2 2 1",
            "author Someone Else",
            "author-time 1709251200",
            "\tsecond line",
            "9a8b7c6d5e4f3a2b1c0f9e8d7c6b5a4f3e2d1c00 3 3 1",
            "\tthird line",
        ]
        .join("\n");
        let rows = format_blame(&porcelain);
        // 1709164800 seconds is 2024-02-29. The third line belongs to the first commit again,
        // which Git does not describe twice, and must not take the second commit's author.
        let (first, second) = (fit("Jarvis095", 17), fit("Someone Else", 17));
        assert_eq!(
            rows,
            format!(
                "2024-02-29 9a8b7c6 {first} first line\n2024-03-01 1b2c3d4 {second} second line\n2024-02-29 9a8b7c6 {first} third line\n"
            )
        );
    }

    #[test]
    fn a_finished_bisect_names_the_culprit() {
        let report = [
            "9a8b7c6d5e4f3a2b1c0f9e8d7c6b5a4f3e2d1c00 is the first bad commit",
            "commit 9a8b7c6d5e4f3a2b1c0f9e8d7c6b5a4f3e2d1c00",
        ]
        .join("\n");
        assert_eq!(
            first_bad_commit(&report),
            Some("9a8b7c6d5e4f3a2b1c0f9e8d7c6b5a4f3e2d1c00")
        );
        // Newer Git marks the side it named.
        assert_eq!(
            first_bad_commit("b1b335e6dc191e88e1e04c1a2ff3729d16a9b8ea is the first 'bad' commit"),
            Some("b1b335e6dc191e88e1e04c1a2ff3729d16a9b8ea")
        );
        assert_eq!(first_bad_commit("still walking"), None);
    }

    #[test]
    fn a_backup_ref_is_not_created_when_there_is_nothing_to_save() {
        let root = repository("backup", "notes.txt", "a\n");
        std::fs::write(root.join("notes.txt"), "a\nb\n").unwrap();
        let backed = backup(&root).unwrap();
        assert!(backed.is_some(), "{backed:?}");
        // Back to what the last commit holds: nothing to back up, though the index is stale.
        std::fs::write(root.join("notes.txt"), "a\n").unwrap();
        assert_eq!(backup(&root).unwrap(), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn one_line_is_staged_alone_whatever_prefix_the_user_set() {
        let root = repository("line", "notes.txt", "a\nb\nc\n");
        super::git(&root, &["config", "diff.noprefix", "true"]).unwrap();
        std::fs::write(root.join("notes.txt"), "a\nB\nc\nd\n").unwrap();
        let file = super::FileChange {
            path: "notes.txt".into(),
            index: ' ',
            work_tree: 'M',
        };
        let diff = super::diff(&root, &file, false, false).unwrap().text;
        let (header, hunk) = diff.split_at(diff.find("@@").unwrap());
        // The hunk reads " a", "-b", "+B", " c", "+d"; the last line is the one staged.
        let patch = super::line_patch(header, hunk, 4).unwrap();
        super::stage_patch(&root, &patch).unwrap();
        let staged = super::git(&root, &["show", ":notes.txt"]).unwrap();
        assert_eq!(staged, "a\nb\nc\nd\n");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn discarding_deletes_new_files_and_keeps_what_is_staged() {
        let root = repository("discard", "kept.txt", "first\n");
        std::fs::write(root.join("kept.txt"), "staged\n").unwrap();
        super::git(&root, &["add", "--", "kept.txt"]).unwrap();
        std::fs::write(root.join("kept.txt"), "edited\n").unwrap();
        std::fs::write(root.join("new.txt"), "new\n").unwrap();
        std::fs::write(root.join("other.txt"), "not chosen\n").unwrap();
        let change = |path: &str, index, work_tree| super::FileChange {
            path: path.into(),
            index,
            work_tree,
        };
        super::discard(&root, &[change("kept.txt", 'M', 'M'), change("new.txt", '?', '?')]).unwrap();
        assert_eq!(std::fs::read_to_string(root.join("kept.txt")).unwrap(), "staged\n");
        assert!(!root.join("new.txt").exists());
        assert!(root.join("other.txt").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn discarding_staged_files_goes_back_to_the_last_commit() {
        let root = repository("staged", "kept.txt", "first\n");
        let git = |args: &[&str]| super::git(&root, args);
        let change = |path: &str, index, work_tree| super::FileChange {
            path: path.into(),
            index,
            work_tree,
        };
        // A staged edit with a further unstaged one, and a file the commit would add.
        std::fs::write(root.join("kept.txt"), "staged\n").unwrap();
        std::fs::write(root.join("new.txt"), "new\n").unwrap();
        git(&["add", "--", "kept.txt", "new.txt"]).unwrap();
        std::fs::write(root.join("kept.txt"), "edited\n").unwrap();
        std::fs::write(root.join("other.txt"), "not chosen\n").unwrap();
        super::discard_staged(&root, &[change("kept.txt", 'M', 'M'), change("new.txt", 'A', ' ')])
            .unwrap();
        assert_eq!(std::fs::read_to_string(root.join("kept.txt")).unwrap(), "first\n");
        assert!(!root.join("new.txt").exists());
        assert_eq!(git(&["status", "--porcelain"]).unwrap(), "?? other.txt\n");
        // A staged deletion comes back.
        git(&["rm", "--quiet", "--", "kept.txt"]).unwrap();
        super::discard_staged(&root, &[change("kept.txt", 'D', ' ')]).unwrap();
        assert_eq!(std::fs::read_to_string(root.join("kept.txt")).unwrap(), "first\n");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_file_with_a_path_past_260_characters_is_restored() {
        let root = repository("long", "kept.txt", "first
");
        let git = |args: &[&str]| super::git(&root, args).unwrap();
        let path = ["a", "b", "c", "d"].map(|part| part.repeat(60)).join("/") + "/file.txt";
        let blob = git(&["hash-object", "-w", "--", "kept.txt"]);
        let entry = format!("100644,{},{path}", blob.trim());
        git(&["update-index", "--add", "--cacheinfo", &entry]);
        git(&["commit", "--quiet", "-m", "Long"]);
        let file = super::FileChange {
            path: path.clone(),
            index: ' ',
            work_tree: 'D',
        };
        super::discard(&root, &[file]).unwrap();
        assert_eq!(std::fs::read_to_string(root.join(&path)).unwrap(), "first
");
        assert_eq!(git(&["status", "--porcelain"]), "");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn taking_the_side_that_deleted_a_file_removes_it() {
        let root = repository("sides", "file.txt", "first\n");
        let git = |args: &[&str]| super::git(&root, args);
        git(&["switch", "--quiet", "-c", "removal"]).unwrap();
        git(&["rm", "--quiet", "--", "file.txt"]).unwrap();
        git(&["commit", "--quiet", "-m", "Remove"]).unwrap();
        git(&["switch", "--quiet", "main"]).unwrap();
        std::fs::write(root.join("file.txt"), "changed\n").unwrap();
        git(&["commit", "--quiet", "-am", "Change"]).unwrap();
        assert!(git(&["merge", "removal"]).is_err());
        // The current branch has a version, and taking it leaves the conflict to be marked.
        super::take_side(&root, "file.txt", false).unwrap();
        assert_eq!(std::fs::read_to_string(root.join("file.txt")).unwrap(), "changed\n");
        // The incoming branch deleted the file.
        super::take_side(&root, "file.txt", true).unwrap();
        assert!(!root.join("file.txt").exists());
        assert_eq!(git(&["status", "--porcelain"]).unwrap(), "D  file.txt\n");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn transfer_lines_give_text_and_percent() {
        let report = |text: &str, percent| {
            Some(Transfer {
                text: text.into(),
                percent,
            })
        };
        assert_eq!(
            transfer_line(b"Receiving objects:  45% (123/270), 1.20 MiB | 500.00 KiB/s"),
            report(
                "Receiving objects: 45% (123/270), 1.20 MiB | 500.00 KiB/s",
                Some(45)
            )
        );
        assert_eq!(
            transfer_line(b"remote: Compressing objects: 100% (2/2), done."),
            report("remote: Compressing objects: 100% (2/2), done.", Some(100))
        );
        assert_eq!(
            transfer_line(b" ! [rejected]        main -> main (fetch first)"),
            report("! [rejected] main -> main (fetch first)", None)
        );
        assert_eq!(transfer_line(b"  "), None);
    }

    #[test]
    fn ignore_patterns_are_anchored_and_match_literally() {
        assert_eq!(ignore_pattern("target/debug.log"), "/target/debug.log");
        assert_eq!(ignore_pattern("notes [v2]*.txt "), r"/notes \[v2\]\*.txt\ ");
    }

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
