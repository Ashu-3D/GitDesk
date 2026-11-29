//! Finds a newer GitDesk on GitHub Releases. On Windows and macOS it also verifies and runs the
//! installer; Linux opens the release page, since its packages come from the system's tools.

use crate::git::{self, Result};
use std::{env::consts, fs, path::Path};

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
pub const RELEASES: &str = "https://github.com/Jarvis095/GitDesk/releases";
/// Whether this system installs updates from inside GitDesk.
pub const INSTALLS: bool = cfg!(any(windows, target_os = "macos"));
const REPOSITORY: &str = "Jarvis095/GitDesk";
const CHECKSUMS: &str = "SHA256SUMS.txt";

#[derive(Default)]
pub enum Status {
    #[default]
    Unchecked,
    Checking,
    Current,
    Available(String),
    Failed(String),
}

fn curl(directory: &Path, args: &[&str]) -> Result<String> {
    let mut command = vec!["--fail", "--silent", "--show-error", "--proto", "=https"];
    command.extend(args);
    git::run("curl", directory, &command).map_err(|error| {
        if error.starts_with("Could not start curl.") {
            "curl is unavailable. Install curl to check for updates.".to_owned()
        } else {
            format!("Could not reach GitHub. {error}")
        }
    })
}

fn numbers(version: &str) -> Vec<u32> {
    version
        .trim_start_matches('v')
        .split('.')
        .map_while(|part| part.parse().ok())
        .collect()
}

fn is_newer(tag: &str, current: &str) -> bool {
    numbers(tag) > numbers(current)
}

fn release_tag(redirect: &str) -> Option<&str> {
    let (_, tag) = redirect.trim().rsplit_once("/releases/tag/")?;
    (!tag.is_empty()
        && tag
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_')))
    .then_some(tag)
}

/// The tag of a release newer than this build, if GitHub has one.
pub fn check() -> Result<Option<String>> {
    // The latest-release page redirects to its tag, so no API token or JSON parser is needed.
    let redirect = curl(
        &std::env::temp_dir(),
        &[
            "--max-time",
            "30",
            "--head",
            "--output",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
            "--write-out",
            "%{redirect_url}",
            &format!("{RELEASES}/latest"),
        ],
    )?;
    let tag = release_tag(&redirect).ok_or("GitHub did not report a latest release.")?;
    Ok(is_newer(tag, CURRENT).then(|| tag.to_owned()))
}

fn checksum<'a>(sums: &'a str, asset: &str) -> Option<&'a str> {
    sums.lines().find_map(|line| {
        let (hash, name) = line.split_once(' ')?;
        (name.trim_start_matches([' ', '*']) == asset).then_some(hash)
    })
}

/// The SHA-256 digest in a hashing tool's report: the one line that starts with 64 hex digits.
fn digest(report: &str) -> Option<&str> {
    report
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .find(|word| word.len() == 64 && word.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

fn sha256(directory: &Path, file: &str) -> Result<String> {
    let (program, args) = if cfg!(windows) {
        ("certutil", ["-hashfile", file, "SHA256"])
    } else {
        ("shasum", ["-a", "256", file])
    };
    let output = git::process(program, directory)
        .args(args)
        .output()
        .map_err(|error| format!("Could not start {program}. {error}"))?;
    // certutil words its report in the Windows display language and code page, so the text
    // around the digest is not always UTF-8.
    digest(&String::from_utf8_lossy(&output.stdout))
        .map(str::to_owned)
        .ok_or_else(|| "Could not compute the checksum of the downloaded update.".to_owned())
}

/// Checks the installer against the Sigstore signature made by this repository's release
/// workflow. Without a signed-in GitHub CLI the release checksum is the only check.
fn verify_signature(directory: &Path, asset: &str) -> Result<()> {
    let verified = git::run(
        "gh",
        directory,
        &["attestation", "verify", asset, "--repo", REPOSITORY],
    );
    match verified {
        Ok(_) => Ok(()),
        Err(error)
            if error.starts_with("Could not start gh.") || error.contains("gh auth login") =>
        {
            Ok(())
        }
        Err(error) => Err(format!(
            "The update was not installed because its signature could not be verified. {error}"
        )),
    }
}

/// Runs the Windows setup without its wizard, then reopens GitDesk whether or not setup succeeded.
fn start_windows_setup(directory: &Path, installer: &Path) -> Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let executable = std::env::current_exe().map_err(|error| error.to_string())?;
        let folder = executable.parent().unwrap_or(directory);
        git::process("cmd", directory)
            .raw_arg(format!(
                r#"/d /s /c ""{}" /SILENT /NORESTART & start "" /d "{}" "{}"""#,
                installer.display(),
                folder.display(),
                executable.display()
            ))
            .spawn()
            .map_err(|error| format!("Could not start the installer. {error}"))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (directory, installer);
        Err("Windows setup cannot run on this system.".into())
    }
}

/// Installs the macOS package once the system has asked for an administrator's password, and
/// reopens GitDesk after this copy has quit.
/// shortcut: not run on a Mac from here, only type-checked; the release workflow installs the
/// same package with `installer`, so a failure there shows up first.
fn install_macos_package(package: &Path) -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        // The package's path goes in as an argument, so no quoting of it can go wrong.
        let script = [
            "on run argv",
            "do shell script \"/usr/sbin/installer -pkg \" & quoted form of item 1 of argv & \" -target /\" with administrator privileges",
            "end run",
        ];
        let mut command = git::process("osascript", package.parent().unwrap_or(Path::new("/")));
        for line in script {
            command.args(["-e", line]);
        }
        let output = command
            .arg(package)
            .output()
            .map_err(|error| format!("Could not start osascript. {error}"))?;
        if !output.status.success() {
            let said = String::from_utf8_lossy(&output.stderr);
            // -128 is AppleScript's own number for a cancelled prompt.
            return Err(if said.contains("-128") {
                "The update was not installed, because the password prompt was cancelled.".into()
            } else {
                format!("The update was not installed. {}", said.trim())
            });
        }
        let reopen = format!("sleep 2; open -b {}", crate::APP_ID);
        std::process::Command::new("/bin/sh")
            .args(["-c", &reopen])
            .spawn()
            .map_err(|error| format!("GitDesk was updated. Open it again. {error}"))?;
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = package;
        Err("A macOS package cannot be installed on this system.".into())
    }
}

/// Downloads the installer for `tag`, checks it against the release checksums and signature,
/// and starts it. The caller must quit so the installer can replace the running program.
pub fn install(tag: &str) -> Result<()> {
    let arch = match consts::ARCH {
        "x86_64" => "x86_64",
        "aarch64" => "arm64",
        other => return Err(format!("No GitDesk installer is published for {other}.")),
    };
    let asset = if cfg!(windows) {
        format!("gitdesk-windows-{arch}-setup.exe")
    } else if cfg!(target_os = "macos") {
        format!("gitdesk-macos-{arch}.pkg")
    } else {
        return Err("Install updates with your system's package manager.".into());
    };
    let directory = crate::config_dir()
        .ok_or("No per-user directory is available for the download.")?
        .join("update");
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
    for name in [CHECKSUMS, asset.as_str()] {
        curl(
            &directory,
            &[
                "--proto-redir",
                "=https",
                "--location",
                "--max-time",
                "300",
                "--output",
                name,
                &format!("{RELEASES}/download/{tag}/{name}"),
            ],
        )?;
    }
    let sums = fs::read_to_string(directory.join(CHECKSUMS)).map_err(|error| error.to_string())?;
    let expected = checksum(&sums, &asset)
        .ok_or_else(|| format!("Release {tag} lists no checksum for {asset}."))?;
    let installer = directory.join(&asset);
    if !sha256(&directory, &asset)?.eq_ignore_ascii_case(expected) {
        let _ = fs::remove_file(&installer);
        return Err("The downloaded update did not match its checksum and was deleted.".into());
    }
    if let Err(error) = verify_signature(&directory, &asset) {
        let _ = fs::remove_file(&installer);
        return Err(error);
    }
    if cfg!(windows) {
        start_windows_setup(&directory, &installer)
    } else {
        install_macos_package(&installer)
    }
}

#[cfg(test)]
mod tests {
    use super::{checksum, digest, is_newer, release_tag};

    #[test]
    fn digest_is_found_whatever_language_surrounds_it() {
        let hash = "84aec9b76b6c0a0c66647c7610559af49a553912e514379245d84859abd01908";
        let german = format!(
            "SHA256-Hash von setup.exe:\r\n{hash}\r\nCertUtil: -hashfile-Befehl wurde erfolgreich ausgef\u{fffd}hrt.\r\n"
        );
        assert_eq!(digest(&german), Some(hash));
        assert_eq!(digest(&format!("{hash}  setup.exe\n")), Some(hash));
        assert_eq!(digest("CertUtil: -hashfile command FAILED\r\n"), None);
        assert_eq!(digest(&format!("{}\n", &hash[..63])), None);
    }

    #[test]
    fn only_a_higher_release_number_is_an_update() {
        assert!(is_newer("v0.1.1", "0.1.0"));
        assert!(is_newer("v0.10.0", "0.9.9"));
        assert!(is_newer("v1.0", "0.9.9"));
        assert!(!is_newer("v0.1.0", "0.1.0"));
        assert!(!is_newer("v0.0.9", "0.1.0"));
        assert!(!is_newer("nightly", "0.1.0"));
    }

    #[test]
    fn release_tag_comes_from_the_redirect_and_rejects_other_text() {
        assert_eq!(
            release_tag("https://github.com/Jarvis095/GitDesk/releases/tag/v0.2.0\n"),
            Some("v0.2.0")
        );
        assert_eq!(
            release_tag("https://github.com/Jarvis095/GitDesk/releases"),
            None
        );
        assert_eq!(release_tag("https://x/releases/tag/v1/../../evil"), None);
        assert_eq!(release_tag(""), None);
    }

    #[test]
    fn checksum_matches_the_exact_asset_name() {
        let sums = "aa  gitdesk-linux-x86_64.deb\nbb *gitdesk-windows-x86_64-setup.exe\n";
        assert_eq!(
            checksum(sums, "gitdesk-windows-x86_64-setup.exe"),
            Some("bb")
        );
        assert_eq!(checksum(sums, "gitdesk-linux-x86_64.deb"), Some("aa"));
        assert_eq!(checksum(sums, "setup.exe"), None);
    }
}
