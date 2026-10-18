#!/usr/bin/env python3
"""Build the Windows installer, Herdr-VERSION-TARGET-setup.exe, with NSIS.

The installer carries the same files as the .zip from package-windows.py
(ofa.exe, the licenses, the notices) plus ofa.ico, installs for the current user
only, and adds a Start menu shortcut and an uninstaller. NSIS (`makensis`) runs on
Windows and on Linux, so the installer can be built either way; install it
with `choco install nsis` or `apt-get install nsis`.
"""
import argparse
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "scripts/release/windows/ofa-installer.nsi"
ICON = ROOT / "assets/icons/ofa.ico"
TARGETS = ("x86_64-pc-windows-msvc", "aarch64-pc-windows-msvc")
LICENSES = ("LICENSE", "NOTICE", "assets/icons/LICENSE-octicons",
            "crates/herdr-protocol/LICENSE-APACHE", "crates/herdr-protocol/NOTICE.md",
            "crates/ofa/SOUND-NOTICE.md")


def four_part(version):
    """YYYYMMDD.COUNTER as the four numbers a Windows file version holds."""
    date, counter = version.split(".")
    if int(counter) > 65535:
        raise ValueError("The release counter does not fit a Windows file version")
    return f"{date[:4]}.{int(date[4:])}.{counter}.0"


def package(version, target, binary, output_dir, notices, makensis="makensis"):
    if not re.fullmatch(r"[1-9][0-9]{7}\.[1-9][0-9]*", version):
        raise ValueError("Version must be YYYYMMDD.COUNTER (no v prefix, counter from 1, no leading zeros)")
    if target not in TARGETS:
        raise ValueError("Unsupported Windows target")
    if not binary.is_file() or not output_dir.is_dir():
        raise ValueError("Binary file and existing output directory required")
    if not notices.is_file() or not notices.stat().st_size:
        raise ValueError("Nonempty third-party notices file required")
    if not ICON.is_file():
        raise ValueError("assets/icons/ofa.ico is missing; run `just icons-raster`")
    tool = shutil.which(makensis)
    if tool is None:
        raise ValueError("makensis (NSIS) is not installed")
    output = output_dir.resolve() / f"Herdr-{version}-{target}-setup.exe"
    if output.exists() or output.is_symlink():
        raise ValueError(f"Output already exists: {output}")
    with tempfile.TemporaryDirectory(prefix=".herdr-installer.", dir=output.parent) as scratch:
        stage = Path(scratch) / "stage"
        (stage / "licenses").mkdir(parents=True)
        shutil.copyfile(binary, stage / "ofa.exe")
        shutil.copyfile(ICON, stage / "ofa.ico")
        for source in LICENSES:
            shutil.copyfile(ROOT / source, stage / "licenses" / Path(source).name)
        shutil.copyfile(notices, stage / "licenses" / "THIRD-PARTY-NOTICES.txt")
        partial = Path(scratch) / "setup.exe"
        subprocess.run(
            [tool, "-V2", f"-DVERSION={version}", f"-DVERSION4={four_part(version)}",
             f"-DSTAGE={stage}", f"-DOUTFILE={partial}", str(SCRIPT)],
            check=True, stdout=subprocess.DEVNULL,
        )
        if not partial.is_file() or partial.stat().st_size == 0:
            raise ValueError("makensis wrote no installer")
        if output.exists() or output.is_symlink():
            raise ValueError(f"Output already exists: {output}")
        partial.replace(output)
    return output


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("version")
    parser.add_argument("target")
    parser.add_argument("binary", type=Path)
    parser.add_argument("output_dir", type=Path)
    parser.add_argument("notices", type=Path)
    parser.add_argument("--makensis", default="makensis")
    args = parser.parse_args()
    try:
        print(package(args.version, args.target, args.binary, args.output_dir, args.notices, args.makensis))
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        sys.exit(str(error))


if __name__ == "__main__":
    main()
