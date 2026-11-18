# Mosaic

Mosaic is a planned personal manager for dedicated game servers. Conan and the Hub
come first. Each game has a headless Overwatch and its own GUI; the Hub launches GUIs
and reads status. The [plan](MOSAIC-PLAN.md) and [engineering rules](CLAUDE.md) are
the authority for work in this repository.

So far the Conan Overwatch runs for an install: reachable over its pipe, it works out the server's true state
from its own records and what's running, keeps it true, and adopts a server it finds
running only when told. It stops a server it manages the way Funcom's launcher does and
verifies the save, starts one after checking what would stand in its way, restarts one
only after a verified stop, and ends one by force only when told. It cannot update a
server yet. The Conan window shows one install at a time, as its Overwatch reports it, and
offers its controls.

## Development commands

Run these from the repository root on Windows:

```powershell
cargo build
npm install
```

`cargo build` builds the Conan Overwatch, `target\debug\DLO.exe` (DLO: Dev Launch Overwatch). `npm install`
links the local npm workspaces and installs the pinned validation tools.

```powershell
target\debug\DLO.exe serve --install <Conan install folder>
```

`serve` runs as that install's Overwatch until Ctrl+C. It refuses to run as administrator
(`overwatch_elevated`): start it from a normal, unelevated prompt. It claims the install
(a second `serve` for the same install is refused) and listens on
`\\.\pipe\Mosaic-Conan-Manager-<install path>`, open to the current user on this machine
only. Its one line on stdout is a JSON start report: `{"serving": …}` with its pipe, or
`{"refused": …}` with its typed error.

In another prompt, use the CLI to ask the running Overwatch for its current snapshot:

```powershell
target\debug\DLO.exe status --install <Conan install folder>
```

`status` prints the Overwatch's snapshot as JSON, including state, reason, server PID and
creation time, last exit, record problems and action permissions. If no Overwatch is
running, it reports `overwatch_not_running`; it does not inspect the server on its own.
To manage a Foreign server, copy its exact `server.pid` and `server.created` values
from `status`:

```powershell
target\debug\DLO.exe adopt --install <Conan install folder> --pid <server.pid> --created <server.created>
```

`adopt` asks the Overwatch to record that server and prints the Overwatch's reply as JSON.
The Overwatch refuses a changed identity. Neither command starts or stops a server.

The hold, `<install>\Mosaic-Backups`, keeps copies of the world (slots). Each command needs a
running `serve`, and capture, mount and wipe need the server stopped:

```
target\debug\DLO.exe slots --install <Conan install folder>
target\debug\DLO.exe capture --install <Conan install folder> --name <slot name>
target\debug\DLO.exe mount --install <Conan install folder> --slot <slot name>
target\debug\DLO.exe mount --install <Conan install folder> --conan-backup game_0_backup_1.db
target\debug\DLO.exe wipe --install <Conan install folder>
target\debug\DLO.exe delete-slot --install <Conan install folder> --name <slot name>
```

A verified stop, and a clean exit from outside Mosaic, are copied into a slot by themselves
(the newest 20 are kept). At every stop and before every start, Conan's own rolling backups
are copied into `Mosaic-Backups\conan-archive`, before the next boot thins them; the newest
50 are kept, or the number in `settings.json`'s `archive_keep` (0 turns it off). An archived
copy mounts with `--archived <file>`. A mount and a wipe first move the world into a new slot. A source or
a world that fails its check, or a source from another server build, is refused unless the
matching `--accept-damaged-source`, `--accept-damaged-world` or `--accept-other-build` is given.

To stop the server the Overwatch manages:

```powershell
target\debug\DLO.exe stop --install <Conan install folder>
```

`stop` asks the Overwatch to close the server's control window, as Funcom's launcher does,
and waits, however long the server takes to save and exit; there's no timeout. It prints
how the run ended as JSON and exits 0 only when the stop was verified: `Log file closed`
in this run's log, no `game_0.db-wal`/`-shm` left, and `integrity_check` ok on a copy of
the world made in the Overwatch's data folder. A stop that ended without all of that exits
3, with the reason in the JSON. While it waits it prints the stop's progress to stderr
whenever it changes (whether the server has taken the stop, and whether its CPU and I/O are
moving). A stop the server never received ends with `error[stop_not_delivered]` and exit
1; nothing is retried by itself, and running `stop` again asks anew. Ctrl+C stops the
waiting, never the stop. Asking again while a stop is under way joins it.

When a server is Stalled (its CPU time and I/O stand still) or has no control window to
stop it through, `status` allows a force:

```powershell
target\debug\DLO.exe force-stop --install <Conan install folder> --pid <server.pid> --created <server.created>
```

`force-stop` ends that exact process without letting it finish, so the world is never
verified afterwards (`stopped_unverified`, reason `forced`). It's never automatic.

To start the server:

```powershell
target\debug\DLO.exe start --install <Conan install folder>
```

`start` runs the same checks as `preflight` and is refused by any of them. Otherwise the
Overwatch starts the server's stub with `-Port=` and `-QueryPort=` from `settings.json`, and
nothing else: created suspended and recorded before it runs, outside any job, so nothing that
ends the Overwatch ends the server. `start` waits until the server is ready (its control window
present, and its game and query ports owned), however long its boot takes, and prints it as
JSON: exit 0. What the start went ahead despite is printed to stderr first. A server, or its
stub, that exits before it's ready ends the start with `error[start_failed]`, exit 5. Ctrl+C
stops the waiting, never the start.

The Overwatch refuses to start a server from inside a Windows job that would keep it
(`overwatch_in_job`). Cargo runs everything in one, so an Overwatch started by `cargo run` can't
start a server: run `target\debug\DLO.exe` itself.

To ask whether a start would go ahead now:

```powershell
target\debug\DLO.exe preflight --install <Conan install folder>
```

`preflight` prints a JSON report and changes nothing. It refuses (exit 4) for anything
running from the install folder, a process that can't be inspected but is named like the
server's programs, another program holding the game or query port, a `settings.json` or
`modlist.txt` that can't be read, a mod line that doesn't lead to a readable file, or a
ledger that can't be read. It warns, and doesn't refuse, for a world an unclean exit left
behind (checked on a copy) and for less free memory than the last watched run needed.

The ports are Mosaic's own setting, 7777 and 27015 unless `settings.json` in the install's
data folder says otherwise. Until a GUI writes it, it's edited by hand:

```json
{ "format": 1, "ports": { "game": 7777, "query": 27015 } }
```

It keeps its records in `%LOCALAPPDATA%\Mosaic\conan\<install id>\`, never in the game's
folders: `ledger.json` (the run it manages, and how the last one ended), `journal.jsonl` (every decision, with its
reason), `memoir.log` (its own diagnostics, also copied to stderr when it has a
console), `install.json` (which install the folder belongs to), `settings.json` (Mosaic's
own settings for the install),
`crashes\` (a record of each crash, or of a stop the server died during: its exit code,
what it means, the facts behind the verdict and the run's last log lines; the newest 20
are kept) and `assay\` (the copy of the world an integrity check runs on, removed after
the check). The id is the SHA-1
of the install's path, so moving an install leaves its old folder behind; the Overwatch
then offers it for adoption.

From its start it reports the server's state: Unknown until it has looked, then
Stopped, Foreign (a server it didn't start or can't verify), or Running / Starting /
Stopping / Stalled for the run it manages, with the last run's exit classified (stopped
by Mosaic and verified, stopped outside Mosaic, unverified, or crashed). It touches a
server only when asked to stop or force it, and never a Foreign one. A Foreign server
is managed only after an explicit `adopt`, which records it and nothing more. `discard_ledger`
and `adopt_ledger` are methods on the pipe; they have no CLI subcommand yet.

The workspace build script (`npm run build`) builds every app that has a build
script: today, the Conan window's page (see below).

The TypeScript under `core/bindings/` (the pipe envelope) and `games/conan/bindings/`
(the Conan Overwatch's snapshot, events and method table) is generated from the Rust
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

### The Conan window

```powershell
npm run build -w games/conan/app
cargo build -p mosaic-conan-app --features tauri/custom-protocol
target\debug\mosaic-conan-app.exe
```

The first command bundles the window's page into `games\conan\app\dist`, and fails if the
page came out without its stylesheet. The second builds
its shell with that page inside, under the real content-security policy. The window lists
the installs the Overwatches keep records for, in `%LOCALAPPDATA%\Mosaic\conan\`, and starts
an install's Overwatch when none answers. **Run it directly, never under `cargo run` or
`tauri dev`:** those keep it in a job that would end any Overwatch it started, so it refuses
to start one there (`window_in_job`). With an Overwatch already serving, `npm run tauri dev
-w games/conan/app` gives a live-reloading window that connects to it.

Run the gate before closing a slice:

```powershell
tools\gate.bat
```

It checks layer boundaries, copied helpers, Clippy, Rust tests,
Svelte/TypeScript diagnostics and the tests of `ui\` and of each game's window
(`games\<game>\app\tests\`). Those run on Node's built-in test runner, with no test library
(`node --test "ui/tests/**/*.test.ts"`, or `tools\Gates\ui-test.bat`, which runs each test
folder and fails when one runs no test, or a test file sits outside them). Each gate is a
script in `tools\Gates\` that you can run on its own while iterating. The fixtures in `tools\Gates\tests\` plant a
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
stamp its Git commit and refuse a dirty tree. The Overwatch must exit for installer
replacement and then reattach to any running server without touching it. Publishing
to `Om3ni/Mosaic` is an explicit release action; the build and publishing commands
will be documented when the installer exists.
