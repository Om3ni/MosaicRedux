"""The tests of ui/, run by Node's built-in test runner, which runs TypeScript directly: no test
library (gui-plumbing.md, amendment of 2026-11-17). Fails when any test fails, and when none ran
at all, so a misplaced or renamed test folder can't pass in silence.

Usage: ui-test.py [project root]. Exit 0 when every test passed.
"""

import re
import subprocess
import sys
from pathlib import Path

PATTERN = "ui/tests/**/*.test.ts"


def count(label, output):
    found = re.findall(rf"^\S+ {label} (\d+)\s*$", output, re.MULTILINE)
    return int(found[-1]) if found else None


def main():
    sys.stdout.reconfigure(errors="backslashreplace")
    root = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else Path(__file__).resolve().parents[2]
    result = subprocess.run(
        ["node", "--test", PATTERN], cwd=root, capture_output=True, text=True, encoding="utf-8", errors="backslashreplace", check=False,
    )
    output = result.stdout + result.stderr
    tests, failed = count("tests", output), count("fail", output)
    if result.returncode != 0 or failed:
        print(output)
        print(f"ui-test: FAILED ({failed if failed is not None else 'unknown'} failing)")
        return 1
    if not tests:
        print(output)
        print(f"ui-test: FAILED, no tests ran (looked for {PATTERN})")
        return 1
    print(f"ui-test: {tests} test(s) passed")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
