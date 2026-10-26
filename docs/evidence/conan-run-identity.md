# Evidence: which log belongs to which server run (2026-10-25)

Read-only observations on the user's daily DSL install, taken while its server was running
(PID 7364) and from the logs of its earlier runs. Nothing was started, stopped or changed.
Needed by the recovery contract: a stop is verified only by *this run's* `Log file closed`,
so the manager must be able to tell which log file, and which part of it, belongs to the run
it's judging.

## Findings

| # | Finding | Evidence |
|---|---|---|
| 1 | **The log's first line stamps the boot in local time, a few seconds after the process is created.** | Run A: process created 19:42:50.053 UTC (= 15:42:50 local); `Log file open, 10/25/26 15:42:50`. Run B: created 20:30:46.610 UTC (= 16:30:46 local); `Log file open, 10/25/26 16:30:48`, 2 s later. |
| 2 | **At the next boot the previous `ConanSandbox.log` is renamed `ConanSandbox-backup-<YYYY.MM.DD-HH.MM.SS>.log`, stamped with the old file's last-write time in UTC.** The new run then starts a fresh `ConanSandbox.log`. Until that next boot, an exited run's log keeps its plain name. | Run A closed `Log file closed, 10/25/26 16:09:11` (local) and became `…-backup-2026.10.25-20.09.11.log` (UTC). A run that ended without `Log file closed` (last line 02:47:53 UTC) became `…-backup-2026.10.25-02.47.54.log`: its last write, not a close. |
| 3 | **The log file's NTFS creation time is useless as run identity.** The running server's `ConanSandbox.log` reports a creation time of 2026-10-17, eight days and many runs old, because Windows carries the old creation time over when a file of the same name is recreated right after a rename (NTFS tunneling). | `stat`: created 2026-10-17 20:26:27, modified 2026-10-25 16:50:53, on a log opened 2026-10-25 16:30:48. |
| 4 | **In-file timestamps are UTC with the run's frame counter; the open/close lines are local.** | `[2026.10.25-20.09.11:415][942]Log file closed, 10/25/26 16:09:11` |
| 5 | **Runs without the clean exit sequence exist in this install's history.** The log that became `…-backup-2026.10.25-02.47.54.log` ends mid-teardown (BattlEye loading-screen lines) with no `LogExit: Exiting.` and no `Log file closed`. | that file's last three lines |
| 6 | **`Saved\Crashes\` does not exist on this install,** after at least one unclean exit. The "fresh crash dump under `Saved\Crashes\`" marker in `conan-automation.md` §4.1 has never been observed here; where (or whether) this server writes dumps is unknown. | `ls Saved\Crashes` → not found; `Saved\` holds Config, ExtractedMods, Logs, SaveGames, the world and its backups |
| 7 | **`game_0.db-wal` and `-shm` exist while the server runs.** Their presence means nothing on its own; it's their presence *with no server process* that marks an unclean exit (saves §7). | both present at 16:48, server alive |
| 8 | **`ServerCommandLog.log` rotates the same way,** so an admin-command stream also has one file per run. | `ServerCommandLog-backup-2026.10.25-17.26.07.log` etc. |

## Consequences for the contract

- **A run is bound to its log by the `Log file open` stamp**, read from the file, never by
  the file's NTFS times. The stamp is local time to the second and lands 0–2 s after the
  process creation time; this ordering (stamp ≥ creation, and before any later run's stamp)
  is the binding. *Verify* across more boots, including a boot at a daylight-saving change,
  where local stamps repeat.
- **After a manager restart, the exited run's log may have been renamed** (if someone booted
  the server meanwhile). The manager must therefore look for the recorded run's log among the
  `-backup-` files by its open stamp, not assume `ConanSandbox.log`.
- **`Log file closed` must be searched only after the recorded run's open line,** and only in
  that run's file. The file for an earlier run always contains one; that's the stale-marker
  trap R3 named.
- **The exit code is only available to the process that held a handle at exit.** After a
  manager restart it's gone, so classification then rests on the log and the world files.

## Also observed: crash reporting on this machine (2026-10-25)

- **The server registers Unreal's crash handler at boot** (`LogWindows: Custom abort handler
  registered for crash reporting.`) and logs a per-run `Session CrashGUID` (`UECC-Windows-…`).
  Unreal's `CrashReportClient.exe` ships in the install (`conan-process-layout.md` §3). Where
  a dump would land is not established; `Saved\Crashes\` doesn't exist (finding 6).
- **Windows Error Reporting's per-program dump mechanism is already in use here.**
  `HKLM\SOFTWARE\Microsoft\Windows\Windows Error Reporting\LocalDumps` exists with sub-keys
  added by other vendors for their own programs (`filezilla.exe`, `nvcontainer.exe`,
  `NVIDIA App.exe` …). No entry exists for `ConanSandboxServer-Win64-Shipping.exe`. A sub-key
  there makes Windows write a dump when that program crashes, whoever launched it. It's a
  machine-wide setting under HKLM (administrator once), keyed on the image name, so it would
  cover every Conan server on the PC, not one install.

## Not yet observed

- Whether this server ever writes a crash dump through its own handler, and where.
- The open-stamp offset on a slow boot (the two runs seen were 0 s and 2 s).
- Log behaviour when the server is killed during its first seconds, before `Log file open`.

## Observed 2026-10-25, later (slice 2.3 planning): a refused second launch writes `ConanSandbox_2.log`

Method: read-only reads of the DSL test install's `ConanSandbox\Saved\Logs\` (file list, first
lines, and engine marker lines only; no player data).

- **A second launch into a running install writes its own log, `ConanSandbox_2.log`,** because
  `ConanSandbox.log` is held by the running server. That file opens `Log file open, 10/18/26
  09:44:05` and records the refusal at once: `ConanSandbox: Display: Server already running,
  please close previous instance.`, then `RequestExitWithStatus(1, 0, …)` (the exit code 1 of
  `CLAUDE.md` §9). It isn't renamed to a `-backup-` at the next boot; this one has been there
  since 2026-10-18. So a run's log is not always `ConanSandbox.log` or a `-backup-` file, and a
  `ConanSandbox_<n>.log` must never be taken for a running server's log merely because its
  stamp is later.
- **Consequence for the binding (slice 2.3):** every `ConanSandbox*.log` is a candidate. A run's
  log is the candidate whose open stamp is at or after the process's creation (local, to the
  second) and within 60 s of it; the earliest such stamp wins. The 60 s ceiling is far above
  the 0–2 s observed and is *verify* on a slow boot (Not yet observed, above). It orders
  evidence; it triggers nothing.
- **Formats confirmed across ten runs of this install:** UTF-8 with a byte-order mark, CRLF
  line ends; first line `Log file open, MM/DD/YY HH:MM:SS` (local); the game port as
  `LogNet: Name:GameNetDriver Def:GameNetDriver IpNetDriver_… IpNetDriver listening on port
  7777`; the query port as `LogServerStats: Startup report. StartupTime=30 Name=… Map=…
  QueryPort=27015 Type=2 …`; a clean end as `LogExit: Exiting.` then `Log file closed,
  MM/DD/YY HH:MM:SS` (local), each prefixed `[YYYY.MM.DD-HH.MM.SS:mmm][frame]` (UTC).
- Timing taken the same evening, read-only: a full `mosaic-conan status` survey of 338
  processes took ~60 ms (debug build) with this server running, so a census each second is
  affordable while the manager has no run to watch.

## Update 2026-10-25, later: the `Session CrashGUID` lines

Read-only, from the seven `ConanSandbox-backup-*.log` files of the DSL test install
(`grep -a "CrashGUID"`). "Also observed: crash reporting", above, said the server logs a
per-run `Session CrashGUID`; its form, the same in every file, is three lines at about line
209, early in boot and before the game port is announced:

```
LogInit: Session CrashGUID >====================================================
         Session CrashGUID >   UECC-Windows-<32 hex digits>
         Session CrashGUID >====================================================
```

No timestamp prefix. The id differs on every run. The crash record reads it from the line
whose text after `Session CrashGUID >` starts `UECC-` (`games/conan/manager/src/run_log.rs`).
