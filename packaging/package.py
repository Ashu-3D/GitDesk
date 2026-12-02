"""Build a native GitDesk installer on the host that built its executable.

Installers are signed when these are set, and left unsigned otherwise:
  Windows: WINDOWS_CERTIFICATE (a .pfx file), WINDOWS_CERTIFICATE_PASSWORD, and SIGNTOOL when
    signtool.exe is not on PATH. WINDOWS_TIMESTAMP_URL picks another timestamp server.
  macOS: MACOS_SIGNING_IDENTITY (a Developer ID Application identity in the keychain),
    MACOS_INSTALLER_IDENTITY (Developer ID Installer), and MACOS_NOTARY_PROFILE (a profile saved
    with `xcrun notarytool store-credentials`) to notarize and staple the package.
"""

import json
import os
from pathlib import Path
import plistlib
import shutil
from string import Template
import subprocess
import sys
import tempfile


ROOT = Path(__file__).resolve().parents[1]
DIST = ROOT / "dist"
APP_ID = "io.github.Jarvis095.GitDesk"


def run(*args, **kwargs):
    return subprocess.run(args, check=True, **kwargs)


def write_notices(metadata):
    notices = ROOT / "target/ThirdPartyNotices.txt"
    with notices.open("w", encoding="utf-8") as output:
        for crate in sorted(metadata["packages"], key=lambda p: (p["name"], p["version"])):
            if not crate["source"]:
                continue
            folder = Path(crate["manifest_path"]).parent
            print(f"\n{crate['name']} {crate['version']} — {crate['license'] or 'see license file'}", file=output)
            documents = set()
            for path in folder.iterdir():
                if path.name.lower().startswith(("license", "licence", "copying", "notice", "copyright")):
                    if path.is_dir():
                        documents.update(p for p in path.rglob("*") if p.is_file())
                    else:
                        documents.add(path)
            if crate["license_file"]:
                documents.add(folder / crate["license_file"])
            for path in sorted(documents):
                data = path.read_bytes()
                if b"\0" not in data:
                    print(path.name, data.decode("utf-8", errors="replace"), sep="\n", file=output)
    return notices


def sign_windows(path):
    certificate = os.environ.get("WINDOWS_CERTIFICATE")
    if not certificate:
        return
    tool = os.environ.get("SIGNTOOL") or shutil.which("signtool.exe")
    if not tool:
        raise RuntimeError("Set SIGNTOOL to signtool.exe from the Windows SDK to sign GitDesk.")
    run(tool, "sign", "/f", certificate, "/p", os.environ.get("WINDOWS_CERTIFICATE_PASSWORD", ""),
        "/fd", "SHA256", "/td", "SHA256",
        "/tr", os.environ.get("WINDOWS_TIMESTAMP_URL", "http://timestamp.digicert.com"), path)


# The gitdesk command on macOS: opens a folder, the current one by default, or a github.com
# address in a new GitDesk window.
MACOS_COMMAND = """#!/bin/sh
target="${1:-.}"
if [ -d "$target" ]; then target="$(cd "$target" && pwd)"; fi
exec open -n -b %s --args "$target"
""" % APP_ID


def windows(binary, arch, version):
    compiler = shutil.which("ISCC.exe")
    if not compiler:
        for key in ("ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"):
            if key in os.environ:
                for location in ("Inno Setup 6", "Programs/Inno Setup 6"):
                    candidate = Path(os.environ[key]) / location / "ISCC.exe"
                    if candidate.is_file():
                        compiler = str(candidate)
                        break
            if compiler:
                break
    if not compiler:
        raise RuntimeError("Install Inno Setup 6 to build the Windows wizard.")
    install_arch = "arm64" if arch == "arm64" else "x64compatible"
    sign_windows(binary)
    run(compiler, "/Qp", f"/DAppVersion={version}", f"/DAssetArch={arch}",
        f"/DInstallArch={install_arch}", f"/DBinaryPath={binary}", "packaging/windows.iss")
    sign_windows(DIST / f"gitdesk-windows-{arch}-setup.exe")


def macos(binary, arch, version, notices):
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        # The application sits alone in the package's root, so the package can be analysed.
        root = work / "root"
        app = root / "GitDesk.app"
        contents = app / "Contents"
        executable = contents / "MacOS/gitdesk"
        resources = contents / "Resources"
        executable.parent.mkdir(parents=True)
        resources.mkdir()
        shutil.copy2(binary, executable)
        font_licenses = sorted((ROOT / "assets/fonts").glob("*-OFL.txt"))
        for license_file in (ROOT / "LICENSE", *font_licenses, notices):
            shutil.copy2(license_file, resources)
        icons = work / "GitDesk.iconset"
        icons.mkdir()
        for size in (16, 32, 128, 256, 512):
            for scale in (1, 2):
                pixels = str(size * scale)
                suffix = "@2x" if scale == 2 else ""
                run("sips", "-z", pixels, pixels, "packaging/gitdesk.png", "--out",
                    icons / f"icon_{size}x{size}{suffix}.png", stdout=subprocess.DEVNULL)
        run("iconutil", "-c", "icns", icons, "-o", resources / "GitDesk.icns")
        with (contents / "Info.plist").open("wb") as info:
            plistlib.dump({
                "CFBundleIdentifier": APP_ID,
                "CFBundleName": "GitDesk",
                "CFBundleDisplayName": "GitDesk",
                "CFBundleExecutable": "gitdesk",
                "CFBundleIconFile": "GitDesk.icns",
                "CFBundlePackageType": "APPL",
                "CFBundleVersion": version,
                "CFBundleShortVersionString": version,
                "LSApplicationCategoryType": "public.app-category.developer-tools",
                # github.com's Open with GitHub Desktop links; Settings makes GitDesk their app.
                "CFBundleURLTypes": [{
                    "CFBundleURLName": "GitHub Desktop links",
                    "CFBundleURLSchemes": ["x-github-client"],
                }],
                "CFBundleInfoDictionaryVersion": "6.0",
                "CFBundleDevelopmentRegion": "en",
                "NSHumanReadableCopyright": "Copyright © GitDesk contributors. MIT License.",
                "NSHighResolutionCapable": True,
                # Lets a Mac with two graphics processors stay on the integrated one.
                "NSSupportsAutomaticGraphicsSwitching": True,
            }, info)
        identity = os.environ.get("MACOS_SIGNING_IDENTITY")
        if identity:
            run("codesign", "--force", "--options", "runtime", "--timestamp", "--sign", identity, app)
        else:
            run("codesign", "--force", "--sign", "-", app)
        run("codesign", "--verify", "--strict", app)
        # The package's script puts the gitdesk command in /usr/local/bin.
        scripts = work / "scripts"
        scripts.mkdir()
        (scripts / "postinstall").write_text(
            "#!/bin/sh\nmkdir -p /usr/local/bin\ncat > /usr/local/bin/gitdesk <<'EOF'\n"
            + MACOS_COMMAND + "EOF\nchmod 755 /usr/local/bin/gitdesk\n", encoding="utf-8")
        (scripts / "postinstall").chmod(0o755)
        # Installer otherwise updates whatever copy of GitDesk it finds first, such as one in
        # Downloads or a build folder, and leaves the copy in Applications as it was.
        components = work / "components.plist"
        run("pkgbuild", "--analyze", "--root", root, components)
        with components.open("rb") as file:
            bundles = plistlib.load(file)
        for bundle in bundles:
            bundle["BundleIsRelocatable"] = False
        with components.open("wb") as file:
            plistlib.dump(bundles, file)
        component = work / "GitDesk.pkg"
        run("pkgbuild", "--root", root, "--component-plist", components,
            "--install-location", "/Applications", "--scripts", scripts,
            "--identifier", APP_ID, "--version", version, component)
        package = DIST / f"gitdesk-macos-{arch}.pkg"
        installer_identity = os.environ.get("MACOS_INSTALLER_IDENTITY")
        signing = ["--sign", installer_identity] if installer_identity else []
        run("productbuild", *signing, "--package", component, package)
        notary = os.environ.get("MACOS_NOTARY_PROFILE")
        if notary:
            run("xcrun", "notarytool", "submit", package, "--keychain-profile", notary, "--wait")
            run("xcrun", "stapler", "staple", package)
        expanded = work / "expanded"
        run("pkgutil", "--expand-full", package, expanded)
        installed = next(expanded.rglob("GitDesk.app/Contents/MacOS/gitdesk"))
        if installed.read_bytes() != executable.read_bytes():
            raise RuntimeError("The macOS installer contains a different executable.")


def linux(binary, arch, version):
    run("desktop-file-validate", "packaging/io.github.Jarvis095.GitDesk.desktop")
    manifest = Template((ROOT / "packaging/nfpm.yml").read_text(encoding="utf-8"))
    config = ROOT / "target/nfpm.yml"
    config.write_text(manifest.substitute(
        APP_VERSION=version,
        PACKAGE_ARCH="amd64" if arch == "x86_64" else "arm64",
        BINARY_PATH=binary.relative_to(ROOT).as_posix(),
    ), encoding="utf-8")
    for package_type, extension in (("deb", "deb"), ("rpm", "rpm"), ("archlinux", "pkg.tar.zst")):
        output = DIST / f"gitdesk-linux-{arch}.{extension}"
        run("nfpm", "package", "--config", config, "--packager", package_type, "--target", output)


def main():
    os.chdir(ROOT)
    target = sys.argv[1]
    arch = {"x86_64": "x86_64", "aarch64": "arm64"}[target.split("-")[0]]
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", target]))
    package = next(p for p in metadata["packages"] if p["id"] == metadata["resolve"]["root"])
    version = package["version"]
    binary = ROOT / "target" / target / "release" / ("gitdesk.exe" if os.name == "nt" else "gitdesk")
    if not binary.is_file():
        raise FileNotFoundError(binary)
    DIST.mkdir(exist_ok=True)
    notices = write_notices(metadata)
    if sys.platform == "win32":
        windows(binary, arch, version)
    elif sys.platform == "darwin":
        macos(binary, arch, version, notices)
    elif sys.platform == "linux":
        linux(binary, arch, version)
    else:
        raise ValueError(f"Unsupported build host: {sys.platform}")


if __name__ == "__main__":
    main()
