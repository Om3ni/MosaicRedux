"""The tests of ui/ and of each game's window (games/*/app/tests), run by Node's built-in test
runner, which runs TypeScript directly: no test library (gui-plumbing.md, amendment of
2026-11-17). Each test folder runs on its own. Fails when any test fails; when ui/tests, or a
game's tests folder that exists, runs no test; and when a test file sits outside those folders,
so a misplaced or renamed test can't pass in silence.

Usage: ui-test.py [project root]. Exit 0 when every test passed.
"""

import re
import subprocess
import sys
from pathlib import Path

REQUIRED = "ui/tests"
GAME_TESTS = "games/*/app/tests"
# Where a test file could be written, and where it's never looked for.
SEARCHED = ["ui", "games/*/app"]
SKIPPED = {"node_modules", "dist", "src-tauri"}
TEST_FILE = "*.test.ts"


def count(label, output):
    found = re.findall(rf"^\S+ {label} (\d+)\s*$", output, re.MULTILINE)
    return int(found[-1]) if found else None


def rel(root, path):
    return path.relative_to(root).as_posix()


def test_files(folder):
    return sorted(path for path in folder.rglob(TEST_FILE) if not SKIPPED.intersection(path.relative_to(folder).parts))


def run_folder(root, folder):
    """Runs one folder's tests. Returns (tests passed, problem or None)."""
    name = rel(root, folder)
    files = test_files(folder) if folder.is_dir() else []
    if not files:
        return 0, f"ui-test: FAILED, no tests ran in {name} (looked for {name}/**/{TEST_FILE})"
    result = subprocess.run(
        ["node", "--test", *(rel(root, path) for path in files)],
        cwd=root, capture_output=True, text=True, encoding="utf-8", errors="backslashreplace", check=False,
    )
    output = result.stdout + result.stderr
    tests, failed = count("tests", output), count("fail", output)
    if result.returncode != 0 or failed:
        print(output)
        return 0, f"ui-test: FAILED in {name} ({failed if failed is not None else 'unknown'} failing)"
    if not tests:
        print(output)
        return 0, f"ui-test: FAILED, no tests ran in {name}"
    return tests, None


def main():
    sys.stdout.reconfigure(errors="backslashreplace")
    root = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else Path(__file__).resolve().parents[2]
    folders = [root / REQUIRED, *sorted(path for path in root.glob(GAME_TESTS) if path.is_dir())]
    problems, passed = [], 0
    for folder in folders:
        tests, problem = run_folder(root, folder)
        passed += tests
        if problem:
            problems.append(problem)
    run = {path.resolve() for folder in folders if folder.is_dir() for path in test_files(folder)}
    for searched in SEARCHED:
        for place in sorted(root.glob(searched)):
            for path in test_files(place) if place.is_dir() else []:
                if path.resolve() not in run:
                    problems.append(f"ui-test: FAILED, {rel(root, path)} is outside the test folders ({REQUIRED}, {GAME_TESTS})")
    if problems:
        print("\n".join(problems))
        return 1
    print(f"ui-test: {passed} test(s) passed in {len(folders)} folder(s)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
