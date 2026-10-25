# Mosaic

Mosaic is a planned personal manager for dedicated game servers. Conan and the Hub
come first. Each game has a headless manager and its own GUI; the Hub launches GUIs
and reads status. The [plan](MOSAIC-PLAN.md) and [engineering rules](CLAUDE.md) are
the authority for work in this repository.

So far the Conan manager only reads: it reports the processes running from an install.
It cannot launch, stop, manage or update a server yet.

## Development commands

Run these from the repository root on Windows:

```powershell
cargo build
npm install
```

`cargo build` builds the Conan manager, `target\debug\mosaic-conan.exe`. `npm install`
links the local npm workspaces and installs the pinned validation tools.

```powershell
target\debug\mosaic-conan.exe status --install <Conan install folder>
```

`status` prints read-only facts about every process running from that install:
identity (PID, path, creation time), parent, CPU and I/O, the server's control window,
its ports, and whether a Mosaic manager holds the install. It exits 3 when a
process named like the server can't be inspected or a fact about an identified
process can't be read. Other uninspectable processes remain unlocated; exit 0
is not proof that no process runs from the install.
The workspace build script (`npm run build`) will build apps when they acquire
build scripts in their own slices.

Run the gate before closing a slice:

```powershell
tools\gate.bat
```

It checks layer boundaries, copied helpers, Clippy, Rust tests and
Svelte/TypeScript diagnostics. Each gate is a script in `tools\Gates\` that you can
run on its own while iterating. The fixtures in `tools\Gates\tests\` plant a
violation for every rule and confirm the gate fails for that reason. The toolchain
fixtures build throwaway probe projects under `target\gate-fixtures\`.

A gate that doesn't exist yet in the build plan exits with code 77. `gate.bat`
then lists it as **NOT RUN**, never as passing. `check-bindings` does this until
the protocol types and their generator arrive in slice 2.2. The checks and future
requirements are listed in [CLAUDE.md §10](CLAUDE.md#10-gates).

The read-only tools used for historical Conan observations are documented in
[tools/Evidence](tools/Evidence/README.md). Their outputs can include server
details and should stay outside the repository.

## Release procedure

Releases wait until Conan and the Hub meet the proof in [plan §8](MOSAIC-PLAN.md#8-what-proven-means--locked-user-2026-10-18).
The planned release is one Mosaic installer at version 2.0.0. A release build must
stamp its Git commit and refuse a dirty tree. The manager must exit for installer
replacement and then reattach to any running server without touching it. Publishing
to `Om3ni/Mosaic` is an explicit release action; the build and publishing commands
will be documented when the installer exists.
