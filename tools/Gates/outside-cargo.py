"""Run every test marked #[ignore], directly, outside cargo's own job.

Cargo runs each test inside a Windows job that forbids leaving it, and kills everything in it
if cargo is killed. A Mosaic Overwatch refuses to start a server inside any job that could end
it, so the tests in which an Overwatch really starts one are marked #[ignore] (reason: they run
outside cargo's job), and this runs them: cargo builds them, then this script starts each test
program itself, as a real Overwatch is started. In this repository #[ignore] means exactly
that, never "skip".

Usage: outside-cargo.py <workspace root>. Exit 0 when every such test passed.
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
from pathlib import Path


def test_programs(root: Path) -> list[tuple[Path, Path]] | None:
    """Each test program cargo built for the workspace, with the folder of its package."""
    command = ["cargo", "test", "--manifest-path", str(root / "Cargo.toml"), "--workspace", "--no-run", "--message-format=json"]
    built = subprocess.run(command, cwd=root, capture_output=True, text=True, encoding="utf-8", errors="backslashreplace", check=False)
    if built.returncode != 0:
        print(built.stderr)
        return None
    found = []
    for line in built.stdout.splitlines():
        try:
            message = json.loads(line)
        except json.JSONDecodeError:
            continue
        if message.get("reason") == "compiler-artifact" and message.get("profile", {}).get("test") and message.get("executable"):
            found.append((Path(message["executable"]), Path(message["manifest_path"]).parent))
    return found


def main() -> int:
    sys.stdout.reconfigure(errors="backslashreplace")
    if len(sys.argv) != 2:
        print(__doc__)
        return 2
    root = Path(sys.argv[1]).resolve()
    programs = test_programs(root)
    if programs is None:
        print("outside cargo's job: FAILED to build the tests")
        return 1
    failed = []
    ran = 0
    for program, package in programs:
        environment = {**os.environ, "CARGO_MANIFEST_DIR": str(package)}
        result = subprocess.run(
            [str(program), "--ignored"], cwd=package, env=environment, capture_output=True, text=True,
            encoding="utf-8", errors="backslashreplace", check=False,
        )
        tests = [line for line in result.stdout.splitlines() if line.startswith("test ") and not line.startswith("test result:")]
        ran += len(tests)
        for line in tests:
            print(f"  {program.stem}: {line}")
        if result.returncode != 0:
            failed.append(program.stem)
            print(result.stdout)
            print(result.stderr)
    if failed:
        print(f"outside cargo's job: FAILED in {', '.join(failed)}")
        return 1
    print(f"outside cargo's job: {ran} test(s) passed")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
