"""Build a native GitDesk installer on the host that built its executable."""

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
    run(compiler, "/Qp", f"/DAppVersion={version}", f"/DAssetArch={arch}",
        f"/DInstallArch={install_arch}", f"/DBinaryPath={binary}", "packaging/windows.iss")


def macos(binary, arch, version, notices):
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        app = work / "GitDesk.app"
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
                "NSHighResolutionCapable": True,
            }, info)
        run("codesign", "--force", "--sign", "-", app)
        run("codesign", "--verify", "--strict", app)
        package = DIST / f"gitdesk-macos-{arch}.pkg"
        run("productbuild", "--component", app, "/Applications", package)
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
