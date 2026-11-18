"""Planted violations for the toolchain gates (clippy, cargo test, svelte-check, ui-test, bindings).

Each case runs the gate's own wrapper in tools/Gates against a probe project built from the
repository's real configuration (Cargo.toml lints, clippy.toml, tsconfig.json), and checks
that the gate fails for that case's reason. The probes live in target/gate-fixtures, which
git ignores and each run rebuilds. Clippy is also checked to cover every real crate.
"""

import json
import os
import shutil
import subprocess
import tomllib
from pathlib import Path

from fixture_tree import write_tree


GATES = Path(__file__).resolve().parents[1]
REPO = GATES.parents[1]
SCRATCH = REPO / "target" / "gate-fixtures"
CARGO_PROBE = SCRATCH / "cargo"
SVELTE_PROBE = SCRATCH / "svelte"
BINDINGS_PROBE = SCRATCH / "bindings"
UI_TEST_PROBE = SCRATCH / "ui-test"

MEMBER = """[package]
name = "{name}"
version.workspace = true
edition.workspace = true
publish.workspace = true

[lints]
workspace = true
"""

# Tests may unwrap and expect: inside #[test], under #[cfg(test)], and in an integration
# test file marked #![cfg(test)].
CLEAN_CARGO = {
    "probe/src/lib.rs": (
        "pub fn first(value: Option<u8>) -> Option<u8> {\n    value\n}\n\n"
        "#[cfg(test)]\nmod tests {\n"
        "    fn given(value: Option<u8>) -> u8 {\n        value.unwrap()\n    }\n\n"
        "    #[test]\n    fn first_passes_through() {\n"
        "        assert_eq!(super::first(Some(given(Some(1)))).expect(\"some\"), 1);\n    }\n}\n"
    ),
    "probe/tests/startup.rs": (
        "#![cfg(test)]\n\nfn given(value: Option<u8>) -> u8 {\n    value.unwrap()\n}\n\n"
        "#[test]\nfn first_from_outside() {\n    assert_eq!(probe::first(Some(given(Some(2)))), Some(2));\n}\n"
    ),
    "second/src/lib.rs": "pub fn second() -> u8 {\n    2\n}\n",
}

# (planted files, text the gate's output must contain)
CLIPPY_CASES = [
    ({"second/src/lib.rs": "pub fn second(value: Option<u8>) -> u8 {\n    value.unwrap()\n}\n"}, "unwrap_used"),
    ({"probe/src/lib.rs": "pub fn first(value: Option<u8>) -> u8 {\n    value.expect(\"some\")\n}\n"}, "expect_used"),
    ({"second/src/lib.rs": "pub fn second() -> u8 {\n    let spare = 1;\n    2\n}\n"}, "unused variable"),
]
TEST_CASES = [
    (
        {"second/src/lib.rs": "pub fn second() -> u8 {\n    2\n}\n\n#[test]\nfn second_is_three() {\n    assert_eq!(second(), 3);\n}\n"},
        "test result: FAILED",
    ),
    (
        {"probe/tests/startup.rs": "#[test]\nfn first_from_outside() {\n    assert_eq!(probe::first(Some(2)), Some(3));\n}\n"},
        "test result: FAILED",
    ),
    # Passes under cargo, which skips it; the run outside cargo's job must still catch it.
    (
        {"probe/tests/outside.rs": "#[test]\n#[ignore = \"run outside cargo's job\"]\nfn fails_outside_cargo() {\n    assert_eq!(1 + 1, 3);\n}\n"},
        "outside cargo's job: FAILED",
    ),
]

CLEAN_SVELTE = {
    "ui/count.ts": "export function double(value: number): number {\n  return value * 2;\n}\n",
    "ui/Label.svelte": (
        '<script lang="ts">\n  let { text }: { text: string } = $props();\n</script>\n\n<p>{text}</p>\n'
    ),
}
# (planted files, diagnostic type, diagnostic code)
SVELTE_CASES = [
    ({"ui/Label.svelte": '<script lang="ts">\n  const total: number = "one";\n</script>\n\n<p>{total}</p>\n'}, "ERROR", 2322),
    ({"ui/count.ts": "export function double(value) {\n  return value * 2;\n}\n"}, "ERROR", 7006),
    ({"ui/Label.svelte": '<img src="probe.png">\n'}, "WARNING", "a11y_missing_attribute"),
]

APP_TEST = (
    'import assert from "node:assert/strict";\nimport { test } from "node:test";\n\n'
    'import { half } from "{source}";\n\ntest("halves", () => {\n  assert.equal(half(4), 2);\n});\n'
)
CLEAN_UI_TEST = {
    "ui/count.ts": "export function double(value: number): number {\n  return value * 2;\n}\n",
    "ui/tests/count.test.ts": (
        'import assert from "node:assert/strict";\nimport { test } from "node:test";\n\n'
        'import { double } from "../count.ts";\n\ntest("doubles", () => {\n  assert.equal(double(2), 4);\n});\n'
    ),
    "games/probe/app/src/half.ts": "export function half(value: number): number {\n  return value / 2;\n}\n",
    "games/probe/app/tests/half.test.ts": APP_TEST.replace("{source}", "../src/half.ts"),
}
# (planted files, text the gate's output must contain)
UI_TEST_CASES = [
    ({"ui/count.ts": "export function double(value: number): number {\n  return value * 3;\n}\n"}, "ui-test: FAILED in ui/tests (1 failing)"),
    ({"games/probe/app/src/half.ts": "export function half(value: number): number {\n  return value / 4;\n}\n"}, "ui-test: FAILED in games/probe/app/tests (1 failing)"),
    # ui/'s tests moved away: nothing ran there, which must never read as passing.
    ({"ui/tests/count.test.ts": None, "ui/checks/count.test.ts": CLEAN_UI_TEST["ui/tests/count.test.ts"]}, "ui-test: FAILED, no tests ran in ui/tests"),
    # A game's tests folder that runs nothing.
    ({"games/probe/app/tests/half.test.ts": None}, "ui-test: FAILED, no tests ran in games/probe/app/tests"),
    # A test written beside its source is never run, so it fails the gate instead.
    ({"games/probe/app/src/half.test.ts": APP_TEST.replace("{source}", "./half.ts")}, "ui-test: FAILED, games/probe/app/src/half.test.ts is outside the test folders"),
]


def wrapper(name, *args, env=None):
    result = subprocess.run([str(GATES / name), *map(str, args)], capture_output=True, text=True, env=env, check=False)
    return result.returncode, result.stdout + result.stderr


def fresh(root):
    if root.exists():
        shutil.rmtree(root)
    root.mkdir(parents=True)


def toml_value(value):
    if isinstance(value, bool):
        return "true" if value else "false"
    if isinstance(value, (int, float)):
        return str(value)
    if isinstance(value, str):
        return json.dumps(value)
    if isinstance(value, list):
        return "[" + ", ".join(toml_value(item) for item in value) + "]"
    return "{ " + ", ".join(f"{key} = {toml_value(item)}" for key, item in value.items()) + " }"


def cargo_probe():
    """A two-member workspace carrying the repository's workspace package fields and lints."""
    fresh(CARGO_PROBE)
    real = tomllib.loads((REPO / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]
    lines = ["[workspace]", 'members = ["probe", "second"]', f"resolver = {toml_value(real['resolver'])}", ""]
    lines += ["[workspace.package]"] + [f"{key} = {toml_value(value)}" for key, value in real["package"].items()]
    for tool, lints in real["lints"].items():
        lines += ["", f"[workspace.lints.{tool}]"] + [f"{key} = {toml_value(value)}" for key, value in lints.items()]
    (CARGO_PROBE / "Cargo.toml").write_text("\n".join(lines) + "\n", encoding="utf-8")
    shutil.copy(REPO / "clippy.toml", CARGO_PROBE / "clippy.toml")
    write_tree(CARGO_PROBE, {"probe/Cargo.toml": MEMBER.format(name="probe"), "second/Cargo.toml": MEMBER.format(name="second")})


def gate_run(gate):
    if gate == "svelte-check.bat":
        return wrapper(gate, SVELTE_PROBE, "--output", "machine-verbose")
    if gate == "ui-test.bat":
        return wrapper(gate, UI_TEST_PROBE)
    return wrapper(gate, CARGO_PROBE, env={**os.environ, "CARGO_TARGET_DIR": str(SCRATCH / "cargo-target")})


def run_cases(gate, clean, cases, check):
    """Run a gate on the clean probe, then once per planted case, restoring between cases."""
    root = {"svelte-check.bat": SVELTE_PROBE, "ui-test.bat": UI_TEST_PROBE}.get(gate, CARGO_PROBE)
    write_tree(root, clean)
    check(None, *gate_run(gate))
    for files, *expected in cases:
        write_tree(root, files)
        check(expected, *gate_run(gate))
        for rel in files:
            if rel in clean:
                (root / rel).write_text(clean[rel], encoding="utf-8")
            else:
                (root / rel).unlink()


def expect_text(gate):
    def check(expected, code, output):
        if expected is None:
            assert code == 0, f"{gate} rejected the clean probe:\n{output}"
        else:
            assert code != 0 and expected[0] in output, f"{gate} missed {expected[0]!r}:\n{output}"
    return check


def diagnostics(output):
    """svelte-check machine-verbose lines: '<timestamp> {json}'."""
    found = []
    for line in output.splitlines():
        _, _, rest = line.partition(" ")
        if rest.startswith("{"):
            found.append(json.loads(rest))
    return found


def check_svelte(expected, code, output):
    if "NOT RUN" in output:
        raise SystemExit(output.strip())
    found = [(item.get("type"), item.get("code")) for item in diagnostics(output)]
    if expected is None:
        assert code == 0 and not found, f"svelte-check rejected the clean probe:\n{output}"
    else:
        assert code != 0 and tuple(expected) in found, f"svelte-check missed {tuple(expected)}; found {found}:\n{output}"


def every_crate_inherits_lints():
    """The clippy deny only binds a crate that opts into [workspace.lints]."""
    metadata = subprocess.run(
        ["cargo", "metadata", "--no-deps", "--format-version", "1", "--manifest-path", str(REPO / "Cargo.toml")],
        capture_output=True,
        text=True,
        check=False,
    )
    assert metadata.returncode == 0, f"cargo metadata failed:\n{metadata.stderr}"
    packages = json.loads(metadata.stdout)["packages"]
    assert packages, "the workspace has no crates"
    for package in packages:
        manifest = tomllib.loads(Path(package["manifest_path"]).read_text(encoding="utf-8"))
        assert manifest.get("lints", {}).get("workspace") is True, (
            f"{package['manifest_path']} must set [lints] workspace = true"
        )
    return len(packages)


BINDINGS_MEMBER = """[package]
name = "probe-core"
version = "0.0.0"
edition = "2024"
publish = false

[dependencies]
ts-rs = "{ts_rs}"
"""
# The doc comment isn't ASCII, so a stale diff must reach a redirected stream intact.
BINDINGS_TYPE = """/// A probe type → exported for the gate.
#[derive(ts_rs::TS)]
#[ts(export, export_to = "{folder}")]
pub struct Probe {{
    pub version: {kind},
}}
"""


def bindings_probe(kind, folder="core/bindings/"):
    write_tree(BINDINGS_PROBE, {"core/src/lib.rs": BINDINGS_TYPE.format(kind=kind, folder=folder)})


def check_bindings_probe(*args):
    # The probe resolves from a copy of the real lock file, offline, into the shared probe target.
    env = {**os.environ, "CARGO_TARGET_DIR": str(SCRATCH / "cargo-target"), "CARGO_NET_OFFLINE": "true"}
    return wrapper("check-bindings.bat", "--root", BINDINGS_PROBE, *args, env=env)


def stale_bindings_are_caught():
    """Changing a Rust type without regenerating fails check-bindings, as do a file exported
    outside an owner's bindings folder and a checked-in file Rust no longer exports."""
    fresh(BINDINGS_PROBE)
    ts_rs = tomllib.loads((REPO / "core" / "Cargo.toml").read_text(encoding="utf-8"))["dependencies"]["ts-rs"]
    write_tree(BINDINGS_PROBE, {
        "Cargo.toml": '[workspace]\nmembers = ["core"]\nresolver = "3"\n',
        "core/Cargo.toml": BINDINGS_MEMBER.format(ts_rs=ts_rs),
    })
    shutil.copy(REPO / "Cargo.lock", BINDINGS_PROBE / "Cargo.lock")
    bindings_probe("String")
    code, output = check_bindings_probe("--write")
    assert code == 0, f"check-bindings couldn't write the probe's bindings:\n{output}"
    code, output = check_bindings_probe()
    assert code == 0, f"check-bindings rejected freshly written bindings:\n{output}"

    bindings_probe("u32")
    code, output = check_bindings_probe()
    assert code != 0 and "missing or stale: core/bindings/Probe.ts" in output and "Traceback" not in output, (
        f"check-bindings missed a changed Rust type:\n{output}"
    )

    bindings_probe("String", folder="elsewhere/")
    code, output = check_bindings_probe()
    assert code != 0 and "outside an owner's bindings folder: elsewhere/Probe.ts" in output, (
        f"check-bindings accepted a file exported outside an owner's bindings folder:\n{output}"
    )

    bindings_probe("String")
    gone = BINDINGS_PROBE / "core" / "bindings" / "Gone.ts"
    gone.write_bytes((BINDINGS_PROBE / "core" / "bindings" / "Probe.ts").read_bytes())
    code, output = check_bindings_probe()
    assert code != 0 and "stale file: core/bindings/Gone.ts" in output, (
        f"check-bindings kept a file Rust no longer exports:\n{output}"
    )

    # ts-rs writes LF and the gate compares bytes, so a checkout must keep LF or every clone is stale.
    for path in ("core/bindings/OverwatchMessage.ts", "games/conan/bindings/Snapshot.ts"):
        attributes = subprocess.run(["git", "check-attr", "eol", "--", path], cwd=REPO, capture_output=True, text=True, check=False)
        assert attributes.stdout.strip().endswith("eol: lf"), f"{path} is not checked out as LF:\n{attributes.stdout}{attributes.stderr}"


def main():
    crates = every_crate_inherits_lints()
    cargo_probe()
    run_cases("clippy.bat", CLEAN_CARGO, CLIPPY_CASES, expect_text("clippy"))
    run_cases("cargo-test.bat", CLEAN_CARGO, TEST_CASES, expect_text("cargo test"))
    fresh(SVELTE_PROBE)
    shutil.copy(REPO / "tsconfig.json", SVELTE_PROBE / "tsconfig.json")
    run_cases("svelte-check.bat", CLEAN_SVELTE, SVELTE_CASES, check_svelte)
    fresh(UI_TEST_PROBE)
    run_cases("ui-test.bat", CLEAN_UI_TEST, UI_TEST_CASES, expect_text("ui-test"))
    stale_bindings_are_caught()
    print(
        f"toolchain gate fixtures: {crates} crate(s) inherit workspace lints; clean probes pass; "
        f"{len(CLIPPY_CASES)} clippy, {len(TEST_CASES)} cargo test, {len(SVELTE_CASES)} svelte-check, {len(UI_TEST_CASES)} ui-test "
        "and 3 binding violations caught (a changed Rust type, a misplaced export, a stale file)"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
