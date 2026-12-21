#!/usr/bin/env python3
"""Check added English text for possible missing serial commas."""
import json
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
PAT = re.compile(r"\b[\w'-]+, [\w' -]{1,40}? (and|or) [\w'-]+")
STR = re.compile(r'"((?:[^"\\]|\\.)*)"')


def added_lines(base):
    diff = subprocess.check_output(
        ["git", "diff", "--no-ext-diff", "--no-renames", "-U0", base, "--",
         ".", ":!Cargo.lock"], cwd=ROOT, text=True)
    path, number = "", 0
    for line in diff.splitlines():
        if line.startswith("+++ b/"):
            path = line[6:]
        elif line.startswith("@@"):
            number = int(re.search(r"\+(\d+)", line).group(1))
        elif line.startswith("+") and not line.startswith("+++"):
            yield path, number, line[1:]
            number += 1
        elif line.startswith(" "):
            number += 1


def english_lines(path):
    """Identify English values by JSON object depth, including pending catalogs."""
    lines = (ROOT / path).read_text().splitlines()
    pending = path.startswith("assets/locales/pending/")
    if not pending:
        return set(range(1, len(lines) + 1))
    locale, depth, result = "", 0, set()
    for n, line in enumerate(lines, 1):
        match = re.match(r'\s*"([^"]+)"\s*:\s*\{', line)
        if depth == 1 and match:
            locale = match[1]
        if locale == "en" or locale.startswith("en-"):
            result.add(n)
        # Ignore braces in strings.
        bare = STR.sub('""', line)
        depth += bare.count("{") - bare.count("}")
        if depth <= 1:
            locale = ""
    return result


def check(base):
    allow_path = ROOT / "scripts/oxford-allow.txt"
    allow = [line.split("  # ", 1)[0] for line in allow_path.read_text().splitlines()
             if line.strip() and not line.startswith("#")]
    locales, hits = {}, 0
    for path, number, line in added_lines(base):
        p = pathlib.Path(path)
        if path.startswith("assets/locales/") and p.suffix == ".json":
            if "/pending/" not in path and not p.name.startswith("en"):
                continue
            if path not in locales:
                locales[path] = english_lines(path)
            if number not in locales[path]:
                continue
        elif p.suffix not in (".md", ".rs", ".py", ".ts", ".tsx", ".cs"):
            continue
        texts = [line] if p.suffix == ".md" else [m.group(1) for m in STR.finditer(line)]
        for text in texts:
            for match in PAT.finditer(text):
                fragment = match.group()
                if any(entry in text and fragment in entry for entry in allow):
                    continue
                print(f"{path}:{number}: {fragment}")
                hits += 1
    print(f"{hits} unallowlisted candidate(s)")
    return bool(hits)


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: oxford-check.py <base-ref>")
    sys.exit(check(sys.argv[1]))
