# Evidence: slice 2.3 against a real server, Foreign → Adopt → Running → reattach (2026-10-25)

Approved by the user for this one occurrence. The server was started by the user with
Funcom's launcher; Mosaic never started, stopped or signalled it.

- **Build:** `target\debug\mosaic-conan.exe` from the working tree of slice 2.3 (uncommitted, on
  `c6a26c4`), the tree `tools\gate.bat` passed on.
- **Install:** the DSL test install,
  `C:\Users\micha\Downloads\DedicatedServerLauncher\ConanExilesDedicatedServer`; data folder
  `%LOCALAPPDATA%\Mosaic\conan\be78b19344dbe4abbea5d717f0af1ab6e3933ad4\`, created by this run
  (none existed before).
- **Client:** a PowerShell named-pipe client in the session scratchpad
  (`smoke\pipe-client.ps1`), standing in for the CLI client that slice 2.4 builds.

## Procedure and what was observed

| Step | Observed |
|---|---|
| Server booted by the user | PID 28488 (Shipping), created 01:36:28.2577865 UTC; query port 27015 owned ~25 s later |
| `serve` started, unelevated | `Foreign`: PID 28488, role `server`, started by its stub, control window present, CPU used; `can.adopt` allowed; ledger `fine`; no orphans, no record failures |
| `adopt {pid: 28488, created}` | reply names the run and `…\Saved\Logs\ConanSandbox.log`; then `Running`, origin `adopted`, game port 7777 and query port 27015 from the run's log, both owned |
| Manager killed (`Stop-Process -Force`) | server still alive |
| New `serve` | `Running` for PID 28488 from the ledger alone, no Adopt; `can.adopt` denied `not_foreign`; memoir: "watching run 28488 by its handle" |
| Manager killed again | server still alive |

The ledger recorded the stub (PID 26996, created 01:36:28.2126127 UTC), the log open stamp
`10/25/26 21:36:29` (local) and the offset at adoption (305,318 bytes). The stamp landed **1 s
after the process's creation** (21:36:28 local), inside the 0–2 s seen before
(`conan-run-identity.md`). Journal: `ledger_created`, `state foreign`, `adopted`,
`state running`, then `state running` again from the second manager.

## Not shown by this run

- An exit of the adopted run, watched or unwatched, on a real server: the stand-in proofs in
  `tests/overwatch.rs` cover them; the user's server was left running.
- Readiness on more boots (`conan-boot-process-facts.md` finding 3 rests on one boot plus this
  one).
- The manager's record of this run stays in its data folder. When this server stops while no
  manager runs, the next `serve` classifies its exit from the log and the world.
