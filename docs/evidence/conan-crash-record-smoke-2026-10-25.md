# Evidence: an unwatched exit classified from a rotated log, and the first crash record (2026-10-25)

Approved by the user for this one occurrence. The server was started by the user with
Funcom's launcher; Mosaic never started, stopped or signalled it. The manager read the
server's logs and world folder and wrote only in its own data folder.

- **Build:** `target\debug\mosaic-conan.exe` from the working tree of the 2.3 review fixes
  (uncommitted, on `74441f2`), the tree `tools\gate.bat` passed on.
- **Install:** the DSL test install,
  `C:\Users\micha\Downloads\DedicatedServerLauncher\ConanExilesDedicatedServer`; data folder
  `%LOCALAPPDATA%\Mosaic\conan\be78b19344dbe4abbea5d717f0af1ab6e3933ad4\`, whose format-1
  ledger still named the run adopted in `conan-reckoning-smoke-2026-10-25.md` (PID 28488,
  log stamp `10/25/26 21:36:29`, offset 305,318). Copies of the ledger and journal were taken
  before the run.
- **Client:** the same PowerShell pipe client as the earlier smoke test; it sent `hello` and
  read the welcome snapshot only.

## Read independently before the manager ran

- The log stamped `10/25/26 21:36:29` had been rotated to
  `ConanSandbox-backup-2026.10.26-03.20.16.log` (433,046 bytes) by the next boot. It holds
  **no `Log file closed`**. Its last line is `[2026.10.26-03.20.16:642][741]BattlEyeLogging:
  BattlEyeClient: ClientLoadingScreenStopped`, 23:20:16 local.
- A new server ran: PID 5008, created 03:29:27.0460306 UTC, its log `ConanSandbox.log`
  stamped `10/25/26 23:29:27`. `game_0.db-wal` and `-shm` were present (held by it).

## What the manager did (one `serve`, about one minute)

| Observed | |
|---|---|
| Classification of run 28488 | **Crashed**, unwatched: `log_closed: false`, `exit_code: null`, `world_files_left: null` (another server held the world), `recoverable: false` (adopted) |
| Its log | found by its stamp among the `-backup-` files, read from byte 0 to its end in one look |
| Crash record | `crashes\2026-10-26T01-36-28Z-28488\`: `crash.json` (1,085 bytes) with the run's identity, the classification and its facts, the server's `Session CrashGUID` (`UECC-Windows-…`); `log-tail.log`, the run's last 200 lines after offset 305,318 (35,026 bytes) |
| Ledger | read as format 1, written as format 2: `run` cleared, `last_exit` recorded with the record's path |
| Journal | `run_exited_unwatched` (with the record's path), then `state foreign` for PID 5008 |
| Snapshot | `foreign`, PID 5008 with its control window; `last_exit` as above; no record failures; `can.adopt` allowed (not used) |
| Manager stopped (`Stop-Process` on its PID, checked by name) | the server still running, PID 5008 |

A defect found by this run and fixed after it: the memoir printed `Crashed (clean)` for a
class with no reason; it now prints the class alone.

## Not shown by this run

- **How run 28488 actually ended.** The log simply stops, at 23:20:16 local; whether the
  process was killed, crashed or closed some other way was not observed by the manager (none
  ran). *Verify* with the user's account of that evening: if it was closed through the
  launcher or its window, a clean close that leaves no `Log file closed` would contradict
  `CLAUDE.md` §9 and needs its own evidence.
- A watched crash on a real server (the stand-in proofs cover it), and the exit code, uptime
  and totals that only a watched exit carries.

## Update 2026-10-26: how run 28488 ended

The user's account: the server was shut down cleanly, with the launcher's shut-down button.
Read-only, from the run's log, Funcom's launcher logs (`DedicatedServerLauncher\Logs\`) and
the Windows Application event log; plus a watch of the next run's shutdown (PID 5008, which
the user stopped with the same button while a read-only script sampled its log every 2 s).

| | PID 5008 (watched) | Run 28488 |
|---|---|---|
| Launcher log | `Shutting down the game server` 04:10:27.338 UTC | **no Stop entry**; `[MessageBox] 'Are you sure you want to close the Dedicated Server Launcher?' was answered '6'` (Yes) at 03:20:14.727 |
| Server log, exit requested | `FPlatformMisc::RequestExit(0)`, `Engine exit requested (reason: Win RequestExit)` 04:10:27.350 | the same lines at **03:20:12.157** |
| First phase ends | `LogFuncomTelemetryCore: reporting thread stopped`, `ClientState: 5`, `BattlEyeClient: ClientLoadingScreenStopped` 04:10:31.515 | the same lines at 03:20:16.642, **the log's last** |
| Silent teardown | 3 min 51 s without a line, then `LogExit: Preparing to exit.` 04:14:22.382 | never ends in the log |
| Finish | `Game engine shut down` 04:14:25, `LogExit: Exiting.`, `Log file closed` 04:14:42.657; process gone by 04:14:44.8; no `-wal`/`-shm` left | none |
| Launcher | `**** Server is stopped ****` 04:14:43.615; the launcher stayed open | closed at 03:20:14 |

- **Run 28488 was asked to exit cleanly and died during the silent teardown**, after its
  first shutdown phase and before `Preparing to exit`. Its save was never confirmed by a
  clean exit; the manager's Crashed (unverified) is what the facts support.
- **What ended it is not established.** No Application Error or Windows Error Reporting event
  between 23:10 and 23:32 local; no crash dump. The launcher's binary has no job-object
  imports (`CreateJobObject`, `AssignProcessToJobObject`: absent; `TerminateProcess`: one
  reference, the Zombie Check's helper, `conan-official-launcher-shutdown.md` finding 3), so
  the launcher's exit doesn't end the server through a job. The exit request arrived 2 s
  before the close was confirmed and with no Stop logged, so the launcher's close path
  appears to post the request itself. *Verify*, with approval, on the test install: Stop,
  then close the launcher during the silent phase, and watch whether and when the server
  process ends.
- **Funcom's Zombie Check came within 41 s of killing a healthy shutdown.** It is set to
  kill after 5 minutes without an answer. Tonight's silences: 3 min 44 s (00:32–00:36 UTC),
  4 min 19 s (00:57–01:01 UTC) and 3 min 50 s (04:10–04:14 UTC); the launcher logged each as
  `The Game Server is not answering - Been a Zombie for …` and `The Zombie Check is setup
  to kill the server process after 5 minutes without answer`. This adds to
  `conan-automation.md` §3 (2 min 58 s) and to `CLAUDE.md` §2's 4 min 51 s.

## Update 2026-10-26, later: run 28488 was force-terminated

The user's account: after the shutdown began, they force-terminated the server. That is what
ended it during the silent teardown; the launcher did not. The *verify* above (closing the
launcher during a shutdown) is withdrawn as the cause of this exit. What remains observed: the
server received a clean exit request at 03:20:12.157 with no Stop in the launcher's log, 2 s
before the launcher's close was confirmed. Run 28488 is the first real example of an exit
requested cleanly and then forced before `Log file closed`; the manager's Crashed (unverified)
classification, from the log alone, matched what happened.
