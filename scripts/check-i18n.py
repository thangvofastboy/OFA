#!/usr/bin/env python3
"""Checks the interface translations of crates/herdr-vgui.

Every string literal passed to `tr(`, `trf(` or `trk(` must have an entry in
crates/herdr-vgui/src/i18n/vi/*.tsv whose placeholders match. A key listed in
two files must translate the same way in both.

    python3 scripts/check-i18n.py            # check, exit 1 on problems
    python3 scripts/check-i18n.py --missing  # print missing keys as TSV stubs
    python3 scripts/check-i18n.py --unused   # also list table keys no code uses
    python3 scripts/check-i18n.py PATH...    # only scan these sources
"""
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
SOURCE = ROOT / "crates" / "herdr-vgui" / "src"
TABLES = SOURCE / "i18n" / "vi"
CALL = re.compile(r'(?<![\w.])(?:crate::i18n::|i18n::)?(trf|trk|tr)\(\s*(r#*)?"')
PLACEHOLDER = re.compile(r"\{\{|\}\}|\{(\d*)\}")


def read_literal(text, start, raw):
    """Decodes a Rust string literal whose opening quote is at `start - 1`."""
    if raw is not None:
        hashes = raw[1:]
        end = text.index('"' + hashes, start)
        return text[start:end], end
    out = []
    i = start
    while True:
        c = text[i]
        if c == '"':
            return "".join(out), i
        if c != "\\":
            out.append(c)
            i += 1
            continue
        nxt = text[i + 1]
        if nxt == "\n":
            i += 2
            while text[i] in " \t\r\n":
                i += 1
            continue
        if nxt == "u":
            close = text.index("}", i)
            out.append(chr(int(text[i + 3 : close], 16)))
            i = close + 1
            continue
        if nxt == "x":
            out.append(chr(int(text[i + 2 : i + 4], 16)))
            i += 4
            continue
        out.append({"n": "\n", "t": "\t", "r": "\r", "0": "\0"}.get(nxt, nxt))
        i += 2


def placeholders(text):
    """The argument indices a template refers to."""
    used = set()
    sequential = 0
    for match in PLACEHOLDER.finditer(text):
        if match.group(0) in ("{{", "}}"):
            continue
        if match.group(1) == "":
            used.add(sequential)
            sequential += 1
        else:
            used.add(int(match.group(1)))
    return used


def escape(text):
    return text.replace("\\", "\\\\").replace("\n", "\\n").replace("\t", "\\t")


def unescape(text):
    out = []
    i = 0
    while i < len(text):
        c = text[i]
        if c == "\\" and i + 1 < len(text):
            out.append({"n": "\n", "t": "\t"}.get(text[i + 1], text[i + 1]))
            i += 2
        else:
            out.append(c)
            i += 1
    return "".join(out)


def strip_comments(text):
    """Blanks `//` comments, keeping offsets, so doc examples are not scanned."""
    return re.sub(r"//[^\n]*", lambda m: " " * len(m.group(0)), text)


def scan(paths):
    keys = {}
    for path in paths:
        text = path.read_text(encoding="utf-8")
        code = strip_comments(text)
        for match in CALL.finditer(code):
            literal, _ = read_literal(text, match.end(), match.group(2))
            keys.setdefault(literal, (match.group(1), path, text.count("\n", 0, match.start()) + 1))
    return keys


def load_tables():
    table = {}
    problems = []
    for path in sorted(TABLES.glob("*.tsv")):
        for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
            if not line or line.startswith("#"):
                continue
            if line.count("\t") != 1:
                problems.append(f"{path.relative_to(ROOT)}:{number}: expected exactly one tab")
                continue
            english, translated = map(unescape, line.split("\t"))
            if not translated.strip():
                problems.append(f"{path.relative_to(ROOT)}:{number}: empty translation")
            if english in table and table[english][0] != translated:
                other = table[english][1]
                problems.append(f"{path.relative_to(ROOT)}:{number}: {english!r} translated differently in {other}")
            table.setdefault(english, (translated, path.relative_to(ROOT)))
            if placeholders(english) != placeholders(translated):
                problems.append(f"{path.relative_to(ROOT)}:{number}: placeholders differ in {english!r}")
    return table, problems


def main(argv):
    flags = {arg for arg in argv if arg.startswith("--")}
    files = [pathlib.Path(arg).resolve() for arg in argv if not arg.startswith("--")]
    sources = files or sorted(SOURCE.rglob("*.rs"))
    sources = [path for path in sources if path.suffix == ".rs" and not path.match("*/i18n.rs")]
    keys = scan(sources)
    table, problems = load_tables()
    missing = {key: where for key, where in keys.items() if key not in table}
    if "--missing" in flags:
        for key in missing:
            print(f"{escape(key)}\t")
        return 0
    for key, (kind, path, line) in sorted(missing.items(), key=lambda item: (str(item[1][1]), item[1][2])):
        problems.append(f"{path.relative_to(ROOT)}:{line}: no Vietnamese for {kind}({key!r})")
    if "--unused" in flags and not files:
        for key in sorted(set(table) - set(keys)):
            print(f"unused: {key!r} ({table[key][1]})")
    for problem in problems:
        print(problem)
    print(f"{len(keys)} keys used, {len(table)} translated, {len(problems)} problems", file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
