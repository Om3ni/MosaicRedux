# Evidence: how Funcom's own launcher stops a Conan server (2026-10-17)

Static analysis of Funcom's **Dedicated Server Launcher v1.10.00** (DSL):
- File: `C:\Users\micha\Downloads\DedicatedServerLauncher11000.exe`, 4,814,184 bytes.
- Authenticode signature valid; signer `CN=Funcom Oslo AS`.
- A native 64-bit program (no .NET), not an installer. It was never run.

Method: read-only reads of the binary's strings and imports, plus x64 call sites decoded
by hand. Tools: `pestrings.py`, `pecalls.py`, `pexref.py`. They were written in the session
scratchpad and should move to `tools/` if they're kept. Addresses below are RVAs into that
exact file.

## Findings

| # | Finding | Evidence |
|---|---|---|
| 1 | **Normal Stop / scheduled restart = post `WM_CLOSE` to the server's window.** No RCON, no kill. After logging "Shutting down the game server" it loads the server PID, finds that PID's visible top-level window, calls `PostMessageA(hwnd, 0x10 WM_CLOSE, 0, 0)`, sets a "shutting down" flag, then waits for the process to exit. | `0x4e425` string ref; `0x4e497 mov ecx,[rbx+0x4940]` (PID); `0x4e49d call 0x11a1e0` (find window: `EnumWindows` + `GetWindowThreadProcessId` + `GetWindow` + `IsWindowVisible` at `0x11a1fd`/`0x11c5dd..0x11c601`); `0x4e4b0 lea edx,[r9+0x10]` with r9=0 → Msg 0x10; `0x4e4b4 call PostMessageA`. No `TerminateProcess` on this path. |
| 2 | **RCON is used only for warnings.** Three timed "message before shutdown" slots plus the web page's broadcast. The only RCON verb string in the binary is `broadcast`. No RCON shutdown or save verb exists. | strings "First/Second/Third Rcon message before shutdown", `broadcast` |
| 3 | **Force-kill exists only in the opt-in "Zombie Check".** If the server stops answering for a configured time (`ZombieCheckEnabled`, `ZombieCheckTimeDelay`), it runs `StopProcess(pid, 1000)`: `OpenProcess(SYNCHRONIZE\|PROCESS_TERMINATE)`, then `EnumWindows` posting `WM_CLOSE`, then `WaitForSingleObject(h, 1000)`, then **`TerminateProcess` only if the wait timed out**. | function `0x11bda0` (decoded); its sole caller `0x51d96` passes `mov edx,0x3E8`; surrounding strings "The Game Server is not answering", "Trying to kill the server process after %s without answer", "Looks like this is an unkillable Zombie :'(" |
| 4 | **Process identity by install location, one launcher per install.** A named mutex `DedicatedServerLauncher-%s` per installation; refuses "a dedicated server … running from an unexpected location". | `0x4eaac CreateMutexA`; strings at `0x4eaf1`, `0x4eb8a`, `0x4ec1d` |
| 5 | **Launch arguments:** `ConanSandboxServer.exe` plus ` -MULTIHOME=`, ` -MULTIHOMEHTTP=`, ` -useallavailablecores`, ` -MaxPlayers=`. **No `-log`.** | strings near `0x4e690..0x4e760`; no `-log` string anywhere |
| 6 | **Reference behaviours:** early shutdown when no players are connected during a countdown; minimum uptime before an automatic restart; backups after the server has stopped; .bat hooks before/after backups; mod check every N minutes; Discord; web status page (start / stop / restart / delayed restart / broadcast, with login); CPU affinity; autostart via the `Run` key; Live and Public Beta as separate installs. | strings throughout |

## Related observations on this machine

- Both `ConanSandboxServer.exe` and `ConanSandboxServer-Win64-Shipping.exe` are **GUI
  subsystem** (PE subsystem 2), not console. Without `-log` there is no console, so
  `WM_CLOSE` goes to a GUI window, not through a console-close event and its OS time limit.
- **The untouched Steam server** (`D:\Steam\steamapps\common\Conan Exiles Dedicated Server`)
  ran once, 2026-09-28, with command line `-Messaging`.
  - It began a graceful exit: `Engine exit requested` at 23:59:03.942, then teardown.
  - It **died 3.5 s in**: the DB was written at 23:59:07.32 and the log stops at
    23:59:07.49, with no `LogExit: Exiting.` and no `Log file closed`.
  - That's an *interrupted* shutdown. The cause is unknown.
  - "Win RequestExit" is UE's generic reason string and doesn't identify the exit's source.
- **The old Mosaic's Conan stop was `taskkill /T /F`**, preceded by RCON `SaveWorld` only
  when RCON was enabled. That is the DSL's last-resort Zombie behaviour applied to every
  stop, minus the graceful attempt. All five 2026-10-17 Mosaic logs end with no exit
  sequence.

## Observed: a vendor shutdown, end to end (2026-10-17)

The user ran the DSL (installed at `C:\Users\micha\Downloads\DedicatedServerLauncher\`) and
stopped its server once. Its own server and launcher logs show:

| UTC | Source | Event |
|---|---|---|
| 00:26:46.968 | DSL log | `Shutting down the game server` (posts `WM_CLOSE`) |
| 00:26:47.001 | DSL log | `Reloaded serversettings.ini file`, plus a key diff (see below) |
| 00:26:49.051 | server | `Engine exit requested (reason: Win RequestExit)` |
| 00:26:52.301 | server | `PreExit Game`, `BeginTearingDown` |
| 00:26:52.381 | server | network shut down |
| 00:26:52.628 → 00:27:51.207 | server | **58.6 s with no log output at all** |
| 00:27:51.207 | server | `LogExit: Preparing to exit.` |
| 00:27:54.744 | server | `LogExit: Exiting.` |
| 00:27:54.766 | server | **`Log file closed`**, 67.8 s after the request |

- **Target window:** the server process (`ConanSandboxServer-Win64-Shipping.exe`, not the
  stub) owns one visible, unowned top-level window, class `Conan Exiles Control Window`,
  title "Conan Exiles". That's what the DSL's find-window routine matches.
- **The save is intact:** that exit's save, copied by Conan to `game_0_backup_1.db` at the
  next boot, passes `PRAGMA integrity_check` = ok (checked on a copy). It has 29 tables:
  `actor_position` 108 rows, `properties` 180, `buildings` 88.
- **The DSL compares `ServerSettings.ini` against its own copy:** many default keys
  "(added)", and its own `DedicatedServerLauncher*` message keys "(removed)". Together with
  the server's boot-time line `Saving ServerSettings File` (2026-09-28 log), this points to
  **the server rewriting `ServerSettings.ini` itself, writing its known keys and dropping
  unknown ones.** This is an input to the config design and needs confirming.

**Design consequences:**
- **A complete clean exit is long.** It took 68 s on a fresh world.
- **It contains a long silent phase,** so a watchdog that treats log silence as a hang would
  kill mid-shutdown. Judge liveness by the process (CPU/IO counters, the exit signal), never
  by elapsed time. That's a locked principle; see the plan §5 rule 8.
- **Verification** = the exit sequence through `Log file closed`, plus the process gone,
  plus `integrity_check` ok.

## Observed: second vendor shutdown, process-sampled (2026-10-17)

The user stopped the DSL server after 18 minutes of uptime. A read-only sampler recorded the
server process every 0.5 s: CPU time, I/O counters, liveness (`GetExitCodeProcess`), opened
with `PROCESS_QUERY_LIMITED_INFORMATION` only. It covered 00:47:38–00:48:26 and
00:49:30–exit; the gaps are while the sampler was being fixed.

| UTC | Event |
|---|---|
| 00:46:50.797 | DSL: `Shutting down the game server` (`WM_CLOSE`) |
| 00:46:50.800 | server: `Engine exit requested`, 3 ms later |
| 00:46:51.453 | network shut down |
| 00:46:56.043 | **`game_0.db` written for the last time (file mtime). The save is done ~6 s in.** |
| 00:46:56.084 → 00:51:47.579 | **log silent for 4 min 51 s.** CPU ≈ one full core in every sample; **zero bytes read or written** |
| 00:51:47.579 | `LogExit: Preparing to exit.` |
| 00:51:50 → 00:51:53 | +392 KB written (the log flushing ~1,300 teardown lines) |
| 00:52:13.235 | `Log file closed` |
| ~00:52:13.7 | `ConanSandboxServer-Win64-Shipping.exe` exits; the stub `ConanSandboxServer.exe` exits in the same 0.5 s sample |

- **After the exit, `game_0.db-wal` is gone,** which means SQLite closed the database
  cleanly. Contrast: the old Mosaic's killed runs left a 276 KB `game_0.db-wal` behind
  (`C:\Mosaic\Mosaic-Backups\conan-evidence-2026-10-17\`).
- **The save is intact:** `PRAGMA integrity_check` = ok on a copy. `actor_position` 118,
  `properties` 320, `buildings` 97.
- **CPU never idled:** no 0.5 s sample in the observed shutdown fell below 50 ms of CPU.

**Outcome (user-reported, 2026-10-17):** the user's in-development mod item, which had lost
all its logic after the old Mosaic's restarts, **survived this clean shutdown** and the next
boot (01:22, with a freshly cooked build).
- **Initial caveat:** two things differed from the failing case. The old Mosaic force-killed
  the server, and it had also replaced the mod `.pak` under a running server (16:12).
- **Updated 2026-10-18 (see `conan-mods.md`):** the server *extracts* each mod into
  `Saved\ExtractedMods\` at boot and runs from those copies. The Mosaic install's extracted
  files date from 20:28:53 UTC, the first boot *after* the 16:12 download. So the mid-run
  swap almost certainly didn't reach the running server.
- **So in both cases a new mod build entered at a boot between sessions.** The only
  difference was how the previous session ended. **The A/B isolates the kill** (strong
  inference: it assumes the server reads only the extracted copy at runtime).

**Consequences:**
- **Duration is unpredictable:** 68 s for a server stopped during boot, 5 min 23 s after 18
  minutes of uptime. No time-based rule could be correct (plan §5 rule 8).
- **Progress during the silent phase shows only in CPU.** Disk is silent for minutes, so a
  progress rule must count CPU, not just I/O.
- **The save lands early** (~6 s), but it only counts as *verified* at a clean exit.
- **Verification signals,** all process or file facts:
  - the server process (and its stub) have exited
  - `Log file closed` is in the log
  - no `game_0.db-wal`/`-shm` left behind
  - `integrity_check` = ok

## Observed: third vendor shutdown, sampled with no gaps (2026-10-17)

The sampler ran from boot (01:22:04) to exit, recording window presence too.

| UTC | Event |
|---|---|
| 01:26:44.940 | last sample with the `Conan Exiles Control Window` present |
| 01:26:45.273 | DSL: `Shutting down the game server` (`WM_CLOSE`) |
| 01:26:45.283 | server: `Engine exit requested`, 10 ms later |
| ≤ 01:26:45.454 | **control window gone**, within 0.18 s of the request |
| 01:26:45.4 → 01:26:48.5 | save burst: read 708 KB, wrote ~1.5 MB; `game_0.db` final write 01:26:47.948 (+2.7 s) |
| 01:26:48.5 → 01:30:45.1 | **3 min 57 s of CPU-only teardown** (≈1 core), zero bytes read or written |
| 01:30:45.1 → 01:30:47.7 | log flush (read 1 MB, wrote 392 KB) |
| 01:30:57.552 | `Log file closed` |
| ~01:30:57.8 | Shipping exits; the stub exits in the same sample. Total 4 min 12 s |

- **Not one sample in the entire shutdown was fully idle** (no CPU and no I/O at once).
- **After exit:** `game_0.db-wal` is gone; `integrity_check` = ok; actors 118, properties
  319, buildings 97.
- **Acknowledgment confirmed at the process level:** the control window vanishes almost
  immediately after `WM_CLOSE`, so it can serve as the "acknowledged" signal without reading
  the log.

## Still unverified

1. The shutdown duration on a large, populated (production-scale) world.
2. Whether `-log` (a console) changes the path to a console-close event with Windows' time
   limit. Moot if we follow the vendor and never pass `-log`.
3. The semantics of Conan's RCON `shutdown` verb. The vendor doesn't use it, and we likely
   won't either.
4. What interrupted the 2026-09-28 shutdown.

**Updated 2026-10-25 (tool provenance only):** the original scripts named above
were recovered from the session scratchpad and copied byte-for-byte into
`tools/Evidence/`. Their SHA-256 values and invocation limits are in that folder's
README. This does not change the 2026-10-17 observations or imply a new live test.

## Observed: the launcher has no client/manager split (2026-10-25)

Method: read-only string and import scans of the same `DedicatedServerLauncher11000.exe`
(4,814,184 bytes) with `tools/Evidence/findstr.py` and a byte search for named-pipe API
names, run with `py -3 -I`. The binary was not run.

- **No named-pipe server.** The only named-pipe API name in the binary is `PeekNamedPipe`
  (offset `0x2f277c`). `CreateNamedPipe`, `ConnectNamedPipe` and `WaitNamedPipe` are absent.
  `PeekNamedPipe` is commonly used to poll a child process's anonymous output pipe; what this
  binary uses it for is *verify* (its call sites weren't decoded).
- **Its only client surface is an embedded web server** (setting "Log web server warnings";
  `WSAStartup`, `bind`, `listen`, `accept` present), the status page with login in Findings §6.
  libcurl strings account for its outbound HTTP.
- So the GUI and the controller are one process. It has no equivalent of Mosaic's manager
  pipe, client slots, handshake or instance handover, and nothing to learn from it about them.

## Update 2026-10-26: closing the launcher during a shutdown, and the Zombie Check's margin

See `conan-crash-record-smoke-2026-10-25.md`, update of 2026-10-26. Closing the launcher
(`Are you sure you want to close the Dedicated Server Launcher?`, Yes) coincided with a clean
exit request to the server that the launcher didn't log as a Stop, and the server died in its
silent teardown without `Log file closed`; the cause is *verify*. The Zombie Check (finding
3) logged three healthy shutdowns as zombies the same evening, the longest 4 min 19 s
against its 5-minute kill.

**Update 2026-10-26, later:** the user force-terminated that server during its teardown; the
launcher's close did not end it. See the same smoke file's later update.

## Update 2026-10-26, later: a Mosaic stop under the launcher's Zombie Check

Mosaic's first live stop (`conan-live-stop-2026-10-26.md`) ran with this launcher open and its
Zombie Check on at 300 s. The launcher called the healthy shutdown a zombie for 3 min 40 s
(log silent 3 min 41 s); the stop completed and verified 80 s short of the launcher's kill.

## Updated 2026-11-08: the control window doesn't always vanish at once

The "control window gone, within 0.18 s of the request" row above held for this launcher's
stop. A server Mosaic started kept its control window for 65 s after `Engine exit requested`,
until about a second before it exited (`conan-start-2026-11-08.md`, finding 6). The window's
disappearance is not a reliable early sign that a stop was taken; `Engine exit requested` in
the run's log was.
