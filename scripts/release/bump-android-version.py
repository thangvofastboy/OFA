#!/usr/bin/env python3
"""Raise the phone app's version in android/version.properties.

versionCode goes up by one and versionName's last number by one, so each
deploy's APK installs over the one before it. Prints the new version.

    python3 scripts/release/bump-android-version.py [PATH]
"""
import pathlib
import re
import sys

DEFAULT = pathlib.Path(__file__).resolve().parents[2] / "android" / "version.properties"


def bump(text):
    """`text` with both versions raised, and the new (name, code)."""
    name = re.search(r"^versionName=(\d+)\.(\d+)\.(\d+)[ \t]*$", text, re.M)
    code = re.search(r"^versionCode=(\d+)[ \t]*$", text, re.M)
    if not name or not code:
        raise ValueError("version.properties needs versionName=X.Y.Z and versionCode=N")
    major, minor, patch = (int(part) for part in name.groups())
    new_name = f"{major}.{minor}.{patch + 1}"
    new_code = int(code.group(1)) + 1
    text = text[: name.start()] + f"versionName={new_name}" + text[name.end():]
    code = re.search(r"^versionCode=(\d+)[ \t]*$", text, re.M)
    text = text[: code.start()] + f"versionCode={new_code}" + text[code.end():]
    return text, new_name, new_code


def main():
    path = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else DEFAULT
    text, name, code = bump(path.read_text())
    path.write_text(text)
    print(f"{name} ({code})")


if __name__ == "__main__":
    main()
