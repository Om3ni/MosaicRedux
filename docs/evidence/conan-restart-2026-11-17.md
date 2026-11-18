# Conan: Restart, Stop and the start's refusals on a real install (2026-11-17)

The live proof of slice 4.3 (build plan, Phase 4 🖐; regression cases 1, 2 and 6), approved by
the user for the run as listed: Start, a second Start refused, two Restarts, the mod-item test,
Stop, and a port collision refused. The mod-item test was deferred by the user during the run
(below). Times are UTC (the run was the evening of 2026-11-17, local); manager facts are from its
journal, server facts from its own log, and the rest were read independently of the manager.

## 1. Setup

- **Install:** the Funcom DSL test install (`…\Downloads\DedicatedServerLauncher\ConanExilesDedicatedServer`),
  the one every live proof uses from now on (user, 2026-11-17: either install is disposable for
  this, as long as one is used consistently). Seven mods, one local
  (`VivariumAdminAssets.pak`, last written 2026-11-07) and six from the Workshop.
- `Game.ini`: `RconEnabled=False`, so every stop here ran **with RCON off**.
- **Manager:** this tree's `target\debug\mosaic-conan.exe` at `359bd02` (slice 4.3), started
  with `Start-Process`, outside cargo, with `LOCALAPPDATA` pointed at a scratch folder holding
  `settings.json` (game port 7787, query port 27025). Mosaic's real data folder for this install
  (a format-2 ledger from an earlier slice) was read once and never written.
- **Before the start:** nothing running from the install, no `-wal`, Funcom's launcher closed by
  the user. The Dev Kit was open: 5.1 GiB physical and 12.5 GiB commit free.

## 2. Timeline

| Time | Source | Event |
|---|---|---|
| 01:16:30 | manager | preflight clear (no refusals, no warnings, 7 mods resolve); start requested; stub created suspended, recorded, resumed |
| 01:16:31 | manager | server 42660 identified as the stub's child |
| 01:17:01 | manager | ready (control window, 7787 and 27025 owned): `start_done`, `ports_as_asked: true` (32 s by the CLI) |
| ~01:17:10 | CLI | a second `start`: `error[already_running]`, exit 1; one stub and one server run |
| 01:17:28 | manager | Restart 1: `WM_CLOSE` posted (`stop_requested`, log mark 294356), `restart_requested` |
| 01:17:28.811 | server | `Engine exit requested (reason: Win RequestExit)` |
| 01:17:29 | manager | `stop_acknowledged`, fact: "Engine exit requested in the run's log" |
| 01:19:23.972 | server | `LogExit: Exiting.`, `Log file closed` (teardown 1 min 55 s) |
| 01:19:25 | manager | exit code 0, world assayed sound, `stopped_by_mosaic`; the stop's `op_done`; `restart_stopped` |
| 01:19:26 | manager | the restart's start requested (`start_requested` names the restart); server 42904 identified |
| 01:19:59 | manager | ready: `start_done`; then the start's `op_done`, then the restart's (151 s by the CLI) |
| 01:20:38 | manager | Restart 2: `stop_requested`; the server logs `Engine exit requested` at 01:20:38.737 |
| 01:20:39 | manager | `stop_acknowledged` by the run's log |
| 01:23:41.688 | server | `Log file closed` (teardown 3 min 3 s) |
| 01:23:42 | manager | exit code 0, assayed sound, `stopped_by_mosaic`; start follows; server 18360 created 01:23:44 |
| ~01:24:12 | manager | ready; the restart's `op_done` ok (214 s by the CLI) |
| — | user | the Dev Kit closed (commit free went from 6.5 GiB to 18.5 GiB); the mod-item test deferred |
| 01:34:41 | manager | Stop: `stop_requested`; the server logs `Engine exit requested` at 01:34:41.628 |
| 01:34:42 | manager | `stop_acknowledged` by the run's log |
| 01:38:16.537 | server | `Log file closed` (teardown 3 min 35 s) |
| 01:38:17 | manager | exit code 0, assayed sound, `stopped_by_mosaic` (216 s by the CLI) |
| after | test | UDP 7787 held by a Python listener: `preflight` exit 4, `port_in_use` (7787, game, the listener's PID); `start` exit 1, `port_in_use`; nothing ran; port released |

## 3. Read independently of the manager

- **Each old run's own log**, found afterwards by its `Log file open` stamp among the rotated
  `-backup-` logs: `Engine exit requested (reason: Win RequestExit)`, then `LogExit: Exiting.`
  and `Log file closed`, for all three runs.
- **Processes** (`Win32_Process`, by path under the install): one stub and one server while
  running, the server the stub's child, the stub the manager's; none after the Stop.
- **The server's UDP ports** (`Get-NetUDPEndpoint`), run 1: 7787, 7788, 14001, 27025.
- **After the Stop:** no `game_0.db-wal`, no `-shm`; `integrity_check` on a copy made in the
  scratch folder = ok, with `actor_position` 145, `buildings` 90, `properties` 314, the same as
  after the 2026-11-08 boot (no one played in between).
- **The port collision:** the listener owned 7787 (`Get-NetUDPEndpoint`) while both refusals
  were given, and nothing ran from the install; after it ended, 7787 was free and the install
  Stopped with Start allowed.
- **Records:** the scratch ledger ended at format 9 with no run, stop, start or restart; no crash
  record was written; the real `%LOCALAPPDATA%` ledger was still format 2.

## 4. Findings

1. **Restart is a verified stop, then a start, on a real server** (regression case 1, the restart
   half). Twice: each stop passed the whole clean-exit check (`Log file closed` after the run's
   open line, exit code 0, no `-wal`/`-shm`, integrity ok on a copy), and only then did the
   start begin, within about a second, as the next look found the install empty. The three
   outcomes came once each and in order: the stop's, the start's, then the restart's.
2. **Every stop was acknowledged by the run's log, one second after `WM_CLOSE`** (the user's
   decision of 2026-11-08, first seen live): `Engine exit requested` at or after the stop's
   mark, before the control window went, which wasn't timed.
3. **Teardowns of 1 min 55 s, 3 min 3 s and 3 min 35 s** were seen through with no clock acting
   (regression case 2), after uptimes of about 1, 1 and 11 minutes, with no players.
4. **A second launch and a held port are refused before anything is spawned** (regression case 6,
   the open item of `conan-start-2026-11-08.md`): Mosaic's `already_running` while its server
   runs, so the server's own "Server already running" refusal was never reached; and
   `port_in_use`, naming the process that holds the port.
5. **The last run's peaks were far above the 4.2 boot's:** run 18360, about 11 minutes up with no
   players and then stopped, peaked at a 9.96 GB working set and 11.09 GB commit; the 4.2 run,
   stopped 30 s after ready, at 6.20 GB and 6.33 GB. The start preflight's memory warning compares
   with the last watched run's peaks, so a footprint from a short run understates what the
   server needs. *Verify:* when in the run the peak comes (during the teardown, or growing with
   uptime). With the Dev Kit open (15.3 GiB of commit), 6.5 GiB was free while this server held
   6.2 GiB; at its 11.09 GB (10.33 GiB) peak that would have left about 2.4 GiB, before any cook.

## 5. Not observed

- **The mod-item A/B under Mosaic restarts:** deferred by the user until a GUI exists. A
  Workshop mod picks up an upload as a fact, and the server reads every `.pak` at boot
  (`CLAUDE.md` §9), so a restart carries a cook; the item's logic surviving a Mosaic restart
  in game is still unobserved.
- A Stop or a force during a real restart, a manager lost during a real restart, a restart halted
  by an unverified stop, and `op_status` against a real server: stand-in proof only.
- Refusal of a start by a process running from the install that Mosaic doesn't manage (the rest
  of case 6).
- The control window's own timing at a Mosaic stop of these runs.
