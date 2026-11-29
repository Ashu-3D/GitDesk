# GitDesk

A fast, native Git client for Windows, macOS and Linux, written in Rust with Zed’s GPUI. GitDesk keeps the GitHub Desktop habits you already know: review a change side by side, stage just the lines you want, commit, and push. It adds the tools GitHub Desktop leaves out.

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/changes-light.png">
  <img src="docs/changes-dark.png" alt="GitDesk showing a numbered list of changed files beside a split diff of a Rust file, its code colored by syntax, with the commit summary below the list">
</picture>

- [GitDesk and GitHub Desktop](#gitdesk-and-github-desktop)
- [Install](#install)
- [Getting started](#getting-started)
- [Features](#features)
- [Keyboard shortcuts](#keyboard-shortcuts)
- [Updates](#updates)
- [Build from source](#build-from-source)
- [Contact](#contact)
- [License](#license)

## GitDesk and GitHub Desktop

GitHub Desktop is a mature, widely used app, and GitDesk follows its layout on purpose. This is how the two compare, checked against GitHub Desktop’s documentation in November 2026.

### Where GitDesk goes further

| | GitDesk | GitHub Desktop |
| --- | --- | --- |
| How it is built | Native Rust app drawn on the GPU by GPUI | Electron app that bundles Chromium |
| Platforms | Windows, macOS and Linux, each for x86-64 and ARM64 | Windows and macOS; no official Linux release |
| Stashes | Any number of stashes, each listed, applied or dropped on its own | One set of stashed changes at a time |
| History | Optional branch graph beside the commit list | Commit list only |
| Changed files | Numbered rows with added and removed line counts for every file | File names only |
| Blame | **Show blame** lists the date, commit and author of every line of a file | Not available |
| Bisect | A guided search for the commit that broke something, answered with **Works here** and **Broken here** | Not available |
| Release integrity | Installers and checksums signed with Sigstore attestations, checked by the built-in updater | Code-signed installers |

GitDesk also uses the same Git credentials as fetch, pull and push for its GitHub sign-in, so there is one account to manage, and the GitHub CLI is not required.

### Where GitHub Desktop is ahead

| | GitHub Desktop | GitDesk |
| --- | --- | --- |
| Diffs | Syntax highlighting for more languages, and swipe, onion-skin and difference views of a changed image | Colors for comments, strings, numbers and keywords in common languages; a changed image shown before and after, side by side |
| Spellcheck | On every system, with unknown words underlined as you type | On Windows only, listed under the commit fields with a fix to click |
| New repositories | Every `.gitignore` template and license that GitHub offers, and a first commit made for you | A README, seven `.gitignore` starters and the MIT, Apache 2.0 and GNU GPL 3.0 licenses, left for you to commit |
| Opening from elsewhere | Links and the `github` command reach the window that is already open | Each link and each `gitdesk` command opens a new window |
| Installers | Code-signed and notarized | Not code-signed yet, so Windows and macOS warn the first time you open them |
| Track record | Years of releases and a large user base | A young project on its 1.0 release |

Both apps offer:

- Split and unified diffs that can widen to the whole file, staging of single lines, amend, co-authors, and a list of what changed inside a submodule.
- Undo, revert, cherry-pick, reset to a commit, and tags you can create and delete.
- Commits you drag to reorder them, onto one another to squash them, or onto a branch to cherry-pick them there. Shift selects commits in a row, shown as one diff; Ctrl picks any commits to cherry-pick or squash together.
- Emoji, `@mention` and `#issue` suggestions while you write a commit message.
- Worktrees you can create, open, rename and delete, a choice between bringing uncommitted work to another branch and leaving it behind, and a warning before a merge that will conflict.
- A fetch in the background, an offer to fork a repository you cannot push to, pull request lists with checks, desktop notifications for failed checks and pull request reviews, and GitHub Enterprise repositories.
- github.com’s **Open with GitHub Desktop** links, a command that opens a folder from a terminal, and updates that install themselves on Windows and macOS.
- An AI model that writes a commit message or suggests how to resolve a conflict: GitHub Desktop through Copilot, GitDesk through Claude with your own Anthropic API key.

## Install

Download the installer matching your operating system and processor from the [latest release](https://github.com/Jarvis095/GitDesk/releases/latest). Install [Git](https://git-scm.com/downloads) so GitDesk can work with your repositories.

| Platform | Installer | Where to open GitDesk |
| --- | --- | --- |
| Windows | Run the `.exe` setup for x86-64 or ARM64. Select the desktop shortcut if you want one. | Search **GitDesk** in Start. Right-click it to pin it to Start or the taskbar. |
| macOS | Open the `.pkg` for Apple silicon (ARM64) or Intel (x86-64) and follow Installer. | Open **GitDesk** in Applications or Spotlight. To pin it, use **Options → Keep in Dock** on its Dock icon. |
| Linux | Open the `.deb` (Debian/Ubuntu), `.rpm` (Fedora), or `.pkg.tar.zst` (Arch Linux) in your package installer. Choose x86-64 or ARM64 to match your machine. | Find **GitDesk** in the applications menu. GNOME and KDE offer pinning from the launcher. |

Linux packages can also be installed from the download directory with `sudo apt install ./gitdesk-linux-x86_64.deb`, `sudo dnf install ./gitdesk-linux-x86_64.rpm`, or `sudo pacman -U ./gitdesk-linux-x86_64.pkg.tar.zst`. On ARM64, use the file with `arm64` in its name. Linux packages target glibc 2.39 or newer.

### Verify your download

GitDesk’s GitHub Actions workflow signs the installers and checksum file with Sigstore. Run the following command with the GitHub CLI, substituting the filename you downloaded.

```sh
gh attestation verify gitdesk-windows-x86_64-setup.exe --repo Jarvis095/GitDesk
```

Each release also includes `SHA256SUMS.txt` and the signature bundle, `gitdesk.sigstore.json`. Windows may show **Unknown publisher** because setup has no Authenticode publisher certificate. The macOS application is ad-hoc signed, and its installer is unnotarized.

## Getting started

### Sign in to GitHub

The first time GitDesk opens, it asks you to sign in to GitHub. The account lists your pull requests, their checks and your repositories, and publishes new repositories.

- **Sign in with your browser** asks Git’s credential manager to sign you in. Git for Windows includes Git Credential Manager, which opens GitHub’s sign-in page. If you are already signed in for `git push`, GitDesk uses that sign-in without asking.
- **Use a token…** accepts a [personal access token](https://github.com/settings/tokens) with the `repo` scope. Use it where no credential manager can open a browser. GitDesk checks the token with GitHub and hands it to Git’s credential helper.
- **Skip for now** opens GitDesk without an account. Local repositories and other Git hosts work without signing in. Sign in later from **Settings → Accounts**.

GitDesk stores no password or token of its own. The sign-in lives in Git’s credential manager, shared with fetch, pull and push. If the GitHub CLI is already signed in, GitDesk uses that sign-in too. **Settings → Accounts → Sign out** removes the saved GitHub credential from Git.

### Make your first commit

1. Choose **Open a folder** and select a Git working tree, or choose **Clone repository** to clone from your GitHub account, a GitHub Enterprise host, or any URL.
2. Open **Changes**. Select a file to see its diff. Check its box to stage it, or select lines in a tracked text file to stage a smaller change.
3. Enter a commit summary and choose **Commit** to the current branch. The icon rail on the left switches between Repositories, Changes, History, Branches, Pull requests and Settings. Use **Push** in the top bar when you’re ready.

## Features

### Changes and commits

- Switch between split and unified diffs, and ignore whitespace changes. **Show whole file** shows every line of the file around its changes. A changed submodule lists the commits it gained and lost. Partially staged files have separate staged and working-tree rows.
- Diffs color the comments, strings, numbers and keywords of common programming languages. A changed image shows its before and after versions side by side.

  <picture>
    <source media="(prefers-color-scheme: light)" srcset="docs/image-light.png">
    <img src="docs/image-dark.png" alt="GitDesk showing a changed image: the old version and the new one next to each other, each with its size">
  </picture>

- Every changed file shows how many lines it adds and removes, and the list totals what is staged.
- Stage or discard a single hunk, or select individual lines to stage.
- Select several changed files to act on them together. <kbd>Ctrl</kbd>-click (<kbd>Cmd</kbd>-click on macOS) adds or removes one file, and <kbd>Shift</kbd>-click selects every file from the open one to the one you click. A selected file’s checkbox, **Include**, **Exclude**, and **Discard** then apply to the whole selection.
- Right-click a changed file, or choose **File actions**, to include or exclude it, discard its changes, add it to `.gitignore`, copy its path, or open it.
- Amend the last commit and add a co-author from **More options**.
- Type `:`, `@` or `#` in the commit summary or description, and GitDesk suggests GitHub’s emoji, the repository’s contributors, or its issues and pull requests. Click a suggestion to put it in. Suggestions need a GitHub sign-in and a github.com repository.
- On Windows, words the system spell checker does not know are listed under the commit fields, with a fix to click when the checker has one. Code in backticks, paths, mentions and CamelCase names are left alone.
- **Show blame**, in **File actions**, lists the date, commit and author of every line of a file.

  <picture>
    <source media="(prefers-color-scheme: light)" srcset="docs/blame-light.png">
    <img src="docs/blame-dark.png" alt="GitDesk blame view: each line of a file with its date, commit and author">
  </picture>

- GitDesk backs up your tracked files before every discard. **Restore last discarded changes**, in **Repository actions**, brings the latest backup back. New files that Git was not tracking yet are not in the backup.
- Resolve merge conflicts with both sides shown next to each other, then mark the file resolved and continue or abort the merge.
- GitDesk reloads the changed files when you return to its window.

### History and branches

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/history-light.png">
  <img src="docs/history-dark.png" alt="GitDesk History page: the commit list with pushed and unpushed commits, the branch path above the selected commit, and its diff with the two versions side by side">
</picture>

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/branches-light.png">
  <img src="docs/branches-dark.png" alt="GitDesk Branches page: local and remote branches, two worktrees and two stashes in one list">
</picture>

- Browse commit history with an optional branch graph, and inspect each commit’s files and diff in a split or unified view.
- Create a branch or tag from any commit, delete a tag, revert a commit, or undo the latest one.
- Reorder or squash commits that are not pushed yet by dragging them. Drop a commit on another to squash it into that one, or on the top or bottom edge of another to move it there. **Move up**, **Move down** and **Squash into previous commit** in **Commit actions** do the same from the keyboard. Uncommitted work is kept, staged as it was. If Git cannot replay the commits in the new order, nothing changes.
- With a GitHub sign-in, History shows each author’s GitHub picture beside the newest hundred pushed commits of a github.com repository.
- Hold Shift and click a second commit to select every commit between the two, or use **Also select previous commit** in **Commit actions**. GitDesk shows them as one change and can squash them into one commit.
- <kbd>Ctrl</kbd>-click (<kbd>Cmd</kbd>-click on macOS) adds a commit to the selection or takes it out. Commits that do not follow one another can be squashed or cherry-picked together, but have no single diff to show.
- **Cherry-pick onto** a branch in **Commit actions** switches to that branch and repeats the selected commits there. While you drag commits, the other local branches appear at the foot of the list: drop the commits on one to do the same. Uncommitted work stays on the branch you left, as a stash.
- After a merge, cherry-pick, rebase, squash or move, **Undo** in the status bar puts the branch back where it was and keeps your uncommitted work.
- Find the commit that broke something with **Find what broke (bisect)** in **Commit actions**. Start from a commit that is broken, click the last commit that worked, then answer **Works here** or **Broken here** for each commit GitDesk checks out until it names the culprit. Commit or stash your changes first.
- Create, rename, merge, squash and merge, rebase and delete branches, including remote branches. Before a merge, GitDesk says which files will conflict.
- Switching branches with uncommitted work asks whether to bring it along or leave it on the old branch as a stash.
- Save, apply and drop stashes, and create, open, rename and delete worktrees, from **Branches**.
- **Force push** appears only after a rebase or amend leaves your branch diverged from its upstream.

### GitHub

- See open pull requests for the repository, check one out, and open it on GitHub. Pull requests from forks are checked out too.
- See each pull request’s checks, with passed, failed and other results counted, and re-run failed workflow jobs.
- Publish a local repository to your GitHub account as a private repository.
- Open the repository, a branch, a commit or a new issue on GitHub.
- GitDesk tells you when checks fail on one of your open pull requests, and when someone approves, comments on or asks for changes to one. It looks every two minutes at the github.com repository it has open. While GitDesk is in front, the news goes to the status bar; otherwise it comes as a desktop notification. Turn this off in **Settings → Integrations**. On macOS the notification names Script Editor as its sender, and on Linux it needs `notify-send`.
- Turn on **GitHub links** in **Settings → Integrations** to have github.com’s **Open with GitHub Desktop** buttons open GitDesk. A link to a repository in your list opens it, then fetches and switches to the linked branch or selects the linked pull request. A link to any other repository fills in the clone form. GitHub Desktop takes these links back each time it starts, and GitDesk takes them again each time it starts while the setting is on. Turning it off hands them back to the app that had them before.
- GitHub Enterprise repositories are listed through the [GitHub CLI](https://cli.github.com/). Run `gh auth login --hostname <your host>` to connect one.

### Claude

GitDesk can ask Claude for help once you add an Anthropic API key in **Settings → Integrations**. Without a key, nothing is sent and the two buttons below are hidden.

- **Write with Claude**, under the commit fields, drafts the summary and description from the staged changes.
- **Resolve with Claude**, on a conflicted file, suggests a resolution, explains it, and asks before it rewrites the file. You still mark the file resolved yourself.
- The staged changes with the subjects of the last ten commits, or the conflicted file, go to Anthropic only when you choose one of these. Requests go to Claude Opus 5.5 and are billed to the key’s account; if that model declines one, Anthropic may answer it with another Claude model. The key is kept in Git’s credential helper, like the GitHub sign-in.

### Workspace

- Fetch, pull, push and clone show Git’s progress in the status bar while they run. GitDesk also fetches every ten minutes while nothing else is running, without asking for a password.
- When GitHub refuses a push because your account cannot write to the repository, GitDesk offers to fork it: the fork becomes `origin`, the original stays as `upstream`, and your branch is pushed to the fork.
- Drop a folder on the window to open it, or run `gitdesk <folder>` in a terminal; `gitdesk` alone opens the folder you are in on macOS. `gitdesk https://github.com/<owner>/<repository>` opens that repository as a link would. The Windows installer puts `gitdesk` on your PATH (open a new terminal after installing), the macOS package puts it in `/usr/local/bin`, and the Linux packages in `/usr/bin`.
- **Create new** can start a repository with a README, a `.gitignore` for its language and a license. The files are left in Changes for you to read and commit.
- GitDesk finds the code editors installed on your computer, including Visual Studio Code, Cursor, Windsurf, Zed, Sublime Text, Visual Studio, Xcode, Android Studio and the JetBrains IDEs. Each one gets an **Open in** entry in the file menu and in **Repository actions**. If yours is not listed, choose it in **Settings → Integrations**, where you also pick the editor the **Open in editor** shortcut uses.
- **Repository actions** opens the repository in a terminal or in your file manager.
- Choose **Light**, **Dark**, or **System Default** in **Settings → Appearance**.
- Screen readers on Windows can name and operate GitDesk’s buttons, tabs, checkboxes and text fields.

## Keyboard shortcuts

Use <kbd>Cmd</kbd> in place of <kbd>Ctrl</kbd> on macOS.

| Shortcut | Action |
| --- | --- |
| <kbd>Ctrl</kbd>+<kbd>1</kbd> / <kbd>Ctrl</kbd>+<kbd>2</kbd> | Changes / History |
| <kbd>Ctrl</kbd>+<kbd>T</kbd> / <kbd>Ctrl</kbd>+<kbd>B</kbd> | Repositories / Branches |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>N</kbd> | New branch |
| <kbd>Ctrl</kbd>+<kbd>P</kbd> / <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>P</kbd> / <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>T</kbd> | Push / Pull / Fetch |
| <kbd>Ctrl</kbd>+<kbd>R</kbd> | Create pull request |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>A</kbd> / <kbd>Ctrl</kbd>+<kbd>`</kbd> | Open in editor / terminal |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>F</kbd> / <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>G</kbd> | Show in file manager / View on GitHub |
| <kbd>Ctrl</kbd>+<kbd>,</kbd> | Settings |

## Updates

GitDesk checks GitHub Releases with `curl` when it starts. When a newer release exists, the **Settings** button at the foot of the icon rail is named **Settings • Update**.

On Windows and macOS, open **Settings → Updates** and choose **Download and install**. GitDesk downloads the installer, checks it against the release’s `SHA256SUMS.txt`, installs it, and reopens. macOS asks for an administrator’s password first, since the app lives in Applications. When the GitHub CLI is signed in, GitDesk also verifies the installer’s Sigstore signature and refuses an installer that fails. Without a signed-in GitHub CLI, the checksum is the only check, so the download is trusted as far as GitHub’s release page is.

On Linux, **Open download page** takes you to the release so you can install its package as described in [Install](#install).

## Build from source

Install stable Rust and Git. On Windows, install Visual Studio C++ Build Tools and the Windows SDK, including `fxc.exe`. Set `GPUI_FXC_PATH` to its full path if GPUI cannot locate it. On macOS, install Xcode with its Metal toolchain. The [desktop build workflow](.github/workflows/build.yml) lists the Linux development packages and builds each target.

```sh
git clone https://github.com/Jarvis095/GitDesk.git
cd GitDesk
cargo run --locked --release
```

Pass a repository path to open it directly with `cargo run --locked --release -- /path/to/repository`. Run the test suite with `cargo test --locked`.

`python3 packaging/package.py <target>` builds the installers for the system it runs on. It signs them when a certificate is configured; the variables it reads are listed at the top of [packaging/package.py](packaging/package.py).

## Contact

Questions, ideas and bug reports are welcome on Discord: **stark.jarvis**. You can also [open an issue](https://github.com/Jarvis095/GitDesk/issues).

## License

GitDesk is available under the [MIT License](LICENSE). The bundled Archivo and Spline Sans Mono fonts use the SIL Open Font License; each licence is in [assets/fonts](assets/fonts). The rail icons are from [Lucide](https://lucide.dev) under the ISC License.
