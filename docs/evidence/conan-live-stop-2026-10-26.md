# Evidence: the first live Mosaic stop, verified (2026-10-26)

The Phase 3 live proof (build plan, Phase 3 🖐; regression cases 1 and 2), approved by the
user for this occurrence. One Mosaic stop of a real Conan server, checked afterwards by means
independent of the manager.

## Setup

- **Install:** the Funcom DSL test install,
  `C:\Users\micha\Downloads\DedicatedServerLauncher\ConanExilesDedicatedServer`, server build
  as installed there (unchanged since `conan-run-identity.md`).
- **Server:** started by the user through Funcom's launcher (DSL v1.10.00, PID 11968), which
  stayed open throughout. Stub PID 30392, Shipping PID 21708, created
  `2026-10-26T16:09:16.8807583Z`, command line `ConanSandbox /Game/Maps/ConanSandbox/ConanSandbox
  -MaxPlayers=40`. No players.
- **Manager:** this worktree's `target\debug\mosaic-conan.exe` (slices 3.1 and 3.2, uncommitted
  on top of `e596214`), with a scratch `LOCALAPPDATA` in the session scratchpad; the user's
  `%LOCALAPPDATA%\Mosaic` was not used. Started under the running server, which it reported
  Foreign; adopted through the CLI with the snapshot's PID and creation time.
- **Launcher settings, read before the stop** (read-only):
  - `ServerSettings.ini`: `DedicatedServerLauncherAutoRestartEnabled=False` and
    `DedicatedServerLauncherStartIfNotRunningEnabled=False`.
  - `Game.ini`: `RconEnabled=False`, so this stop also ran **with RCON off**.
  - `DedicatedServerLauncher.ini`: `ZombieCheckEnabled=True`, `ZombieCheckTimeDelay=518700`
    (300 s; the DSL's times are seconds mod 86400, `conan-automation.md` §2).
  - The user couldn't turn the Zombie Check off with the server up. The engineer chose to
    stop at once rather than reboot first, since a reboot needed one shutdown under the same
    check anyway, and observed teardowns grow with uptime.

## Found before the boot

The world's previous run (PID 31360, the 2.4 smoke test's server) had ended **uncleanly**
after that test finished: `ConanSandbox.log` stopped at a status report (05:47:54 UTC) with no
`Log file closed`, and `game_0.db-wal` (16,512 bytes) and `-shm` were left beside the world
with no server running. What ended it is not known. A pre-boot integrity check on a copy was
started, but the user's boot began during the copy (the files changed size under it), so the
copy was discarded unchecked. This boot replayed that `-wal` itself.

## The stop

| UTC | Source | Event |
|---|---|---|
| 16:11:06.79 | manager | adopted run 21708; state Running (ports 7777 and 27015 owned, CPU and I/O moving) |
| 16:12:45.556 | manager | `stop` recorded, then `WM_CLOSE` posted to the control window (`stop_requested`) |
| 16:12:45.601 | server | `FPlatformMisc::RequestExit(0, …)`, 45 ms later |
| 16:12:45.625 | server | `PreExit Game`, `BeginTearingDown` |
| 16:12:46.06 | server | game net driver shut down |
| 16:12:46.60 | manager | `stop_acknowledged`: control window gone |
| 16:12:51 | world | `game_0.db` last written (file time, local 12:12:51) |
| 16:12:52.050 → 16:16:33.364 | server | **log silent for 3 min 41 s** |
| 16:13:53.092 | DSL | "The Game Server is not answering - Been a Zombie for 1 minute" and "The Zombie Check is setup to kill the server process after 5 minutes without answer" |
| 16:16:33.378 | DSL | "answering again after being Zombie for 3 minutes, 40 seconds" |
| 16:16:52.252 | server | `LogExit: Exiting.` (16:16:52.229), then `Log file closed, 10/26/26 12:16:52` |
| 16:16:52.70 | manager | exit code 0 through the held handle; `world_assayed` result `sound`; `run_exited` class `stopped_by_mosaic`, reason null |
| 16:16:52.78 | CLI | `mosaic-conan stop` returned, exit 0 |
| 16:16:53.389 | DSL | "Server is stopped" |

The manager's journal holds exactly: `state` foreign, `state` running, `stop_requested`,
`state` stopping, `stop_acknowledged`, `world_assayed` (sound), `run_exited`
(`stopped_by_mosaic`), `state` stopped. **It never reported Stalled**, across ~99 s of idle
running (about 1.5 to 3.5 min of uptime, no players) and the whole teardown. Nothing was sent
to the server after the one `WM_CLOSE`.

## Checked afterwards, independently of the manager

- Shipping and stub processes gone; the launcher still open.
- `game_0.db-wal` and `-shm` gone; `game_0.db` 1,040,384 bytes.
- `Log file closed` present after this run's `Log file open, 10/26/26 12:09:17`.
- A byte-identical copy (same SHA-256) checked with Python's `sqlite3`: `integrity_check` = ok;
  `actor_position` 165, `buildings` 99, `properties` 416; `journal_mode` wal. The copy was
  deleted afterwards.
- The manager's own `assay\` folder held no copy after its check.

## What this shows

- **Regression case 1 (save survives Stop, RCON off):** the stop half holds on a real server:
  current-run clean exit, no `-wal`/`-shm`, integrity ok on a copy, with RCON off. The
  restart half and the mod-item survival belong to slice 4.3 and the Phase 4 proof.
- **Regression case 2 (no clock kills):** Mosaic waited through 3 min 41 s of log silence and
  acted on nothing but the process exit. **Funcom's Zombie Check called the same healthy
  shutdown a zombie for 3 min 40 s, 80 s short of its own kill.** This is the third such
  sighting (`conan-automation.md` §3; `conan-official-launcher-shutdown.md`, update of
  2026-10-26). A longer teardown (4 min 51 s has been observed) under this launcher setting
  would have been killed by the launcher, not by Mosaic.
- **Duration:** 4 min 7 s from request to exit at about 3.5 min of uptime, in the range of
  the earlier observations (68 s to 5 min 23 s).

## Still to verify

1. Stalled against a longer idle run: this run was idle for only ~99 s under the manager. The
   *verify* on `pulse::FLAT_LOOKS` (`conan-lifecycle.md`, amendment of 2026-10-26, item 3) is
   supported, not closed.
2. A stop with Zombie Check off, or under a manager with no launcher present, so that no
   third-party timer is in the loop at all.
3. What ended the 2.4 smoke test's server (PID 31360) uncleanly after that test.
4. The integrity check's duration on a production-size world (`TODO.md`).

## Update 2026-10-26, evening: the next boot died of memory exhaustion

The user booted the same install through the launcher, with its Zombie Check now off, for
the stop of "Still to verify" item 2. It never got that far:

- Shipping PID 17588, created `2026-10-26T20:42:44.4894100Z`; `Startup report` (query
  port 27015) at 20:43:13.197.
- At 20:44:47.284 the server log says `Ran out of memory allocating 22069248 (21.0 MiB) bytes
  … The paging file is too small for this operation to complete.`, `Crash in runnable thread
  Background Worker #0`, then `RequestExit(1, …ExceptionHandler)`. No `Log file closed`. The
  process was gone by 20:44:49.65 (not watched by any manager, so its exit code is unknown).
- `game_0.db-wal` (1,021,792 bytes) and `-shm` were left beside the world.
- The user reports VS Code, Claude Code, the Conan devkit and the launcher were all running,
  and the graphics driver collapsed at the same time. About ten minutes later the machine
  had 18.5 GB of 31.9 GB free and 24.0 GB committed of a 58.3 GB limit. So the commit limit
  was reached for a while by something other than the server; what is not known.
- **Read-only counter samples** (CPU time plus the six I/O counters through
  `Win32_Process`, once a second, from 12 s after creation to the crash): 99 samples, and
  **no interval where both CPU and I/O stood still**, including ~94 s after the startup
  report. This supports the `pulse::FLAT_LOOKS` *verify* (item 1) a little more. It isn't a
  long idle run.

No Mosaic manager was running and nothing was sent to the server. The next boot replays
the `-wal` itself, as it did after the 2.4 server's unclean end.
