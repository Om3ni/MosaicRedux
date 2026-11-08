# Evidence: a Conan server's process facts, and when they appear during boot (2026-10-25)

The slice 1.3 proof (build plan Phase 1), on the user's daily DSL install
(`…\Downloads\DedicatedServerLauncher\ConanExilesDedicatedServer`, server build
`25792439`). The user started the server through Funcom's launcher (DSL 1.10.00).
Mosaic only read.

**Method**, all read-only:
- **Boot samples:** `mosaic-conan status --install <install>` was run about every 1.13 s
  from before the launch until the server was up (83 samples, 19:42:21 → 19:43:52 UTC).
  Each sample recorded the processes, the control window and the ports.
- **Comparison:** once the server was up, `status` and `tools/Evidence/compare-process-facts.ps1`
  were run back to back. The script reads through independent paths: WMI, .NET, the
  NetTCPIP cmdlets and its own `EnumWindows`.
- **Log:** timestamps and engine markers only, from the new `ConanSandbox\Saved\Logs\ConanSandbox.log`.

## 1. `status` matches what Windows reports

| Fact | `mosaic-conan status` | Windows (independent path) |
|---|---|---|
| Stub | PID 7888, `<install>\ConanSandboxServer.exe` | same (WMI) |
| Stub created | 2026-10-25T19:42:50.0087876Z | WMI 19:42:50.008787Z; .NET 19:42:50.0087876Z |
| Stub's parent | PID 11384 | 11384 = `DedicatedServerLauncher11000.exe` (WMI) |
| Server | PID 9392, `<install>\ConanSandbox\Binaries\Win64\ConanSandboxServer-Win64-Shipping.exe` | same (WMI) |
| Server created | 2026-10-25T19:42:50.0529508Z | WMI 19:42:50.052950Z; .NET 19:42:50.0529508Z |
| Server's parent | PID 7888, "started by the stub" | 7888 (WMI) |
| Control window | present, title "Conan Exiles", visible; 3 top-level windows | class `Conan Exiles Control Window`, title "Conan Exiles", visible; plus `MSCTFIME UI` and `IME` (hidden) |
| Ports | UDP 0.0.0.0: 7777, 7778, 14001, 27015 | the same four (`Get-NetUDPEndpoint`); no listening TCP |
| CPU, I/O | 58.2 s CPU; read 3.0 GiB | 59.3 s CPU; read 3,175,535,998 B (read a few seconds later, while still rising) |

Creation times agree to the microsecond with WMI and exactly (100 ns) with .NET. The other
125 processes on the machine that this user can't inspect are services and other accounts.
None is named like a Conan server, so the result was complete (exit 0).

## 2. Boot timeline

Sample times bracket each change: the last sample without it, then the first with it.

| UTC | Source | Event |
|---|---|---|
| 19:42:49.712 | sample | nothing running from the install |
| 19:42:50.009 | process | stub created; `Log file open` (15:42:50 local) |
| 19:42:50.053 | process | server created, 44 ms after the stub, as the stub's child |
| 19:42:52.008 → 53.145 | samples | **the control window appears** (~3 s after creation) |
| 19:42:56.930 | log | `LogInit: Display: Starting Game.` |
| 19:42:56.543 → 57.675 | samples | **UDP 7777 is bound** |
| 19:42:57.289 | log | `IpNetDriver listening on port 7777` |
| 19:42:57.317 | log | `Bringing World … up for play` |
| 19:43:15.892 | log | `Took 18.934509 seconds to LoadMap` |
| 19:43:15.894 | log | `Engine is initialized` |
| 19:43:16.843 → 17.991 | samples | **UDP 7778, 14001 and 27015 are bound**, together, in the same sample |
| 19:43:17.349 | log | `LogServerStats: Starting ServerStatReporter` |
| 19:43:17.350 | log | `LogServerStats: Startup report. StartupTime=27 … QueryPort=27015` |

## Findings

1. **The stub is the server's parent, and the DSL is the stub's parent.** That's what the
   census's "started by the stub" check (parent PID plus creation order) relies on. This
   settles the open item in `conan-process-layout.md`.
2. **The game port alone is not readiness.** 7777 was bound ~18.6 s *before* the map
   finished loading (`Engine is initialized` at 19:43:15.894).
3. **The query port coincides with readiness,** within the sampling resolution. 27015 (with
   7778 and 14001) appeared within the 1.15 s sample interval that contains
   `Engine is initialized` (+0.95 s) and `LogServerStats` (+0.5 s before the 17.991 sample).
   It is consistent with the lifecycle decision "Ready = owns its game **and** query ports".
   Requiring the query port is what makes that rule work. *One boot observed;* slice 4.2
   confirms it on more.
4. **The control window appears about 3 s after creation,** long before either port. Its
   absence early in boot is normal. It isn't evidence of a hang.
5. **Two more UDP ports, 7778 and 14001,** are bound with the query port. Their roles aren't
   established. *Verify* before anything relies on them; nothing does today.

## Windows behaviour learned building slice 1.1–1.2 (this machine)

- **Of ~330 processes, 123–125 refuse even `PROCESS_QUERY_LIMITED_INFORMATION`** to this
  non-elevated user. One more (`audiodg`) grants the limited right but not `SYNCHRONIZE`.
  So a server running elevated or as a service would be uninspectable to a non-elevated
  manager, and is reported as incomplete (user decision, 2026-10-25).
- **Once a process exits, `QueryFullProcessImageNameW` fails with error 31,** even through a
  handle opened while it ran. Creation time and the exit state are still readable.

## Not yet observed

- Boot timing on more runs, with mods changing, and a populated world (slice 4.2).
- What 7778 and 14001 are for.
- The DSL's own command line for the stub (only the argument family is known,
  `conan-official-launcher-shutdown.md` finding 5).

## Updated 2026-10-25: status after the Phase 1 review fix

The server from §1 was still running. Without restarting or changing it, the rebuilt
`mosaic-conan status --install <install>` returned exit 0. A back-to-back run of
`tools/Evidence/compare-process-facts.ps1` agreed on the stub and Shipping PIDs
(7888 and 9392), their parent link (7888 → 9392), both creation times to the
100 ns digit via .NET, the visible `Conan Exiles Control Window`, and UDP ports
7777, 7778, 14001 and 27015. CPU and I/O counters had risen between readings.

This confirms the updated command's normal read-only path on a running server.
The error paths added in the review fix were exercised with controlled results in
unit tests, not by changing permissions or interrupting the live server. A second
boot and shutdown remain unobserved for that fix; this check did not require one.

## Updated 2026-11-08: a second boot

The first Mosaic start (`conan-start-2026-11-08.md`) confirms finding 3 on a second boot: the
query port was owned 0.8 s after `LogServerStats: Startup report`, and the game port 19 s
earlier. On finding 5: with `-Port=7787` the port beside the game port was 7788, so 7778 is
the game port plus one; 14001 stayed 14001. Their roles are still unknown.
