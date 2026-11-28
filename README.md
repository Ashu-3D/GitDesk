# GitDesk

An independent take on GitHub Desktop made in Rust with Zed’s GPUI. Review a change side by side, stage just the lines you want, and commit to your local repository.

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/changes-light.png">
  <img src="docs/changes-dark.png" alt="GitDesk showing staged and unstaged files beside a split diff with individual lines available to stage">
</picture>

## Install

Download the installer matching your operating system and processor from the [latest release](https://github.com/Jarvis095/GitDesk/releases/latest). Install [Git](https://git-scm.com/downloads) so GitDesk can work with your repositories.

| Platform | Installer | Where to open GitDesk |
| --- | --- | --- |
| Windows | Run the `.exe` setup for x86-64 or ARM64. Select the desktop shortcut if you want one. | Search **GitDesk** in Start. Right-click it to pin it to Start or the taskbar. |
| macOS | Open the `.pkg` for Apple silicon (ARM64) or Intel (x86-64) and follow Installer. | Open **GitDesk** in Applications or Spotlight. To pin it, use **Options → Keep in Dock** on its Dock icon. |
| Linux | Open the `.deb` (Debian/Ubuntu), `.rpm` (Fedora), or `.pkg.tar.zst` (Arch Linux) in your package installer. Choose x86-64 or ARM64 to match your machine. | Find **GitDesk** in the applications menu. GNOME and KDE offer pinning from the launcher. |

Linux packages can also be installed from the download directory with `sudo apt install ./gitdesk-linux-x86_64.deb`, `sudo dnf install ./gitdesk-linux-x86_64.rpm`, or `sudo pacman -U ./gitdesk-linux-x86_64.pkg.tar.zst`. On ARM64, use the file with `arm64` in its name.

Linux packages target glibc 2.39 or newer.

## Verify your download

GitDesk’s GitHub Actions workflow signs the installers and checksum file with Sigstore. Run the following command with the GitHub CLI, substituting the filename you downloaded.

```sh
gh attestation verify gitdesk-windows-x86_64-setup.exe --repo Jarvis095/GitDesk
```

Each release also includes `SHA256SUMS.txt` and the signature bundle, `gitdesk.sigstore.json`. Windows may show **Unknown publisher** because setup has no Authenticode publisher certificate. The macOS application is ad-hoc signed, and its installer is unnotarized.

## First commit

1. Choose **Open a folder** and select a Git working tree, or choose **Clone repository**.
2. Open **Changes**. Select a file to see its diff. Check its box to stage it, or select lines in a tracked text file to stage a smaller change.
3. Enter a commit summary and choose **Commit to** the current branch. Use **Repository actions** to push when you’re ready.

## More you can do

- Switch between split and unified diffs. Partially staged files have separate staged and working-tree rows.
- Browse commit history, inspect changed files, resolve merge conflicts, and manage branches, stashes, and worktrees.
- Browse and check out GitHub pull requests using the [GitHub CLI](https://cli.github.com/). Run `gh auth login` to connect an account. Git fetch, pull, and push use your configured Git credentials.
- Choose **Light**, **Dark**, or **System Default** in **Settings → Appearance**.

## Build from source

Install stable Rust and Git. On Windows, install Visual Studio C++ Build Tools and the Windows SDK, including `fxc.exe`. Set `GPUI_FXC_PATH` to its full path if GPUI cannot locate it. On macOS, install Xcode with its Metal toolchain. The [desktop build workflow](.github/workflows/build.yml) lists the Linux development packages and builds each target.

```sh
git clone https://github.com/Jarvis095/GitDesk.git
cd GitDesk
cargo run --locked --release
```

Pass a repository path to open it directly with `cargo run --locked --release -- /path/to/repository`. Run the test suite with `cargo test --locked`.

## License

GitDesk is available under the [MIT License](LICENSE). The bundled Instrument Sans font uses the [SIL Open Font License](assets/InstrumentSans-OFL.txt).
