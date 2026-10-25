"""Reject sources and manifests that cross Mosaic's module boundaries.

Rules (CLAUDE.md §5 and §6.1, gui-plumbing.md §4 and §6):
- A game reaches only itself, ui/ and core/. The Hub reaches ui/ and core/. ui/ reaches
  core/. core/ reaches nothing above itself. Imports and manifest dependencies both count:
  a dependency resolves to the owner by its path, or by the workspace package it names.
- core/, ui/ and hub/ never name a game, in code or in comments, in any casing style.
- Tauri appears only in a GUI shell: hub/ or games/<game>/app/.
- ui/ holds no colour (colour_literals.py).

The scan is textual. A module path or a colour assembled at runtime is not seen.
"""

import argparse
import json
import re
import tomllib
from pathlib import Path

from colour_literals import colour_literals
from source_tree import owned_files, place_of


REPO = Path(__file__).resolve().parents[2]
SOURCE_SUFFIXES = {".rs", ".ts", ".tsx", ".svelte", ".js", ".jsx", ".css"}
MANIFESTS = {"Cargo.toml", "package.json"}
SHARED = {"core", "ui", "hub"}
# What each owner may reach besides itself. A game never reaches another game.
REACHES = {"core": set(), "ui": {"core"}, "hub": {"ui", "core"}, "games": {"ui", "core"}}
CARGO_TABLES = ("dependencies", "dev-dependencies", "build-dependencies")
NPM_TABLES = ("dependencies", "devDependencies", "peerDependencies", "optionalDependencies")
RUST_IMPORT = re.compile(r"\b(?:use\s+(?:::)?\{?\s*|extern\s+crate\s+)([A-Za-z_]\w*)")
SCRIPT_IMPORTS = (
    re.compile(r"\bfrom\s*['\"]([^'\"\n]+)['\"]"),
    re.compile(r"\bimport\s*\(?\s*['\"]([^'\"\n]+)['\"]"),
    re.compile(r"\brequire\s*\(\s*['\"]([^'\"\n]+)['\"]"),
)
TAURI_SOURCE = re.compile(r"\btauri::|@tauri-apps/|\bextern\s+crate\s+tauri\b")
WORD = re.compile(r"[A-Z]+(?![a-z])|[A-Z]?[a-z]+|[0-9]+")


def words(text):
    """Split text into lowercase words across snake, kebab, camel and Pascal case."""
    return [word.lower() for word in WORD.findall(text)]


def mentions(line_words, name_words):
    size = len(name_words)
    return any(line_words[i:i + size] == name_words for i in range(len(line_words) - size + 1))


def label(place):
    owner, game = place
    return f"game {game}" if owner == "games" else owner


def reach_problem(source, target):
    """Describe why source may not reach target, or None when the edge is allowed."""
    if target is None or target == source:
        return None
    (owner, game), (to_owner, to_game) = source, target
    if owner == to_owner == "games":
        return f"crosses game boundary: game {game} reaches game {to_game}"
    if to_owner == owner or to_owner in REACHES[owner]:
        return None
    return f"{label(source)} must not reach {label(target)}"


def in_gui_shell(root, path):
    parts = path.relative_to(root).parts
    return parts[0] == "hub" or (parts[0] == "games" and len(parts) > 2 and parts[2] == "app")


def is_tauri(kind, name):
    return name.startswith("@tauri-apps/") if kind == "script" else (
        name == "tauri" or name.startswith("tauri-")
    )


def package_key(kind, name):
    return (kind, name.replace("-", "_") if kind == "rust" else name)


def read_manifests(root):
    """Parse every package manifest under the owners. A malformed one stops the gate."""
    manifests = []
    for path in owned_files(root, names=MANIFESTS):
        text = path.read_text(encoding="utf-8")
        data = tomllib.loads(text) if path.name == "Cargo.toml" else json.loads(text)
        manifests.append((path, data))
    return manifests


def package_places(root, manifests):
    """Map each workspace package, by language and name, to the owner it lives in."""
    places = {}
    for path, data in manifests:
        kind = "rust" if path.name == "Cargo.toml" else "script"
        name = data.get("package", {}).get("name") if kind == "rust" else data.get("name")
        if name:
            places[package_key(kind, name)] = place_of(root, path)
    return places


def workspace_dependencies(root):
    manifest = root / "Cargo.toml"
    if not manifest.exists():
        return {}
    return tomllib.loads(manifest.read_text(encoding="utf-8")).get("workspace", {}).get(
        "dependencies", {}
    )


def dependencies(root, path, data, inherited):
    """Yield (kind, name, local path or None) for each dependency a manifest declares."""
    if path.name == "package.json":
        for table in NPM_TABLES:
            for name, spec in data.get(table, {}).items():
                local = spec.split(":", 1)[1] if spec.startswith(("file:", "link:")) else None
                yield "script", name, path.parent / local if local else None
        return
    tables = [data.get(table, {}) for table in CARGO_TABLES]
    tables += [
        target.get(table, {}) for target in data.get("target", {}).values() for table in CARGO_TABLES
    ]
    for table in tables:
        for key, spec in table.items():
            base = path.parent
            if isinstance(spec, dict) and spec.get("workspace") is True:
                spec, base = inherited.get(key, {}), root
            if not isinstance(spec, dict):
                yield "rust", key, None
                continue
            local = spec.get("path")
            yield "rust", spec.get("package", key), base / local if local else None


def manifest_problems(root, path, data, places, inherited):
    rel = path.relative_to(root).as_posix()
    place = place_of(root, path)
    if place is None:
        return [f"{rel}: manifest belongs to no game folder"]
    problems = []
    for kind, name, local in dependencies(root, path, data, inherited):
        if is_tauri(kind, name) and not in_gui_shell(root, path):
            problems.append(f"{rel}: Tauri outside GUI shell (dependency {name})")
        target = place_of(root, local) if local else places.get(package_key(kind, name))
        problem = reach_problem(place, target)
        if problem:
            problems.append(f"{rel}: {problem} (dependency {name})")
    return problems


def imports(path, text):
    """Yield (line, kind, specifier) for each import a source file makes, across lines."""
    if path.suffix == ".css":
        return
    if path.suffix == ".rs":
        patterns = ((RUST_IMPORT, "rust"),)
    else:
        patterns = tuple((pattern, "script") for pattern in SCRIPT_IMPORTS)
    for pattern, kind in patterns:
        for match in pattern.finditer(text):
            yield text.count("\n", 0, match.start()) + 1, kind, match.group(1)


def resolve_import(root, path, kind, spec, places):
    if kind == "rust":
        return places.get(package_key(kind, spec))
    if spec.startswith("."):
        return place_of(root, path.parent / spec)
    package = "/".join(spec.split("/")[:2]) if spec.startswith("@") else spec.split("/")[0]
    return places.get(package_key(kind, package))


def source_problems(root, path, places, game_words):
    rel = path.relative_to(root).as_posix()
    place = place_of(root, path)
    if place is None:
        return [f"{rel}: source belongs to no game folder"]
    owner = place[0]
    text = path.read_text(encoding="utf-8")
    problems = []
    for n, line in enumerate(text.splitlines(), 1):
        if owner in SHARED:
            line_words = words(line)
            for game, name_words in game_words.items():
                if mentions(line_words, name_words):
                    problems.append(f"{rel}:{n}: game name {game} in shared/Hub source")
        if owner == "ui":
            for literal in colour_literals(line):
                problems.append(f"{rel}:{n}: colour literal in ui/: {literal}")
        if TAURI_SOURCE.search(line) and not in_gui_shell(root, path):
            problems.append(f"{rel}:{n}: Tauri outside GUI shell")
    for n, kind, spec in imports(path, text):
        problem = reach_problem(place, resolve_import(root, path, kind, spec, places))
        if problem:
            problems.append(f"{rel}:{n}: {problem} ({spec})")
    return problems


def check(root):
    games_folder = root / "games"
    games = sorted(p.name.lower() for p in games_folder.iterdir() if p.is_dir()) if games_folder.exists() else []
    game_words = {game: words(game) for game in games}
    manifests = read_manifests(root)
    places = package_places(root, manifests)
    inherited = workspace_dependencies(root)
    problems = []
    for path, data in manifests:
        problems += manifest_problems(root, path, data, places, inherited)
    for path in owned_files(root, suffixes=SOURCE_SUFFIXES):
        problems += source_problems(root, path, places, game_words)
    return problems


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", type=Path, default=REPO)
    args = parser.parse_args()
    problems = check(args.root.resolve())
    for problem in problems:
        print(problem)
    if problems:
        print(f"FAIL: {len(problems)} layer violation(s)")
        return 1
    print("check-layers: clean")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
