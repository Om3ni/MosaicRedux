# Conan: the window closed and reopened mid-stop on a real install (2026-11-17)

The live proof of slice 5.2 (build plan, Phase 5: "close and reopen the GUI mid-stop: the server
is untouched and the state comes back true", regression case 3), approved by the user for the
run: one Start and one Stop of the DSL test install, both clicked by the user in the window, and
the window closed while the server was stopping. Times are UTC (the run was the evening of
2026-11-17, local); manager facts are from its journal, server facts from its own log, window
facts from screenshots, and the rest were read independently of the manager. §6 records the
window run as administrator afterwards, with no server started.

## 1. Setup

- **Install:** the Funcom DSL test install (`…\Downloads\DedicatedServerLauncher\ConanExilesDedicatedServer`),
  as for every live proof. Seven mods in `modlist.txt`. `Game.ini`: `RconEnabled=False`, so the
  stop ran **with RCON off**.
- **Window:** `target\debug\mosaic-conan-app.exe`, built from `425c7b0` (slice 5.2) with the fix
  to the page's build of §4.5, its page embedded (`tauri/custom-protocol`) under the real
  content-security policy. **Manager:** `target\debug\mosaic-conan.exe` at `425c7b0`.
- The window was started with `Start-Process`, outside cargo, with `LOCALAPPDATA` pointed at the
  scratch folder of the 4.3 proof (`settings.json`: game port 7787, query port 27025; a format-9
  ledger with no run, its last exit the 4.3 Stop, "stopped by Mosaic"). No manager was running:
  **the window started the install's manager itself** (PID 23936). Mosaic's real data folder for
  this install was never written: its ledger is still format 2, last written 2026-10-26.
- **Before the start:** nothing running from the install, no `-wal`, no `-shm`; Funcom's launcher
  and the Dev Kit closed.
- **A watcher script** looked every 2 s, by the CLI's `status` (the manager's state and server
  PID), by `Get-Process` (the window), and by `Win32_Process` (the manager, and every process
  whose program is under the install), and logged each change. When it saw the window gone while
  the server was Stopping, it waited 15 s, looked again, and then reopened the window, with the
  same data folder, and took screenshots (`PrintWindow`).

## 2. Timeline

| Time | Source | Event |
|---|---|---|
| 04:11:34 | manager | started by the window (PID 19624, its parent), unelevated: holds the install, records in the scratch folder |
| 04:11 | window | the DSL install, Stopped, its last run the 4.3 Stop (process 18360, "Stopped by Mosaic, verified") |
| 04:12:34 | manager | **the user's Start**: preflight clear (no refusals, no warnings); `start_requested` with `-Port=7787 -QueryPort=27025`; stub 30844 created suspended, resumed; server 39824 identified |
| 04:13:04 | manager | ready: `start_done`, `ports_as_asked: true`; the start's `op_done` ok (29.6 s) |
| 04:13:11 | manager | **the user's Stop**: `WM_CLOSE` posted (`stop_requested`, log mark 282530); Stopping |
| 04:13:12 | manager | `stop_acknowledged`, fact: "Engine exit requested in the run's log" |
| 04:13:12 | disk | `game_0.db` last written |
| 04:13:39 | watcher | **the user closed the window**, mid-stop: manager 23936, stub 30844 and server 39824 all present; Stopping |
| 04:13:54 | watcher | 15 s later, unchanged; the window reopened (PID 8792) |
| 04:14:01 | window | Stopping "for 49 s", server 39824, the stop under way: "the server took it"; CPU and I/O moving |
| 04:14:26.888 | server | `Log file closed` (teardown 1 min 15 s after `WM_CLOSE`) |
| 04:14:28 | manager | exit code 0; world assayed sound; `run_exited` `stopped_by_mosaic`; the stop's `op_done` ok |
| 04:14:30 | watcher | no process from the install; Stopped |
| 04:14:33 | window | Stopped, "stopped by Mosaic, verified"; its last run process 39824, exit code 0 |

## 3. Read independently of the manager

- **Processes** (`Win32_Process`, by path under the install): one stub and one server from the
  start until 04:14:28, none after. The manager, PID 23936, ran throughout, through the window's
  close and reopening.
- **The run's log:** `Log file closed` at 04:14:26.888.
- **After the Stop:** no `game_0.db-wal`, no `-shm`; `integrity_check` on a copy made in the
  scratch folder = ok, with `actor_position` 145, `buildings` 90, `properties` 314, the same as
  after the 4.3 proof (no one played in between).
- **The CLI's `status`** afterwards: Stopped, last exit `stopped_by_mosaic`, process 39824, exit
  code 0.

## 4. Findings

1. **Closing the window mid-stop left the manager and the server untouched, and the reopened
   window showed the true state at once** (regression case 3, mid-stop): Stopping, with the stop
   under way and the server's activity, then Stopped and verified when the manager had verified
   it. Nothing in the window's close or reopening appears in the manager's journal.
2. **The window's Start and Stop reached the manager as the user's clicks,** the first live use of
   the window's controls; each operation's outcome came once (`op_done`), and the stop passed the
   whole clean-exit check with RCON off (regression case 1, the stop half, again).
3. **The window started its own manager, unelevated, and the manager outlived the window** that
   started it (`gui-plumbing.md`, amendment of 2026-11-17, items 2 and 4).
4. **A teardown of 1 min 15 s** after about 7 s of uptime past ready, with no players: shorter
   than the 4.3 proof's (1 min 55 s to 3 min 35 s, after 1 to 11 minutes up).
5. **The window's page built without any of its styles** when the build ran from a working folder
   spelled with a lower-case drive (`c:\…`, as this session's terminal hands it over), found while
   building for this run, before it. Traced with a logging plugin: with Vite's root `c:/…` and its
   module ids `C:/…`, vanilla-extract (`@vanilla-extract/vite-plugin` 5.2.6, Vite 7.3.7) compiled
   the class names and dropped every rule, without a warning; with the root `C:/…`, every build
   had its stylesheet. Fixed by giving the build its folder as the filesystem spells it, and
   guarded: a page build without a stylesheet now fails. The stand-in screenshots of slice 5.2
   came from Vite's dev server, which is why they didn't show it.

## 5. Not observed

- **The window closed and reopened with the server Running,** and a manager lost under a real
  server showing Unknown, then the true state on reconnecting: stand-in proof only (the rest of
  case 3). The Hub's half waits for slice 7.2.
- **The toasts the user saw** for the Start and the Stop requests and the start's outcome; the
  stop's outcome was never said, by design, as the window that asked for it had closed.
- Restart, Adopt and Force clicked in the window against a real server.
- The secondary logon service's process being out of any job of an elevated window's: the
  window here was in none.

## 6. The window run as administrator (after the proof)

The one *verify* of slice 5.2's build choices (`gui-plumbing.md`, amendment of 2026-11-17, later,
item 4): whether a window run as administrator starts its manager unelevated, and hears its start
report through `CreateProcessWithTokenW`. With the proof's window and manager ended and nothing
running from the install, the user started the same `mosaic-conan-app.exe` from Explorer with
**Run as administrator** and accepted the UAC prompt; nothing was clicked in the window, so no
server could start. Mosaic's real data folder for this install was copied aside first.

- **The window**, 04:19:00: elevated (its token's `TokenElevation`), the user's own account, its
  parent `explorer.exe`. It read the real `%LOCALAPPDATA%` and showed the DSL install Stopped,
  its last run "Crashed" (the record of 2026-10-26 in that folder).
- **The manager it started**, 04:19:01: **not elevated**, the same user, its parent the window.
  Its memoir, in the real data folder: listening on the install's pipe, the window connected as
  Operator, state Stopped. So its start report came back through the pipe on that path, and the
  window connected to it.
- **The real ledger** stayed format 2, last written 2026-10-26: read, and held as format 9, but
  not written, as nothing happened that it records. The memoir gained this run's lines and the
  journal one entry (97 bytes); `install.json` and the crash record were unchanged.
