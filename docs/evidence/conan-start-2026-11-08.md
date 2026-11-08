# Evidence: the first Mosaic start, on a real server (2026-11-08)

Slice 4.2. Two parts: what the job objects on this machine do to a spawned server, observed
while building the start; and the live boot, approved by the user for this one occurrence.

## 1. Cargo's job forbids breakaway; this machine's shells don't

Method: the manager's spawn unit tests (`games/conan/manager/src/os/spawn.rs`) run under
`cargo test`, then the same test program run directly; and a C# probe through PowerShell's
`Add-Type`, run from each of the agent's shells, that calls `IsProcessInJob`,
`QueryInformationJobObject` (`JobObjectExtendedLimitInformation`) and a real
`CreateProcessW` with `CREATE_SUSPENDED | CREATE_BREAKAWAY_FROM_JOB | DETACHED_PROCESS` of
`cmd.exe`, which it ends at once.

| Started from | In a job | Its immediate job | A breakaway spawn |
|---|---|---|---|
| the agent's PowerShell and Bash shells (Claude Code, under VS Code) | yes | `JOB_OBJECT_LIMIT_BREAKAWAY_OK` (0x800); no kill-on-close | succeeds; the child is in no job |
| a test program run by `cargo test` | yes | (not read) | refused, `ERROR_ACCESS_DENIED`, even for a program that doesn't exist |
| the same test program run directly | yes (the shell's) | as the shell's | succeeds; the child is in no job |

Cargo puts itself and everything it runs into a kill-on-close job without breakaway (cargo's
`util/job.rs`; its kill flag is cleared on a normal exit, kept if cargo is killed). So:

- **A manager under `cargo run` or `cargo test` can't start a server outside that job.** It
  now refuses (`manager_in_job`). The old Mosaic retried a plain spawn when breakaway was
  refused (`src-tauri/src/server.rs`, tag `pz-frozen`, "fall back to a normal spawn (still
  starts)"), which puts the server in its launcher's job; its own comment names the case,
  "survives the launcher (and the `tauri dev` task) exiting".
- **Windows checks the job before the program:** a breakaway spawn of a missing file inside
  cargo's job fails with access denied, not file-not-found.

## 2. The live boot

**Setup.** The Funcom DSL test install (`…\Downloads\DedicatedServerLauncher\ConanExilesDedicatedServer`),
its world clean (no `-wal`), Funcom's launcher closed by the user, no game client running,
15.3 GiB physical and 30.1 GiB commit free. The manager was this tree's
`target\debug\mosaic-conan.exe` (slice 4.2, uncommitted on `20a42db`), started with
`Start-Process` from a script, with `LOCALAPPDATA` pointed at a scratch folder.
`settings.json` named game port 7787 and query port 27025. The script: `start` through the
CLI; independent reads; kill the manager; a new manager; `stop` through the CLI; checks.

**Timeline** (UTC; manager from its memoir and journal, server from its log):

| Time | Source | Event |
|---|---|---|
| 15:51:49.996 | manager | preflight clear: no refusals, no warnings, 7 mods resolve |
| 15:51:50.071 | process | stub created suspended (PID 4228); its record written, then resumed (15:51:50.095) |
| 15:51:50.151 | process | server created (PID 14828), the stub's child |
| 15:51:50 | server | `Log file open, 11/08/26 10:51:50` (local) |
| 15:51:51.242 | manager | server identified as the stub's child; run recorded, `origin: spawned` |
| 15:51:57.572 | server | `IpNetDriver listening on port 7787` |
| 15:52:16.617 | server | `Engine is initialized` |
| 15:52:17.892 | server | `LogServerStats: Startup report. StartupTime=27 … MaxPlayers=40 … QueryPort=27025` |
| 15:52:18.706 | manager | ready (control window, 7787 and 27025 owned): start done, `ports_as_asked: true` |
| 15:52:20.330 | script | manager 1 killed under the running server |
| 15:52:23.338 | script | server alive |
| 15:52:23.437 | manager 2 | reattached by the record: watching run 14828, Running, `origin: spawned` |
| 15:52:23.945 | manager 2 | `WM_CLOSE` posted to the control window |
| 15:52:24.373 | server | `RequestExit(0)`, `Engine exit requested (reason: Win RequestExit)` |
| 15:52:24.914 | server | `PreExit Game`, `BeginTearingDown` |
| 15:52:24 → 15:53:29 | server | log silent for 65 s |
| ~15:53:29 | manager 2 | control window gone (`stop_acknowledged`) |
| 15:53:29.637 | server | `LogExit: Exiting.`, `Log file closed, 11/08/26 10:53:29` |
| 15:53:30.651 | manager 2 | exit code 0; world assayed sound; `stopped_by_mosaic`; Stopped |

**Read independently of the manager:**

- Command lines (`Win32_Process`): the stub `"…\ConanSandboxServer.exe" -Port=7787 -QueryPort=27025`;
  the server `"…\ConanSandboxServer-Win64-Shipping.exe" ConanSandbox -Port=7787 -QueryPort=27025`.
  The server's own `LogInit: Command Line:` is `-Port=7787 -QueryPort=27025`.
- Parents: the server's is the stub; the stub's is manager 1.
- Jobs (`IsProcessInJob`): stub, server and manager each in no job.
- The server's UDP ports (`Get-NetUDPEndpoint`): 7787, 7788, 14001, 27025.
- After the stop: server and stub gone; no `game_0.db-wal` or `-shm`; `Log file closed` after
  this run's open line; `integrity_check` on a copy = ok (`actor_position` 145, `buildings`
  90, `properties` 314; the world has been played since `conan-live-stop-2026-10-26.md`).
- Nothing was written under the scratch `LOCALAPPDATA` the server inherited.
- The footprint recorded at the watched exit: peak working set 6.20 GB, peak commit 6.33 GB,
  for a run about 30 s past ready with no players.

## Findings

1. **`-Port=` and `-QueryPort=` are honoured for values other than the defaults.** The server
   bound and announced 7787 and 27025. That settles the *verify* in `conan-ports-2026-11-01.md`
   and the lifecycle amendment of 2026-11-01, item 1.
2. **The second game-side port is the game port plus one** (7788 beside 7787, as 7778 beside
   7777). **14001 doesn't move with either switch.** Their roles stay unknown
   (`conan-boot-process-facts.md` finding 5).
3. **Ready coincides with the query port again, on a second boot:** the manager saw the query
   port owned at its next look, 0.8 s after `LogServerStats: Startup report` and 2.1 s after
   `Engine is initialized`. The game port was bound 19 s earlier (boot facts, finding 3).
4. **A spawned server is detached:** in no job, it survived its manager being killed, and the
   next manager reattached it as Running from the record within a second, without touching it
   (regression case 5 for a run Mosaic started).
5. **Without `-MaxPlayers` the server reports `MaxPlayers=40`,** its own setting, the value
   Funcom's launcher passes. Omitting the switch changed nothing here.
6. **The control window outlived the exit request by 65 s.** The server logged
   `Engine exit requested` 0.43 s after `WM_CLOSE`, but its control window was still present
   until about a second before it exited. On 2026-10-26 (a server Funcom's launcher had
   started) the window was gone 1 s after the request, and on 2026-10-17 within 0.18 s. The
   stop was unaffected: nothing acts on time. But the progress said "waiting for the server to
   take the stop" for a minute while the server's log said it had. Why the window stayed is
   *verify*: the difference may be the launcher, how the window was shown, or the 33 s of
   uptime.
7. **The stop took 66.7 s,** with 65 s of log silence, within the range observed (68 s to
   5 min 23 s).

## Not shown

- A start refused by a real occupied port or a real second server (regression case 6): the
  stand-in only (`games/conan/manager/tests/start.rs`).
- Recovery of a manager lost mid-boot, a stub recorded but never resumed, and an interrupted
  spawn: the stand-in only.
- CPU affinity and priority: deferred (lifecycle amendment of 2026-11-08, item 2).
- A Stalled reading on a long idle run: this run was idle for under a minute.

## Update 2026-11-08, later: how Funcom's launcher shows the programs it starts

Read-only, timeboxed, to test one explanation for finding 6: that the window lingered because
Mosaic starts the stub without saying how to show its window. Funcom's launcher
(`DedicatedServerLauncher11000.exe`) was read with `tools/Evidence/pespawn.py` and
`pecallees.py`; it was never run.

- **Its one `CreateProcessA` (call at RVA `0x11bb07`) is its SteamCMD runner:** `dwCreationFlags`
  `0x10` (`CREATE_NEW_CONSOLE`), inheritable handles, `STARTUPINFO.dwFlags` `0x101`
  (`STARTF_USESHOWWINDOW | STARTF_USESTDHANDLES`) with output captured in an inheritable
  temporary file. Its only caller is a function among the SteamCMD strings.
- **Every `ShellExecuteA` passes `nShowCmd` 10 (`SW_SHOWDEFAULT`),** and its `ShellExecuteExA`
  (RVA `0x2b37a`) sets `fMask` `0x440` (`SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_NO_UI`), which
  keeps the process handle, with a show value of 5 (`SW_SHOW`) stored beside it (attributed by
  offset, not proven).
- **Which call starts the server isn't settled statically:** the function that builds the
  launch line (`Starting the game server`, ` -useallavailablecores`, ` -MaxPlayers=`, RVA
  `0x4e4f0`) reaches the spawn indirectly, not by a direct call.

**What it shows:** every way the launcher starts a program shows the window normally. Mosaic
passes no show flag, which Windows treats as the program's own default, the same as
`SW_SHOWDEFAULT`. So how the window was shown is an unlikely explanation for finding 6, though
not ruled out. The other candidate: the server had barely run when the close arrived (its log's
frame counter read 2 to 3 between `Startup report` and the exit request, seven seconds apart).
*Verify* at the next stop of a server Mosaic started and left running longer (slice 4.3's
live restart). Whatever the cause, the window's disappearance is not a dependable early sign
that a stop was taken; `Engine exit requested` in the run's log was.
