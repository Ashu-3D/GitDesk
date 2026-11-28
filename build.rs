use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=assets/gitdesk.rc");
    println!("cargo:rerun-if-changed=assets/gitdesk.ico");
    println!("cargo:rerun-if-env-changed=GPUI_FXC_PATH");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let compiler = env::var_os("GPUI_FXC_PATH")
        .map(PathBuf::from)
        .map(|path| path.with_file_name("rc.exe"))
        .filter(|path| path.is_file())
        .or_else(windows_sdk_resource_compiler)
        .unwrap_or_else(|| PathBuf::from("rc.exe"));
    let resource = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR")).join("gitdesk.res");
    let status = Command::new(&compiler)
        .arg("/nologo")
        .arg("/fo")
        .arg(&resource)
        .arg("assets/gitdesk.rc")
        .status()
        .unwrap_or_else(|error| {
            panic!(
                "Could not start {}. Install the Windows SDK. {error}",
                compiler.display()
            )
        });
    assert!(status.success(), "Could not compile the GitDesk icon.");
    println!("cargo:rustc-link-arg-bin=gitdesk={}", resource.display());
}

fn windows_sdk_resource_compiler() -> Option<PathBuf> {
    let architecture = match env::var("HOST").ok()?.split('-').next()? {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        "i686" => "x86",
        _ => return None,
    };
    let root = PathBuf::from(env::var_os("ProgramFiles(x86)")?).join("Windows Kits/10/bin");
    fs::read_dir(root)
        .ok()?
        .filter_map(|entry| {
            let version = entry.ok()?;
            let number = version
                .file_name()
                .to_str()?
                .split('.')
                .map(str::parse::<u32>)
                .collect::<Result<Vec<_>, _>>()
                .ok()?;
            let compiler = version.path().join(architecture).join("rc.exe");
            compiler.is_file().then_some((number, compiler))
        })
        .max_by(|(a, _), (b, _)| a.cmp(b))
        .map(|(_, path)| path)
}
