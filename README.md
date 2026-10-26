# Mosaic

Mosaic is a planned personal manager for dedicated game servers. Conan and the Hub
come first. Each game has a headless manager and its own GUI; the Hub launches GUIs
and reads status. The [plan](MOSAIC-PLAN.md) and [engineering rules](CLAUDE.md) are
the authority for work in this repository.

So far the Conan manager runs for an install: reachable over its pipe, it works out the server's true state
from its own records and what's running, keeps it true, and adopts a server it finds
running only when told. It cannot launch, stop or update a server yet.

## Development commands

Run these from the repository root on Windows:

```powershell
cargo build
npm install
```

`cargo build` builds the Conan manager, `target\debug\mosaic-conan.exe`. `npm install`
links the local npm workspaces and installs the pinned validation tools.

```powershell
target\debug\mosaic-conan.exe serve --install <Conan install folder>
```

`serve` runs as that install's manager until Ctrl+C. It refuses to run as administrator
(`manager_elevated`): start it from a normal, unelevated prompt. It claims the install
(a second `serve` for the same install is refused) and listens on
`\\.\pipe\Mosaic-Conan-Manager-<install path>`, open to the current user on this machine
only. Its first line on stdout says it's serving.

In another prompt, use the CLI to ask the running manager for its current snapshot:

```powershell
target\debug\mosaic-conan.exe status --install <Conan install folder>
```

`status` prints the manager's snapshot as JSON, including state, reason, server PID and
creation time, last exit, record problems and action permissions. If no manager is
running, it reports `manager_not_running`; it does not inspect the server on its own.
To manage a Foreign server, copy its exact `server.pid` and `server.created` values
from `status`:

```powershell
target\debug\mosaic-conan.exe adopt --install <Conan install folder> --pid <server.pid> --created <server.created>
```

`adopt` asks the manager to record that server and prints the manager's reply as JSON.
The manager refuses a changed identity. Neither command starts or stops a server.

It keeps its records in `%LOCALAPPDATA%\Mosaic\conan\<install id>\`, never in the game's
folders: `ledger.json` (the run it manages, and how the last one ended), `journal.jsonl` (every decision, with its
reason), `memoir.log` (its own diagnostics, also copied to stderr when it has a
console), `install.json` (which install the folder belongs to) and
`crashes\` (a record of each crash: its exit code, what it means, the facts behind the
verdict and the run's last log lines; the newest 20 are kept). The id is the SHA-1
of the install's path, so moving an install leaves its old folder behind; the manager
then offers it for adoption.

From its start it reports the server's state: Unknown until it has looked, then
Stopped, Foreign (a server it didn't start or can't verify), or Running / Starting /
Stopping for the run it manages, with the last run's exit classified (stopped outside
Mosaic, unverified, or crashed). It never touches a server. A Foreign server is managed
only after an explicit `adopt`, which records it and nothing more. `discard_ledger`
and `adopt_ledger` are methods on the pipe; they have no CLI subcommand yet.

The workspace build script (`npm run build`) will build apps when they acquire
build scripts in their own slices.

The TypeScript under `core/bindings/` (the pipe envelope) and `games/conan/bindings/`
(the Conan manager's snapshot, events and method table) is generated from the Rust
types. After changing either, refresh them:

```powershell
py -3 tools\Gates\check-bindings.py --write
```

`check-bindings` regenerates to a temporary directory and fails if the checked-in
files differ, if a file is exported outside an owner's `bindings` folder, or if a
checked-in file is no longer exported (delete it, then `--write`). The generator uses
TypeScript `number` for Rust's JSON-encoded `u64` request IDs and revisions;
JavaScript represents those exactly only through `2^53 - 1`, well beyond the counters'
expected lifetimes.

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
then lists it as **NOT RUN**, never as passing. The checks and future requirements
are listed in [CLAUDE.md §10](CLAUDE.md#10-gates).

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
