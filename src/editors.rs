//! Finds code editors installed on this machine and opens files and folders in them.

use std::{
    env, fs,
    path::{Path, PathBuf},
    rc::Rc,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Editor {
    pub name: String,
    pub path: PathBuf,
}

/// Menu name, command looked up on `PATH`, program locations below the Windows install folders
/// (`*` stands for one folder name), and macOS application name. An empty field means the editor
/// does not come in that form.
type Known = (
    &'static str,
    &'static str,
    &'static [&'static str],
    &'static str,
);

macro_rules! jetbrains {
    ($name:literal, $command:literal) => {
        (
            $name,
            $command,
            &[
                concat!("JetBrains\\*\\bin\\", $command, "64.exe"),
                concat!("*\\bin\\", $command, "64.exe"),
            ],
            $name,
        )
    };
}

const KNOWN: &[Known] = &[
    (
        "Visual Studio Code",
        "code",
        &["Microsoft VS Code\\Code.exe"],
        "Visual Studio Code",
    ),
    (
        "VS Code Insiders",
        "code-insiders",
        &["Microsoft VS Code Insiders\\Code - Insiders.exe"],
        "Visual Studio Code - Insiders",
    ),
    ("VSCodium", "codium", &["VSCodium\\VSCodium.exe"], "VSCodium"),
    ("Cursor", "cursor", &["cursor\\Cursor.exe"], "Cursor"),
    ("Windsurf", "windsurf", &["Windsurf\\Windsurf.exe"], "Windsurf"),
    (
        "Antigravity",
        "antigravity",
        &["Antigravity\\Antigravity.exe"],
        "Antigravity",
    ),
    ("Zed", "zed", &["Zed\\Zed.exe"], "Zed"),
    ("Zed", "zeditor", &[], ""),
    (
        "Sublime Text",
        "subl",
        &["Sublime Text\\sublime_text.exe"],
        "Sublime Text",
    ),
    (
        "Visual Studio",
        "",
        &[
            "Microsoft Visual Studio\\*\\Enterprise\\Common7\\IDE\\devenv.exe",
            "Microsoft Visual Studio\\*\\Professional\\Common7\\IDE\\devenv.exe",
            "Microsoft Visual Studio\\*\\Community\\Common7\\IDE\\devenv.exe",
        ],
        "",
    ),
    ("Xcode", "", &[], "Xcode"),
    (
        "Android Studio",
        "android-studio",
        &["Android\\Android Studio\\bin\\studio64.exe"],
        "Android Studio",
    ),
    jetbrains!("IntelliJ IDEA", "idea"),
    jetbrains!("PyCharm", "pycharm"),
    jetbrains!("WebStorm", "webstorm"),
    jetbrains!("RustRover", "rustrover"),
    jetbrains!("CLion", "clion"),
    jetbrains!("GoLand", "goland"),
    jetbrains!("Rider", "rider"),
    jetbrains!("PhpStorm", "phpstorm"),
    jetbrains!("RubyMine", "rubymine"),
    // The free editions' and some Toolbox installs' macOS application names.
    ("IntelliJ IDEA", "", &[], "IntelliJ IDEA CE"),
    ("IntelliJ IDEA", "", &[], "IntelliJ IDEA Ultimate"),
    ("PyCharm", "", &[], "PyCharm CE"),
    ("PyCharm", "", &[], "PyCharm Community Edition"),
    ("PyCharm", "", &[], "PyCharm Professional Edition"),
    ("Nova", "nova", &[], "Nova"),
    ("BBEdit", "bbedit", &[], "BBEdit"),
];

/// The match for `pattern` below `root` whose folder name sorts last, which is the newest
/// version when several are installed side by side.
fn installed(root: &Path, pattern: &str) -> Option<PathBuf> {
    let Some((before, after)) = pattern.split_once('*') else {
        let path = root.join(pattern);
        return path.is_file().then_some(path);
    };
    fs::read_dir(root.join(before))
        .ok()?
        .flatten()
        .map(|folder| folder.path().join(after.trim_start_matches('\\')))
        .filter(|path| path.is_file())
        .max()
}

fn on_path(command: &str) -> Option<PathBuf> {
    let extensions: &[&str] = if cfg!(windows) {
        &["exe", "cmd", "bat"]
    } else {
        &[""]
    };
    env::split_paths(&env::var_os("PATH").filter(|_| !command.is_empty())?)
        .filter(|folder| folder.is_absolute())
        .flat_map(|folder| {
            extensions
                .iter()
                .map(move |extension| folder.join(command).with_extension(extension))
        })
        .find(|path| path.is_file())
}

/// Every known editor found in its usual install location or on `PATH`.
pub fn detect() -> Vec<Editor> {
    let folder = |variable: &str, below: &str| {
        env::var_os(variable).map(|path| PathBuf::from(path).join(below))
    };
    let roots: Vec<PathBuf> = if cfg!(windows) {
        [
            folder("LOCALAPPDATA", "Programs"),
            folder("LOCALAPPDATA", ""),
            folder("ProgramFiles", ""),
            folder("ProgramFiles(x86)", ""),
        ]
        .into_iter()
        .flatten()
        .collect()
    } else if cfg!(target_os = "macos") {
        [Some("/Applications".into()), folder("HOME", "Applications")]
            .into_iter()
            .flatten()
            .collect()
    } else {
        Vec::new()
    };
    let mut found: Vec<Editor> = Vec::new();
    for &(name, command, windows, mac) in KNOWN {
        if found.iter().any(|editor| editor.name == name) {
            continue;
        }
        let application = roots.iter().find_map(|root| {
            if cfg!(windows) {
                windows.iter().find_map(|pattern| installed(root, pattern))
            } else {
                let bundle = root.join(format!("{mac}.app"));
                (!mac.is_empty() && bundle.is_dir()).then_some(bundle)
            }
        });
        if let Some(path) = application.or_else(|| on_path(command)) {
            found.push(Editor {
                name: name.to_owned(),
                path,
            });
        }
    }
    found
}

/// The editors offered in menus: the chosen one first when it was picked by hand, then every
/// detected editor.
pub fn list(chosen: Option<&Path>, found: &[Editor]) -> Rc<[Editor]> {
    let custom = chosen
        .filter(|path| !found.iter().any(|editor| editor.path == *path))
        .map(|path| Editor {
            name: path
                .file_stem()
                .unwrap_or(path.as_os_str())
                .to_string_lossy()
                .into_owned(),
            path: path.to_owned(),
        });
    custom.into_iter().chain(found.iter().cloned()).collect()
}

/// Opens `target`, a file or a folder, in the editor.
pub fn open(editor: &Path, directory: &Path, target: &Path) -> Result<(), String> {
    let is = |extension: &str| editor.extension().is_some_and(|found| found == extension);
    let mut command = if cfg!(target_os = "macos") && is("app") {
        let mut open = crate::git::process("open", directory);
        open.arg("-a").arg(editor);
        open
    } else if cfg!(target_os = "macos") {
        // Found on the PATH the user's shell sets, as `code` or `zed` is.
        crate::git::process(&editor.to_string_lossy(), directory)
    } else {
        std::process::Command::new(editor)
    };
    #[cfg(windows)]
    if is("cmd") || is("bat") {
        use std::os::windows::process::CommandExt;
        // A launcher script would otherwise flash a console window.
        command.creation_flags(0x08000000);
    }
    command
        .current_dir(directory)
        .arg(target)
        .spawn()
        .map(drop)
        .map_err(|error| format!("Could not open editor. {error}"))
}

#[cfg(test)]
mod tests {
    use super::installed;
    use std::fs;

    #[test]
    fn install_patterns_match_plain_paths_and_the_newest_versioned_folder() {
        let root = std::env::temp_dir().join(format!("gitdesk-editors-{}", std::process::id()));
        for program in [
            "Zed/Zed.exe",
            "JetBrains/IDEA 2024.3/bin/idea64.exe",
            "JetBrains/IDEA 2025.1/bin/idea64.exe",
            "JetBrains/PyCharm 2025.2/bin/pycharm64.exe",
        ] {
            let path = root.join(program);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "").unwrap();
        }
        let found = |pattern: &str| installed(&root, &pattern.replace('/', "\\"));
        let expected = |path: &str| Some(root.join(path));
        if cfg!(windows) {
            assert_eq!(found("Zed/Zed.exe"), expected("Zed/Zed.exe"));
            assert_eq!(
                found("JetBrains/*/bin/idea64.exe"),
                Some(root.join("JetBrains\\IDEA 2025.1").join("bin\\idea64.exe"))
            );
            assert_eq!(found("*/bin/idea64.exe"), None);
            assert_eq!(found("Cursor/Cursor.exe"), None);
        }
        fs::remove_dir_all(&root).unwrap();
    }
}
