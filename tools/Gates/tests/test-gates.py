"""Planted violations for the source gates (check-layers, check-helpers).

Each case plants one violation in a clean fixture tree and checks the gate fails for that
reason; the clean tree, including look-alikes that are not violations, must pass.
"""

import contextlib
import json
import subprocess
import sys
import tempfile
from pathlib import Path


GATES = Path(__file__).resolve().parents[1]

CLEAN_TREE = {
    "Cargo.toml": '[workspace]\nmembers = ["core"]\n',
    "core/Cargo.toml": '[package]\nname = "mosaic-core"\n',
    "core/src/lib.rs": "pub fn neutral() {}\n",
    "ui/package.json": json.dumps({"name": "@mosaic/ui"}),
    "ui/src/Pill.svelte": (
        '<script lang="ts">\n  let { kind = \'field\' }: { kind?: string } = $props();\n</script>\n'
        '<span class="pill-red" style="background: var(--red, transparent)">{kind}</span>\n'
    ),
    "ui/src/theme.css.ts": "export const glow = 'var(--glow)';\n",
    "hub/package.json": json.dumps(
        {"name": "@mosaic/hub", "dependencies": {"@mosaic/ui": "*", "@tauri-apps/api": "2"}}
    ),
    "hub/src/main.ts": "import { invoke } from '@tauri-apps/api/core';\nimport { glow } from '@mosaic/ui';\n",
    "hub/src-tauri/Cargo.toml": (
        '[package]\nname = "mosaic-hub"\n\n[dependencies]\ntauri = "2"\n'
        'mosaic-core = { path = "../../core" }\n'
    ),
    "hub/src-tauri/src/main.rs": "use tauri::AppHandle;\n",
    "games/conan/manager/Cargo.toml": (
        '[package]\nname = "mosaic-conan"\n\n[dependencies]\nmosaic-core = { path = "../../../core" }\n'
    ),
    "games/conan/manager/src/lib.rs": "use mosaic_core::neutral;\n",
    "games/conan/app/package.json": json.dumps(
        {"name": "@mosaic/conan-app", "dependencies": {"@mosaic/ui": "*", "@tauri-apps/api": "2"}}
    ),
    "games/conan/app/src/main.ts": "import { glow } from '@mosaic/ui';\nimport { invoke } from '@tauri-apps/api/core';\n",
    "games/conan/app/src-tauri/src/main.rs": "use tauri::AppHandle;\nuse mosaic_conan::lifecycle;\n",
    "games/zomboid/manager/Cargo.toml": '[package]\nname = "mosaic-zomboid"\n',
    "games/zomboid/manager/src/lib.rs": "pub fn policy() {}\n",
}

# (planted files, the reason check-layers must report)
LAYER_CASES = [
    ({"core/src/lib.rs": "// Conan policy must not enter core\n"}, "game name conan"),
    ({"core/src/lib.rs": "use mosaic_conan::lifecycle;\n"}, "game name conan"),
    ({"core/src/lib.rs": "use mosaic_conan::lifecycle;\n"}, "core must not reach game conan"),
    ({"core/tests/startup.rs": "// a conan fixture\n"}, "game name conan"),
    ({"ui/src/status.ts": "export const isConanRunning = false;\n"}, "game name conan"),
    ({"hub/src/main.ts": "import { x } from '../../games/conan/app/src/main';\n"}, "hub must not reach game conan"),
    ({"core/src/lib.rs": "use mosaic_hub::status;\n"}, "core must not reach hub"),
    ({"ui/src/client.ts": "import {\n  lamp,\n} from '@mosaic/hub';\n"}, "ui must not reach hub"),
    ({"ui/src/client.ts": "const hub = await import('@mosaic/hub');\n"}, "ui must not reach hub"),
    ({"games/conan/app/src/main.ts": "import { lamp } from '@mosaic/hub';\n"}, "game conan must not reach hub"),
    ({"games/zomboid/manager/src/lib.rs": "use mosaic_conan::lifecycle;\n"}, "crosses game boundary"),
    ({"games/conan/app/src/main.ts": "import '../../../zomboid/app/src/policy';\n"}, "crosses game boundary"),
    (
        {"core/Cargo.toml": '[package]\nname = "mosaic-core"\n\n[dependencies]\nmosaic-conan = { path = "../games/conan/manager" }\n'},
        "core must not reach game conan (dependency mosaic-conan)",
    ),
    (
        {
            "Cargo.toml": '[workspace]\nmembers = ["core"]\n\n[workspace.dependencies]\nmosaic-hub = { path = "hub/src-tauri" }\n',
            "core/Cargo.toml": '[package]\nname = "mosaic-core"\n\n[dependencies]\nmosaic-hub.workspace = true\n',
        },
        "core must not reach hub (dependency mosaic-hub)",
    ),
    (
        {"ui/package.json": json.dumps({"name": "@mosaic/ui", "dependencies": {"@mosaic/hub": "*"}})},
        "ui must not reach hub (dependency @mosaic/hub)",
    ),
    (
        {"games/conan/app/package.json": json.dumps({"name": "@mosaic/conan-app", "dependencies": {"zomboid-app": "file:../../zomboid/app"}})},
        "crosses game boundary",
    ),
    ({"core/src/lib.rs": "use tauri::AppHandle;\n"}, "Tauri outside GUI shell"),
    ({"games/conan/manager/src/app/mod.rs": "use tauri::AppHandle;\n"}, "Tauri outside GUI shell"),
    (
        {"games/conan/manager/Cargo.toml": '[package]\nname = "mosaic-conan"\n\n[dependencies]\ntauri = "2"\n'},
        "Tauri outside GUI shell (dependency tauri)",
    ),
    (
        {"ui/package.json": json.dumps({"name": "@mosaic/ui", "dependencies": {"@tauri-apps/api": "2"}})},
        "Tauri outside GUI shell (dependency @tauri-apps/api)",
    ),
    ({"ui/src/theme.css.ts": "export const glow = '#ff7a45';\n"}, "colour literal in ui/: #ff7a45"),
    ({"ui/src/theme.css": "button { color: rgb(1, 2, 3); }\n"}, "colour literal in ui/: rgb"),
    ({"ui/src/theme.css.ts": "export const panel = style({ backgroundColor: 'white' });\n"}, "colour literal in ui/: white"),
    ({"ui/src/theme.css": "button { border: 1px solid black; }\n"}, "colour literal in ui/: black"),
    ({"ui/src/theme.css": "button { color: Canvas; }\n"}, "colour literal in ui/: Canvas"),
    ({"ui/src/theme.css.ts": "export const glow = 'var(--glow, orange)';\n"}, "colour literal in ui/: orange"),
    ({"ui/src/theme.css.ts": "export const mix = 'color-mix(in srgb, var(--a), var(--b))';\n"}, "colour literal in ui/: color-mix"),
]

RUST_BODY = "{\n    let status = value + 1;\n    status * 2\n}"
TS_BODY = "{\n const status = value + 1;\n return status * 2;\n}"

# (planted files, why the copy is easy to miss); every case must report "COPIED 2x"
HELPER_CASES = [
    (
        {
            "games/conan/manager/src/a.rs": f"fn first(value: i32) -> i32 {RUST_BODY}\n",
            "games/conan/manager/src/b.rs": f"fn renamed(value: i32) -> i32 {RUST_BODY}\n",
        },
        "renamed Rust function",
    ),
    (
        {"ui/src/a.ts": f"function first(value: number) {TS_BODY}\n", "ui/src/b.ts": f"function renamed(value: number) {TS_BODY}\n"},
        "renamed TypeScript function",
    ),
    (
        {"ui/src/a.ts": f"function first(value: number) {TS_BODY}\n", "ui/src/b.ts": f"const renamed = (value: number) => {TS_BODY};\n"},
        "arrow function",
    ),
    (
        {
            "ui/src/a.ts": f"function first(value: number) {TS_BODY}\n",
            "ui/src/b.ts": f"class View {{\n  private renamed(value: number) {TS_BODY}\n}}\n",
        },
        "class method",
    ),
    (
        {
            "ui/src/a.ts": f"function first(value: number) {TS_BODY}\n",
            "ui/src/View.svelte": f"<p>Don't stop</p>\n<script lang=\"ts\">\nfunction renamed(value: number) {TS_BODY}\n</script>\n",
        },
        "Svelte script after markup with an apostrophe",
    ),
    (
        {
            "core/src/a.rs": f"fn first(value: i32) -> i32 {RUST_BODY}\n",
            "core/tests/b.rs": f"fn renamed(value: i32) -> i32 {RUST_BODY}\n",
        },
        "copy inside a tests folder",
    ),
    (
        {
            "core/src/a.rs": "fn first(value: i32) -> i32 {\n    let root = r\"C:\\\";\n    let status = value + 1;\n    status * 2\n}\n",
            "core/src/b.rs": "fn renamed(value: i32) -> i32 {\n    let root = r\"C:\\\";\n    let status = value + 1;\n    status * 2\n}\n",
        },
        "Rust raw string ending in a backslash",
    ),
    (
        {
            "core/src/a.rs": "fn first(value: i32) -> i32 {\n    /* outer /* inner */ } */\n    let status = value + 1;\n    status * 2\n}\n",
            "core/src/b.rs": "fn renamed(value: i32) -> i32 {\n    /* outer /* inner */ } */\n    let status = value + 1;\n    status * 2\n}\n",
        },
        "nested Rust block comment holding a brace",
    ),
]


def run(name, root):
    return subprocess.run(
        [sys.executable, str(GATES / name), "--root", str(root)],
        capture_output=True,
        text=True,
        check=False,
    )


def put(root, relative, content):
    path = root / relative
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content, encoding="utf-8")


@contextlib.contextmanager
def planted(root, files):
    """Write files into the fixture tree, then restore the tree exactly."""
    saved = {rel: (root / rel).read_text(encoding="utf-8") if (root / rel).exists() else None for rel in files}
    for rel, content in files.items():
        put(root, rel, content)
    try:
        yield
    finally:
        for rel, content in saved.items():
            if content is None:
                (root / rel).unlink()
            else:
                put(root, rel, content)


def expect_clean(gate, root, context):
    result = run(gate, root)
    assert result.returncode == 0, f"{gate} rejected {context}:\n{result.stdout}{result.stderr}"


def expect_failure(gate, root, reason, context):
    result = run(gate, root)
    assert result.returncode == 1 and reason in result.stdout, (
        f"{gate} missed {context} (wanted {reason!r}):\n{result.stdout}{result.stderr}"
    )


def main():
    with tempfile.TemporaryDirectory() as temp:
        root = Path(temp)
        for rel, content in CLEAN_TREE.items():
            put(root, rel, content)
        expect_clean("check-layers.py", root, "the clean tree")
        expect_clean("check-helpers.py", root, "the clean tree")
        for files, reason in LAYER_CASES:
            with planted(root, files):
                expect_failure("check-layers.py", root, reason, sorted(files))
        expect_clean("check-layers.py", root, "the restored tree")
        for files, why in HELPER_CASES:
            with planted(root, files):
                expect_failure("check-helpers.py", root, "COPIED 2x", why)
        expect_clean("check-helpers.py", root, "the restored tree")
    print(f"source gate fixtures: clean tree passes; {len(LAYER_CASES)} layer and {len(HELPER_CASES)} helper violations caught")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
