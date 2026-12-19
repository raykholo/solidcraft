#!/usr/bin/env python3
"""Check added English text for missing serial commas: oxford-check.py <base-ref>.

Includes working-tree edits and untracked files. Allow entries are tab-separated
path, matched text, and reason; exact phrases keep exceptions narrowly scoped.
This heuristic needs human review: a match is not necessarily a list.
"""
import argparse
import json
from pathlib import Path
import re
import subprocess

PAT = re.compile(r"\b[\w'-]+, [\w' -]{1,40}? (and|or) [\w'-]+")
TOKEN = re.compile(r'"(?:[^"\\]|\\.)*"')
CODE = {".rs", ".py", ".ts", ".tsx", ".cs", ".sh", ".toml", ".yml", ".yaml"}


def git(*args):
    return subprocess.check_output(["git", *args], text=True)


def added_lines(base):
    path = None
    number = 0
    for line in git("diff", "--no-ext-diff", "--no-renames", "--unified=0",
                    base, "--", ".", ":!Cargo.lock").splitlines():
        if line.startswith("+++ b/"):
            path = line[6:]
        elif line.startswith("@@"):
            number = int(re.search(r"\+(\d+)", line).group(1))
        elif line.startswith("+") and path:
            yield path, number, line[1:]
            number += 1
        elif line.startswith(" "):
            number += 1
    for path in git("ls-files", "--others", "--exclude-standard").splitlines():
        if path == "COMMIT_MSG.txt":
            continue
        try:
            for number, line in enumerate(Path(path).read_text().splitlines(), 1):
                yield path, number, line
        except (UnicodeError, OSError):
            continue


def english_values(path):
    data = json.loads(Path(path).read_text())
    if Path(path).stem.startswith("en"):
        root = data
    elif "locales/pending/" in path:
        root = {key: value for key, value in data.items() if key == "en" or key.startswith("en-")}
    else:
        return set()

    def strings(value):
        if isinstance(value, str):
            yield value
        elif isinstance(value, dict):
            for child in value.values():
                yield from strings(child)
        elif isinstance(value, list):
            for child in value:
                yield from strings(child)
    return set(strings(root))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("base_ref")
    args = parser.parse_args()
    root = Path(__file__).resolve().parent.parent
    # Always interpret paths relative to the repository, even from another cwd.
    import os
    os.chdir(root)
    allowed = {}
    for line in (root / "scripts/oxford-allow.txt").read_text().splitlines():
        if line and not line.startswith("#"):
            path, phrase, reason = line.split("\t", 2)
            if not reason.strip():
                parser.error("allowlist entries need a reason")
            allowed[path, phrase] = reason
    locales = {}
    hits = exempt = 0
    for path, number, line in added_lines(args.base_ref):
        suffix = Path(path).suffix.lower()
        if suffix == ".json":
            if path not in locales:
                locales[path] = english_values(path)
            text = " ".join(value for token in TOKEN.findall(line)
                            if (value := json.loads(token)) in locales[path])
        elif suffix == ".md" or suffix in CODE or Path(path).name.startswith(("README", "VENDORED", "ATTRIBUTION")):
            text = line
        else:
            continue
        for match in PAT.finditer(text):
            phrase = match.group()
            if (path, phrase) in allowed:
                exempt += 1
            else:
                print(f"{path}:{number}: {phrase}")
                hits += 1
    print(f"Oxford check: {hits} unallowed hits; {exempt} allowed hits")
    return bool(hits)


if __name__ == "__main__":
    raise SystemExit(main())
