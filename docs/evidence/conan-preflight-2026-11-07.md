# Evidence: the start preflight against the two real installs (2026-11-07)

Read-only, closing slice 4.1. No server was started, stopped or sent anything: none was
running, and the only Conan process on the machine was the game client, from `D:\Steam`,
which is neither install.

## Method

For each install: every file's path, size and last write listed; `mosaic-conan serve`
started with `LOCALAPPDATA` pointed at a scratch folder, so the user's own data folder was
not used; `status` and `preflight` called through the pipe; the manager ended; the file list
taken again and compared. The manager's records, and the world copy the check made in them,
were deleted afterwards.

## Results

| | Funcom DSL test install | Old Mosaic install (`C:\Mosaic\ConanExilesDedicatedServer`) |
|---|---|---|
| State | Stopped | Stopped |
| `preflight` exit code | 0 | 0 |
| `clear` | true | true |
| Ports checked (no `settings.json`) | 7777, 27015 | 7777, 27015 |
| Mod lines, all resolving | 7 | 1 |
| Warnings | none | `last_exit_unclean` |
| World check on a copy | not needed | `sound` |
| Files in the install | 487 | 470 |
| Files changed | 0 | 0 |

Free memory was 6.5 GiB physical and 24.5 GiB commit, with the game client holding about
14.5 GiB. No footprint exists for either install, because no manager has yet watched a run
to its exit there with this build, so `memory_short` wasn't exercised.

## What this shows

1. **Real `modlist.txt` files parse and resolve.** Both are absolute paths, as
   `conan-mods.md` finding 1 says, so the absolute-path refusal doesn't reject a real list.
2. **The check sees the old install's unclean exit.** The 276,072-byte `-wal` beside its
   world was last written 2026-10-17 17:11, and that run's log ends the same minute in a
   status report with no `Log file closed`: the old Mosaic's hard kill (`CLAUDE.md`, the
   worked example). The world passes `integrity_check`, which proves nothing about its game state
   (`CLAUDE.md` §4). The report says so, and warns rather than refuses, as decided.
3. **A running game client holds neither 7777 nor 27015,** so it doesn't block a Start.
4. **The preflight changed nothing in either install,** by size and last write of every file.

## Not shown

- A real server's refusal (`install_in_use`, `port_in_use`): proven only against the
  stand-in, in `games/conan/manager/tests/preflight.rs`. It belongs to the Phase 4 live proof
  (regression case 6).
- `census_incomplete` from a process that really can't be inspected: proven only in
  `muster.rs` unit tests, since planting one needs another user or elevation.
- `-Port=` and `-QueryPort=` honoured for non-default values: still *verify*, at 4.2's live
  boot (`conan-ports-2026-11-01.md`).
