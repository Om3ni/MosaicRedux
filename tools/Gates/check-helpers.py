"""Find copied Rust/TypeScript function bodies, independent of function names.

Adapted from RotD's check-helpers ratchet. This repository starts with zero debt:
new copies fail instead of introducing a nonzero baseline.
"""

import argparse
import re
from collections import defaultdict
from pathlib import Path

from source_tree import owned_files


REPO = Path(__file__).resolve().parents[2]
SUFFIXES = {".rs", ".ts", ".tsx", ".js", ".jsx", ".svelte"}
RAW_STRING = re.compile(r'b?r(#*)"')
SCRIPT_BLOCK = re.compile(r"<script\b[^>]*>(.*?)</script\s*>", re.DOTALL | re.IGNORECASE)
DEF = re.compile(
    r"\b(?:fn|function)\s+([A-Za-z_][\w]*)\s*(?:<[^{};\n]*>)?\s*\("
    r"|\b(?:const|let)\s+([A-Za-z_][\w]*)\s*=\s*(?:async\s*)?(?:\([^;{}]*\)|[A-Za-z_]\w*)\s*=>\s*\{"
    r"|^\s*(?:(?:public|private|protected|static|async|override)\s+)*([A-Za-z_$][\w$]*)\s*\([^;{}]*\)\s*(?::[^;{}]+)?\{",
    re.MULTILINE,
)
NON_METHODS = {"if", "for", "while", "switch", "catch", "constructor"}


def script_only(text):
    """Blank everything outside a Svelte file's <script> blocks; markup is not code."""
    out = [c if c == "\n" else " " for c in text]
    for match in SCRIPT_BLOCK.finditer(text):
        out[match.start(1):match.end(1)] = text[match.start(1):match.end(1)]
    return "".join(out)


def block_comment_end(text, start, *, nested):
    """Index just past the block comment opened at start. Rust block comments nest."""
    depth, i = 1, start + 2
    while i < len(text) and depth:
        if nested and text.startswith("/*", i):
            depth, i = depth + 1, i + 2
        elif text.startswith("*/", i):
            depth, i = depth - 1, i + 2
        else:
            i += 1
    return i


def blank(text, *, rust=False):
    """Blank comments and string contents while retaining offsets and newlines."""
    out = list(text)
    i = 0
    while i < len(text):
        raw = (
            RAW_STRING.match(text, i)
            if rust and text[i] in "br" and (i == 0 or not (text[i - 1].isalnum() or text[i - 1] == "_"))
            else None
        )
        if text.startswith("//", i):
            end = text.find("\n", i)
            end = len(text) if end < 0 else end
            for j in range(i, end):
                out[j] = " "
            i = end
        elif text.startswith("/*", i):
            end = block_comment_end(text, i, nested=rust)
            for j in range(i, end):
                if text[j] != "\n":
                    out[j] = " "
            i = end
        elif raw:
            # A Rust raw string (r"C:\", r#"…"#) has no escapes; it ends at a quote and its hashes.
            close = '"' + raw.group(1)
            end = text.find(close, raw.end())
            end = len(text) if end < 0 else end + len(close)
            for j in range(i, end):
                if text[j] != "\n":
                    out[j] = " "
            i = end
        elif text.startswith("<!--", i):
            end = text.find("-->", i + 4)
            end = len(text) if end < 0 else end + 3
            for j in range(i, end):
                if text[j] != "\n":
                    out[j] = " "
            i = end
        elif rust and text[i] == "'" and re.match(r"'[A-Za-z_]\w*", text[i:]) and (
            i + 2 >= len(text) or text[i + 2] != "'"
        ):
            # A Rust lifetime such as 'a is an identifier, not a character string.
            i += 1
        elif text[i] in "\"'`":
            quote = text[i]
            j = i + 1
            while j < len(text):
                if text[j] == "\\":
                    j += 2
                    continue
                if text[j] == quote:
                    j += 1
                    break
                j += 1
            for k in range(i, min(j, len(text))):
                if text[k] != "\n":
                    out[k] = " "
            i = j
        else:
            i += 1
    return "".join(out)


def bodies(path):
    text = path.read_text(encoding="utf-8")
    if path.suffix == ".svelte":
        text = script_only(text)
    clean = blank(text, rust=path.suffix == ".rs")
    for match in DEF.finditer(clean):
        name = match.group(1) or match.group(2) or match.group(3)
        if match.group(3) and name in NON_METHODS:
            continue
        brace = match.end() - 1 if match.group(2) or match.group(3) else clean.find("{", match.end())
        if brace < 0 or ";" in clean[match.end():brace]:
            continue
        depth = 0
        end = None
        for i in range(brace, len(clean)):
            if clean[i] == "{":
                depth += 1
            elif clean[i] == "}":
                depth -= 1
                if depth == 0:
                    end = i + 1
                    break
        if end is None:
            continue
        body = clean[brace:end]
        if body.count("\n") < 2 or len(re.findall(r"\w+", body)) < 3:
            continue
        norm = re.sub(r"\s+", "", body)
        line = clean.count("\n", 0, match.start()) + 1
        yield name, line, norm


def check(root):
    groups = defaultdict(list)
    for path in owned_files(root, suffixes=SUFFIXES):
        for name, line, norm in bodies(path):
            groups[norm].append((path.relative_to(root).as_posix(), line, name))
    return [sites for sites in groups.values() if len(sites) > 1]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", type=Path, default=REPO)
    args = parser.parse_args()
    groups = check(args.root.resolve())
    for sites in groups:
        print(f"COPIED {len(sites)}x (names ignored)")
        for path, line, name in sites:
            print(f"  {path}:{line} {name}")
    if groups:
        print(f"FAIL: {len(groups)} copied helper group(s); baseline is zero")
        return 1
    print("check-helpers: clean (zero copied helpers)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
