//! The links github.com writes for GitHub Desktop, `x-github-client://openRepo/<address>`, and
//! making this GitDesk the program the system opens them with.

use crate::{git::Result, github};
use std::path::PathBuf;

/// The scheme of the links.
pub const SCHEME: &str = "x-github-client";

/// What a link asks for: a repository on github.com, and in it a branch or a pull request.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Link {
    /// `owner/name` on github.com.
    pub slug: String,
    pub branch: Option<String>,
    /// The pull request's number.
    pub pr: Option<String>,
}

/// Reads a link, or nothing when it is not one GitDesk follows: an `openRepo` link to a
/// github.com repository, with a branch name Git accepts and a pull request number.
/// shortcut: the `filepath` a link may carry is not followed; GitHub Desktop shows that file
/// in the file manager, which GitDesk can add when github.com is seen sending one.
pub fn parse(link: &str) -> Option<Link> {
    let rest = after(link, "x-github-client://openrepo/")?;
    let rest = rest.split('#').next().unwrap_or(rest);
    let (address, query) = rest.split_once('?').unwrap_or((rest, ""));
    let mut link = Link {
        slug: github::slug(&decode(address, false)?)?,
        ..Link::default()
    };
    for pair in query.split('&').filter(|pair| !pair.is_empty()) {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        let value = Some(decode(value, true)?).filter(|value| !value.is_empty());
        match key {
            "branch" => link.branch = value,
            "pr" => link.pr = value,
            _ => {}
        }
    }
    let number = link.pr.as_deref().is_none_or(|pr| pr.bytes().all(|b| b.is_ascii_digit()));
    let branch = link.branch.as_deref().is_none_or(branch_name);
    (number && branch).then_some(link)
}

/// Whether `text` is a link with GitDesk's scheme, followed or not.
pub fn is_link(text: &str) -> bool {
    after(text, SCHEME).is_some_and(|rest| rest.starts_with(':'))
}

fn after<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let (head, tail) = text.split_at_checked(prefix.len())?;
    head.eq_ignore_ascii_case(prefix).then_some(tail)
}

/// Undoes the percent-encoding of a link's part. A control character is refused, since no
/// address, branch or number holds one.
fn decode(text: &str, plus_is_space: bool) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.bytes();
    while let Some(byte) = rest.next() {
        bytes.push(match byte {
            b'%' => {
                let digits = [rest.next()?, rest.next()?];
                u8::from_str_radix(std::str::from_utf8(&digits).ok()?, 16).ok()?
            }
            b'+' if plus_is_space => b' ',
            byte => byte,
        });
    }
    let text = String::from_utf8(bytes).ok()?;
    (!text.chars().any(char::is_control)).then_some(text)
}

/// Whether Git takes `name` as a branch name, by the rules of `git check-ref-format --branch`.
fn branch_name(name: &str) -> bool {
    !name.starts_with('-')
        && !name.ends_with('.')
        && name != "@"
        && !["..", "@{", "//"].iter().any(|bad| name.contains(bad))
        && !name.chars().any(|c| c.is_whitespace() || "~^:?*[\\".contains(c))
        && name.split('/').all(|part| {
            !part.is_empty() && !part.starts_with('.') && !part.ends_with(".lock")
        })
}

/// The first of `roots` with a remote on the github.com repository `slug`.
pub fn find(roots: &[PathBuf], slug: &str) -> Option<PathBuf> {
    roots
        .iter()
        .find(|root| {
            let urls = crate::git::git(root, &["config", "--get-regexp", r"^remote\..*\.url$"]);
            urls.is_ok_and(|urls| {
                urls.lines()
                    .filter_map(|line| line.split_once(' '))
                    .filter_map(|(_, url)| github::slug(url))
                    .any(|found| found.eq_ignore_ascii_case(slug))
            })
        })
        .cloned()
}

/// Whether this GitDesk is the program the system opens the links with.
pub fn caught() -> bool {
    let (Some(now), Some(ours)) = (system::handler(), system::ours()) else {
        return false;
    };
    now.eq_ignore_ascii_case(&ours)
}

/// Makes this GitDesk the program the system opens the links with, and keeps the one that
/// opened them before, to hand them back to.
pub fn catch() -> Result<()> {
    if !caught() {
        if let Some(before) = system::handler() {
            crate::settings_write("links-before", &before)?;
        }
        system::take()?;
    }
    crate::settings_write("links", "on")
}

/// Hands the links back to the program that opened them before GitDesk took them.
pub fn release() -> Result<()> {
    if caught() {
        let before = crate::settings_read("links-before");
        system::give(Some(before.trim()).filter(|before| !before.is_empty()))?;
    }
    crate::settings_write("links-before", "")?;
    crate::settings_write("links", "off")
}

/// Takes the links unless the user handed them back. GitHub Desktop takes them back each
/// time it starts.
pub fn renew() -> bool {
    if crate::settings_read("links").trim() != "off" {
        let _ = catch();
    }
    caught()
}

#[cfg(windows)]
mod system {
    use crate::git::Result;
    use windows::{
        Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegDeleteTreeW, RegGetValueW},
        core::{HSTRING, PCWSTR},
    };

    const KEY: &str = r"Software\Classes\x-github-client";
    const COMMAND: &str = r"Software\Classes\x-github-client\shell\open\command";

    /// The command Windows runs for the links.
    pub fn handler() -> Option<String> {
        let key = HSTRING::from(COMMAND);
        let read = |data: Option<*mut core::ffi::c_void>, size: &mut u32| unsafe {
            RegGetValueW(HKEY_CURRENT_USER, &key, PCWSTR::null(), RRF_RT_REG_SZ, None, data, Some(size))
        };
        let mut size = 0;
        read(None, &mut size).ok().ok()?;
        let mut text = vec![0u16; size as usize / 2];
        read(Some(text.as_mut_ptr().cast()), &mut size).ok().ok()?;
        let text = String::from_utf16_lossy(&text);
        Some(text.trim_end_matches('\0').to_owned())
    }

    pub fn ours() -> Option<String> {
        let program = std::env::current_exe().ok()?;
        Some(format!("\"{}\" \"%1\"", program.display()))
    }

    fn set(key: &str, name: Option<&str>, value: &str) -> Result<()> {
        crate::set_user_registry(key, name, value)
            .map_err(|error| format!("Windows did not take GitDesk for these links. {error}"))
    }

    pub fn take() -> Result<()> {
        let command = ours().ok_or("GitDesk could not find its own program file.")?;
        set(KEY, None, "URL:x-github-client")?;
        set(KEY, Some("URL Protocol"), "")?;
        set(COMMAND, None, &command)
    }

    pub fn give(before: Option<&str>) -> Result<()> {
        match before {
            Some(command) => set(COMMAND, None, command),
            None => unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(KEY)) }
                .ok()
                .map_err(|error| format!("Windows kept GitDesk for these links. {error}")),
        }
    }
}

#[cfg(target_os = "macos")]
mod system {
    use crate::git::Result;
    use std::ffi::{c_char, c_void};

    type CFStringRef = *const c_void;
    const UTF8: u32 = 0x0800_0100;

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringCreateWithBytes(
            allocator: *const c_void,
            bytes: *const u8,
            length: isize,
            encoding: u32,
            external: u8,
        ) -> CFStringRef;
        fn CFStringGetCString(string: CFStringRef, buffer: *mut c_char, size: isize, encoding: u32) -> u8;
        fn CFRelease(object: *const c_void);
    }

    #[link(name = "CoreServices", kind = "framework")]
    unsafe extern "C" {
        fn LSCopyDefaultHandlerForURLScheme(scheme: CFStringRef) -> CFStringRef;
        fn LSSetDefaultHandlerForURLScheme(scheme: CFStringRef, bundle: CFStringRef) -> i32;
    }

    fn string(text: &str) -> CFStringRef {
        unsafe { CFStringCreateWithBytes(std::ptr::null(), text.as_ptr(), text.len() as isize, UTF8, 0) }
    }

    /// The bundle id of the app macOS opens the links with.
    pub fn handler() -> Option<String> {
        unsafe {
            let scheme = string(super::SCHEME);
            let found = LSCopyDefaultHandlerForURLScheme(scheme);
            CFRelease(scheme);
            if found.is_null() {
                return None;
            }
            let mut buffer = [0 as c_char; 256];
            let copied = CFStringGetCString(found, buffer.as_mut_ptr(), buffer.len() as isize, UTF8);
            CFRelease(found);
            (copied != 0).then(|| std::ffi::CStr::from_ptr(buffer.as_ptr()).to_string_lossy().into_owned())
        }
    }

    pub fn ours() -> Option<String> {
        Some(crate::APP_ID.to_owned())
    }

    /// macOS takes this only for an app whose Info.plist names the scheme.
    fn set(bundle: &str) -> Result<()> {
        let status = unsafe {
            let (scheme, bundle) = (string(super::SCHEME), string(bundle));
            let status = LSSetDefaultHandlerForURLScheme(scheme, bundle);
            CFRelease(scheme);
            CFRelease(bundle);
            status
        };
        match status {
            0 => Ok(()),
            status => Err(format!("macOS did not take GitDesk for these links (error {status}).")),
        }
    }

    pub fn take() -> Result<()> {
        set(crate::APP_ID)
    }

    /// With no app before GitDesk there is none to hand the links to, and GitDesk keeps them.
    pub fn give(before: Option<&str>) -> Result<()> {
        before.map_or(Ok(()), set)
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod system {
    use crate::git::Result;
    use std::path::PathBuf;

    const ENTRY: &str = "io.github.Jarvis095.GitDesk-links.desktop";
    const KIND: &str = "x-scheme-handler/x-github-client";

    fn xdg_mime(args: &[&str]) -> Result<String> {
        let output = std::process::Command::new("xdg-mime")
            .args(args)
            .output()
            .map_err(|error| format!("Could not start xdg-mime. {error}"))?;
        if !output.status.success() {
            return Err(format!("xdg-mime failed. {}", String::from_utf8_lossy(&output.stderr).trim()));
        }
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    }

    fn applications() -> Option<PathBuf> {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::home_dir().map(|home| home.join(".local/share")))
            .map(|data| data.join("applications"))
    }

    /// The desktop entry the system opens the links with.
    pub fn handler() -> Option<String> {
        xdg_mime(&["query", "default", KIND]).ok().filter(|entry| !entry.is_empty())
    }

    pub fn ours() -> Option<String> {
        Some(ENTRY.to_owned())
    }

    pub fn take() -> Result<()> {
        let program = std::env::current_exe().map_err(|error| error.to_string())?;
        let program = program.to_str().unwrap_or_default();
        // shortcut: a program path that needs escaping in a desktop entry is refused; escape
        // it by the entry's quoting rules if one turns up.
        if program.is_empty() || program.contains(['"', '`', '$', '\\', '%', '\n']) {
            return Err("GitDesk's program path cannot be written in a desktop entry.".into());
        }
        let folder = applications().ok_or("No folder for applications was found.")?;
        std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
        let entry = format!(
            "[Desktop Entry]\nType=Application\nName=GitDesk\nExec=\"{program}\" %u\nNoDisplay=true\nMimeType={KIND};\n"
        );
        std::fs::write(folder.join(ENTRY), entry).map_err(|error| error.to_string())?;
        xdg_mime(&["default", ENTRY, KIND]).map(|_| ())
    }

    pub fn give(before: Option<&str>) -> Result<()> {
        if let Some(folder) = applications() {
            let _ = std::fs::remove_file(folder.join(ENTRY));
        }
        before.map_or(Ok(()), |entry| xdg_mime(&["default", entry, KIND]).map(|_| ()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_links_github_com_writes() {
        let link = |text| parse(text);
        assert_eq!(
            link("x-github-client://openRepo/https://github.com/octo/demo"),
            Some(Link { slug: "octo/demo".into(), ..Link::default() })
        );
        assert_eq!(
            link("x-github-client://openRepo/https://github.com/octo/demo.git?branch=feature%2Fexport&pr=12"),
            Some(Link {
                slug: "octo/demo".into(),
                branch: Some("feature/export".into()),
                pr: Some("12".into()),
            })
        );
        // Other hosts, other actions, odd branch names and numbers, and control characters are refused.
        for refused in [
            "x-github-client://openRepo/https://gitlab.com/octo/demo",
            "x-github-client://oauth?code=1&state=2",
            "x-github-client://openLocalRepo/C:/demo",
            "x-github-client://openRepo/https://github.com/octo/demo?branch=a..b",
            "x-github-client://openRepo/https://github.com/octo/demo?branch=-x",
            "x-github-client://openRepo/https://github.com/octo/demo?branch=a%20b",
            "x-github-client://openRepo/https://github.com/octo/demo?branch=x.lock",
            "x-github-client://openRepo/https://github.com/octo/demo?pr=12a",
            "x-github-client://openRepo/https://github.com/octo/demo?branch=a%0Ab",
            "https://github.com/octo/demo",
        ] {
            assert_eq!(link(refused), None, "{refused}");
        }
        assert!(is_link("X-GitHub-Client://anything") && !is_link("C:\\repos\\demo"));
    }

    #[test]
    fn finds_the_repository_with_a_remote_on_the_link_s_repository() {
        let root = std::env::temp_dir().join(format!("gitdesk-links-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        crate::git::git(&root, &["init", "--quiet"]).unwrap();
        crate::git::git(&root, &["remote", "add", "upstream", "git@github.com:Octo/Demo.git"]).unwrap();
        let roots = [root.join("missing"), root.clone()];
        assert_eq!(find(&roots, "octo/demo"), Some(root.clone()));
        assert_eq!(find(&roots, "octo/other"), None);
        let _ = std::fs::remove_dir_all(root);
    }
}
