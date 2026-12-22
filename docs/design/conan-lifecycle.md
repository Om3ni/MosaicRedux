# Conan manager — lifecycle design (LOCKED 2026-10-17)

Grounded in `docs/evidence/conan-official-launcher-shutdown.md`. Governed by plan §5 rule 8
(**process truth, not clocks**) and the rule that **mod files change only while the server is
stopped**. Anything marked *verify* is a hypothesis until observed.

## 1. The processes the manager deals with

| Process | Role | Identity (never the image name alone) |
|---|---|---|
| `ConanSandboxServer.exe` (stub) | spawned by the manager; starts the server; exits with it | path under the instance folder + PID + creation time |
| `ConanSandboxServer-Win64-Shipping.exe` | **the server** | path under the instance folder + PID + creation time; child of the stub |
| `steamcmd.exe` | updates for the server and Workshop mods | spawned by the manager; one at a time per install |
| `UnrealEditor.exe` (the Dev Kit) | launched from the GUI; the cook needs it closed | path under the configured Dev Kit root |
| Deploy(t).py (cook + push) | external tool for now | — (§8) |
| Game client | launched from the GUI only; never supervised | — |

## 2. Server states

Every state is defined by process facts. No state is entered because time passed.

| State | Defined by |
|---|---|
| **Unknown** | the manager hasn't observed yet (startup, before reconciliation). Never shown as Stopped. |
| **Stopped** | no server process exists under the instance folder |
| **Starting** | our server process is alive, not yet ready |
| **Running** | alive and ready. Ready = **owns its game + query ports** (approved as the primary signal; confirm at implementation that the binding coincides with readiness), cross-checked against the `LogServerStats` line |
| **Stopping** | a stop was requested and the process is still alive |
| **Stalled** | alive, but **no CPU and no I/O progress** across consecutive observations. A reported state, never a kill trigger |
| **Updating** | SteamCMD is running against this install (the server is stopped by definition) |
| **Crashed** | the process exited without a requested stop and **without** the clean exit sequence (no `Log file closed`, a non-zero exit code, or a fresh crash dump). Exit code and log tail are captured. Recovery: `conan-automation.md` §4. *(Amended 2026-10-18: "Failed" split in two.)* |
| **Stopped outside Mosaic** | the process exited without a requested stop **with** the full clean exit sequence (`Log file closed`, exit code 0, no `-wal`): someone closed it on purpose, or Windows ended the session. Never restarted. *(Added 2026-10-18; evidence: the 13:44:02 exit in `docs/evidence/conan-automation.md`.)* |
| **Foreign** | a server is running from this folder that the manager didn't start or can't verify. Reported, never touched without an explicit decision |

## 3. Start

1. **Preflight** (each failure is reported, never worked around):
   - **Collisions:** no other process owns the instance's ports or runs from its folder.
   - **Last shutdown clean?** If `game_0.db-wal` exists while no server is running, the last
     exit was unclean. Run `PRAGMA integrity_check` on a copy before booting and report the
     result.
   - **Mod files settled:** no SteamCMD running; the modlist resolves.
   - **Memory:** compare free RAM with this instance's **peak working set from its last run**
     (a recorded process fact, not a guess). Warn if it won't fit. Today's evidence: client
     9.8 GB + server 8.7 GB, plus the Dev Kit at ~11 GB, on a 32 GB machine.
2. **Spawn** the stub the way Funcom does: no `-log`, same argument family. Spawn it detached
   from the manager: no kill-on-close job object, so a manager exit never takes the server
   with it. Apply CPU affinity and priority if configured (§9).
3. **Identify** the Shipping child by parent PID + path. Record PID + creation time.
4. **Starting → Running** when the ready facts appear. **Starting → Crashed** (start failed)
   if the process exits first.

## 4. Stop: requested → acknowledged → verified

1. **Requested:** post `WM_CLOSE` to the `Conan Exiles Control Window` owned by our Shipping
   process. That's the vendor's method. No RCON is needed.
   - If there's no control window (e.g. hung during boot), say so, and offer the explicit
     force-kill decision.
2. **Acknowledged:** the control window disappears. **Verified:** it vanished within 0.18 s
   of the request, in step with `Engine exit requested` (10 ms) in the log. Either fact
   counts; the window is the process-level one.
3. **Progress:** while alive, CPU and I/O counters are sampled to drive the UI. "Stopping"
   shows activity; Stalled appears only if both CPU and I/O are flat. **There is no timeout.**
   Evidence: shutdowns of 68 s and 5 min 23 s, with up to 4 min 51 s of log silence at one
   core and zero disk I/O.
4. **Exited:** the Shipping process handle signals; the stub follows; the exit code is
   recorded.
5. **Verified:**
   - `Log file closed` present
   - no `game_0.db-wal`/`-shm` left
   - `PRAGMA integrity_check` = ok (on a copy)

   Missing any of these → **Stopped (unverified)**, shown as such with the reason.

**Force-kill** is never automatic. It's offered when Stalled, or when there's no control
window. The user confirms each time, unless they've approved a per-instance policy: the
equivalent of Funcom's opt-in Zombie Check, expressed as **"stalled + not answering the query
port", never as "N minutes". That is the only automatic trigger an instance can opt into.** It always ends as **Stopped (unverified)**, and the next start runs
the integrity preflight.

## 5. Restart and "apply new build"

- **Restart = Stop (verified) → Start.** A Stop that ends unverified halts the restart and
  reports. It never boots on top of an unknown state.
- **Apply new build = Stop (verified) → update mods while stopped (SteamCMD) → Start.** This
  is the only way mod files change. It structurally prevents the 16:12 swap of a `.pak` under
  a running server.
- **Warnings before a restart:** RCON `broadcast` when RCON is available. That's an optional
  transport and never required for the stop itself. If the query port reports zero players,
  the warning countdown is skipped (the vendor's "early shutdown"). The scheduling policy is
  topic 5.

## 6. The manager's own lifecycle

- **One manager per Conan install,** enforced by a named mutex keyed on the install path (as
  the vendor does).
- **Starting:** it **autostarts at logon by default** via the `Run` key (the vendor's
  "Autostart with Windows"), with a user setting to turn that off. The GUI also starts it if
  it isn't running, detached, so closing the GUI never stops it. A Windows service for a
  headless box is later.
- **Exit:** the manager's exit never stops a server. Its own crash leaves the server running,
  to be reattached.

## 7. Reattach (manager restart or upgrade)

1. State = **Unknown** until reconciled.
2. Find server processes by path under the instance folder.
   - **Recorded PID + creation time match** → adopt as **Running** (or Stopping, if a stop was
     in flight).
   - **A server from this folder that doesn't match the record** → **Foreign.**
   - **None** → Stopped. Run the `-wal` check (§3).
3. Never launch a second server because adoption was uncertain.
4. **GUI ↔ manager version handshake** on connect. On a mismatch, the GUI shows it and offers
   to restart the manager. Restarting the manager is safe by construction (step 2).

## 8. Dev Kit and the dev loop

- **Launch the Dev Kit** from the Conan GUI. The manager runs
  `<DevKitRoot>\Engine\Binaries\Win64\UnrealEditor.exe "<DevKitRoot>\UE4\ConanSandbox.uproject" -ModDevKit`
  (the exact command in `RunDevKit.bat`), with `DevKitRoot` set per user (here:
  `C:\CEDevKit\CEUE5Devkit`). It tracks the editor process by path. "Dev Kit running" is a
  process fact the GUI shows. Launching is detached: closing the GUI or manager never closes
  the editor.
- **The cook guard follows from it:** "Cook" is unavailable while the Dev Kit is running. Same
  rule as `deploy-workshop.py`, but by path instead of image name.
- **Deploy(t).py now:** it stays the cook-and-push tool. **Both** integration points are
  decided:
  1. **The GUI can run it** as a configured external tool, with mod, mode (cook / cook+push /
     push) and change note passed as validated arguments. Never arbitrary shell. Output
     streams to a GUI pane.
  2. **After a push, the manager runs "apply new build"** (§5): from a GUI button, or from the
     script calling the manager's CLI (`mosaic-conan apply-build`). The second needs a
     one-line addition to the script, at your discretion.
- **Local-`.pak` fast path:** cook → apply the cooked `.pak` directly while stopped, with no
  Workshop round trip. That belongs to the mods topic (4), but it uses §5's ordering.
- **Later phase:** universal Deploy(t), walking each game's mod folders (plan §3).

## 9. CPU affinity and priority (decided: yes, in V1)

- **Per instance and optional.** Default: none (Windows decides).
- **Presets that match this CPU:** the 3700X's two 4-core clusters each have their own L3
  cache. "Server on cluster 2" (logical 8–15) keeps the server's threads on one cache and
  leaves cluster 1 for Windows, the client and the Dev Kit. With Conan and PZ running at once,
  one cluster each.
- **Applied at spawn.** Windows children inherit the parent's affinity, so it's set on the
  stub (created suspended → set → resumed) and the Shipping child inherits it (*verify*: the
  stub may reset it). Priority is the same. Then **read back** from the Shipping process and
  shown as actual, not as requested.
- **On reattach,** report the server's actual mask. Never silently re-pin.
- *Verify:* Funcom passes `-useallavailablecores`. Its semantics, and how it interacts with an
  affinity mask, are unknown.

## 10. LLM dock (decided: never in the control loop; MCP-ready API now; dock later)

A local model would need a hardware upgrade first (user, 2026-10-17). Revisit the dock then,
or drive it with a hosted model.

- **Not for CPU control.** Affinity is a small deterministic assignment: you set it once per
  instance, or a fixed rule rebalances it. A model in that loop adds nondeterminism and
  violates "force-kill and escalation are explicit decisions." It also costs the scarcest
  resource on this machine: a useful local model needs roughly 4–8 GB of RAM, on a 32 GB box
  that today had 2.3 GB free.
- **As an operator interface, later:** the manager's API is already the contract. An MCP
  adapter is one more thin client beside the GUI and CLI. Any model can drive it, including
  the Claude you already use, at zero local RAM. Its rules:
  - same capabilities as a human client
  - destructive actions need confirmation
  - untrusted text (logs, chat, mod names) never carries authority
- **What it would be good for:** triaging a failed start from the log, "restart after the
  next clean save, warn players first," explaining a Stalled state. Not deciding cores.

## Decisions (user, 2026-10-17)

1. **Ready** = the server owns its game + query ports (primary signal).
2. **Force-kill:** "stalled + not answering the query port" is the only automatic trigger an
   instance can opt into. Everything else is a per-event user decision.
3. **Manager autostart at logon:** on by default.
4. **Deploy(t):** the GUI runs it as an external tool, **plus** the `mosaic-conan
   apply-build` CLI.
5. **CPU affinity + priority:** in V1.
6. **LLM dock:** never in the control loop; MCP-ready API now; the dock waits for a hardware
   upgrade.
7. **Amendment (user, 2026-10-18, automation Q4):** "Failed" splits into **Crashed** and
   **Stopped outside Mosaic**. Only Crashed is ever auto-restarted.

## Amendment — user decisions, 2026-10-25

**R7:** the manager owns Dev Kit launch, identity tracking and the cook guard; GUI
plumbing's shell is only the request relay. No second launch owner is permitted.

**R3:** recovery across interrupted operations must be explicitly designed before
implementation. The operation-by-operation proposal is `conan-recovery.md` (DRAFT).
It must cover durable intent, current-run exit evidence, readiness on reattach,
destructive-operation interruption and manager upgrades. A matching PID/path/time
is identity evidence, not alone proof of readiness. Existing process-fact and
no-duplicate-launch invariants continue to apply. Draft recovery policy must not
be silently treated as LOCKED by an implementing agent.

## Amendment — 2026-10-25, later: the recovery contract is LOCKED

`conan-recovery.md` is LOCKED (user, 2026-10-25) and completes R3 above. For this document:
- §7's "recorded identity → Running" is read as the recovery contract's table 2: identity plus
  the ready facts (control window present, game and query ports owned) is Running; identity
  without them is Starting, Stopping or **Unknown with a stated reason** (e.g. "alive, no
  control window"), never Running and never Stopped. Unknown always carries its reason.
- A stop requested by Mosaic whose delivery was never confirmed is re-posted once after the
  control window is re-validated as the recorded process's (D4).
- A run bound to its log by the `Log file open` stamp and offset
  (`docs/evidence/conan-run-identity.md`) is what "`Log file closed` present" in §4.5 means:
  this run's log, after that offset, never an earlier run's file.

## Amendment — user decision, 2026-10-25: the manager never runs elevated

From the 2.1 open question "elevated manager with a non-elevated client, or the reverse".
Recommended by the engineer, approved by the user.

- **`serve` refuses to run with administrator rights** (`manager_elevated`), checked before it
  claims the install or creates its pipe, so an elevated attempt holds and creates nothing
  (`games/conan/manager/src/daemon.rs`). Why: an elevated manager's pipe would admit only
  elevated clients, so the GUI and the Hub would show a running manager as unreachable.
  Relabelling the pipe to admit them would let any unelevated program command an elevated
  process that launches programs (SteamCMD, the server): a way past UAC. Nothing the manager
  does needs elevation; its installs and data live where this user can write.
- **An elevated client of an unelevated manager is harmless** (an elevated process may open a
  normal one's pipe). Its only hazard is starting the manager, below.
- **Requirements this places on later slices:**
  - **5.2 (the GUI starts the manager, §6):** it starts the manager unelevated even when the
    GUI itself runs elevated. If the manager refuses anyway, the GUI learns it from the
    manager's exit and its typed error (a process fact), never by waiting for a pipe that
    won't appear.
  - **11.2 (upgrade, user decision):** after an update is in place, the restart of the
    manager is done by an unelevated process, never by the elevated installer, so the
    manager comes back unelevated and reattaches (§7). How the installer hands the restart
    to an unelevated process is *verify* at 11.2.
  - **Autostart** stays the per-user `Run` key, which starts unelevated. A scheduled task, if
    ever used, must not run "with highest privileges".
  - A **Windows service** (§6, "later") runs as a service account, not this user; it needs
    its own access-list and elevation decision when it's scoped.

## Amendment — user decision, 2026-10-25: how a run ended is not a state

From the slice 2.3 review (question 2). Recommended by the engineer, approved by the user.

- **The state says what is running now; `last_exit` says how the last run ended.** Crashed
  and Stopped outside Mosaic leave the state table (§2) and become **exit classes**. With no
  server process the state is Stopped, and the snapshot's `last_exit` carries the class
  (`crashed`, `stopped_outside_mosaic`, `stopped_by_mosaic`, `stopped_unverified`), its
  reason, the exit code when the manager watched the exit (§2.6 of `conan-recovery.md`), and
  whether crash recovery may apply. Every state stays a present-tense process fact.
- **Why:** a state held after the process is gone is no longer defined by a process fact
  (§2); every guard and `can` flag would have to handle several "not running" states; and
  the unverified classes (`wal_left_behind`, `log_missing`, `world_in_use`), which the state
  table never listed, fit without new states.
- **What changes in this doc:** §2's Crashed and Stopped outside Mosaic rows are read as exit
  classes, with the same defining facts (as amended by `conan-automation.md` D11: no crash
  dump). §3 step 4's "Starting → Crashed" reads: Starting → Stopped, with `last_exit`
  classed `crashed`. Amendment 7 (2026-10-18) stands: only a crashed exit is ever
  auto-restarted, and recovery reads the class, not the state.
- **Requirements:**
  - **A GUI or the Hub never shows Stopped without `last_exit` beside it** when there is
    one, so a crash is never hidden behind a plain Stopped (`gui-plumbing.md`, amendment of
    the same date).
  - **`last_exit` survives a manager restart or upgrade.** The class is the manager's record,
    not its memory: a crash at 1 am followed by an upgrade at 1:30 must still show the crash.
    The ledger records it in the same write that forgets the run (`conan-recovery.md`,
    amendment of the same date, item 3); the snapshot reads it from there.

## Amendment — user decisions, 2026-10-26: Stop, Stalled and force (Phase 3 opening)

Recommended by the engineer, approved by the user, before slices 3.1 and 3.2.

1. **A stop Mosaic requested is never Crashed.** §2 defines Crashed as an exit *without a
   requested stop*. A recorded stop whose run ends without the clean sequence is **Stopped
   (unverified)**, exit class `stopped_unverified`, reason `exit_unclean` (no `Log file closed`
   after the run's offset) or `exit_code_nonzero`. Mosaic's crash record (`conan-recovery.md`
   §4.10) is still written, because the run died; the exit is never recoverable, so crash
   recovery never restarts a server the user asked to stop. Recovery table 3 is amended to
   match (same date).
2. **`recoverable` is true only for a Crashed exit of a run Mosaic spawned.** Slice 2.3 set it
   for every exit of a spawned run; a clean or unverified stop is not a crash to recover from.
3. **Stalled is a state** (§2), with the snapshot's `reason` naming what the run was doing:
   `running`, `starting`, `stopping`, or the Unknown reason it replaced. A watched run is
   Stalled when its CPU time and all six I/O counters are unchanged across **3 consecutive
   looks**, and stops being Stalled at the first look with progress. A look here is the
   overwatch's tick (`overwatch::TICK`, 1 s); a look made at once after a command doesn't
   count, so looks that count are at least a tick apart. Evidence: no 0.5 s sample in any
   observed shutdown was fully idle (`docs/evidence/conan-official-launcher-shutdown.md`).
   *Verify:* a running server idle with no players has never been sampled; the live proof
   must show it isn't read as Stalled. Stalled only makes force available (§4). It never
   acts and never ends a stop.
4. **Force-kill is explicit only in Phase 3** (decision 2 above is unchanged): a
   `force_stop {pid, created}` request naming the exact process, for a run Mosaic manages,
   never a Foreign one. It's allowed when the run is Stalled, or when it has no control window
   and no stop of Mosaic's has been delivered (Unknown, `alive_no_control_window`). "No
   control window" in §4.1 means at the moment of the request: once a stop is acknowledged
   the window is gone by design, and that alone doesn't offer force. The force always ends as
   `stopped_unverified`, reason `forced`, never recoverable, with no crash record. The opt-in
   automatic policy ("stalled + not answering the query port") waits for Phase 10, which
   brings the query-port check it needs.

## Amendment — user decision, 2026-10-29: no automatic stop re-post

The 2026-10-25 D4 re-post rule quoted above is superseded by the 2026-10-29 amendment to
`conan-recovery.md`. Recovery never posts `WM_CLOSE` for a prepared stop. A confirmed post
continues to be watched across a manager restart; an unconfirmed post is withdrawn if the
control window still stands, or remains an unverified delivery if the window is gone.

## Amendment — user decision, 2026-11-01: confirmed force attribution

The `forced` reason in the 2026-10-26 amendment applies only after Windows accepted the
exact-process termination call. A durable force intent whose call cannot be confirmed
remains `force_outcome_unconfirmed`, Stopped (unverified) if the run exits. The manager never
repeats a force call during recovery. See `conan-recovery.md`, 2026-11-01 amendment.

## Amendment — user decisions, 2026-11-01: the start preflight (slice 4.1 opening)

Recommended by the engineer, decided by the user, before slice 4.1. They settle §3 step 1.

1. **The instance's ports are Mosaic's own setting, passed on the command line** (the old
   Mosaic's pattern, user's choice). The game and query ports live in the install's
   `settings.json` in its quarters (`conan-config.md`, amendment of the same date); with no
   file they are 7777 and 27015. 4.2 passes them at spawn as `-Port=` and `-QueryPort=`.
   Evidence: `docs/evidence/conan-ports-2026-11-01.md`. *Verify at 4.2:* every observed run
   bound the default values, so no log yet shows the switches honoured for others; 4.2's live
   boot with a non-default port proves it. **The collision check:** any process owning a UDP
   endpoint on either port, at any address, refuses Start (`port_in_use`). 7778 and 14001 are
   not checked: their roles are unknown (boot facts, finding 5).
2. **Memory compares RAM and commit,** and only ever warns. The last watched run's peak
   working set against available physical memory, and its peak commit against available
   commit (`memory_short`, with which measure). Why commit: the boot of 2026-10-26 evening
   died of "The paging file is too small" with 18.5 GB of RAM free ten minutes later
   (`docs/evidence/conan-live-stop-2026-10-26.md`, update). No figure (no watched run yet)
   is reported as such, not warned.
3. **An unclean world warns; it never refuses a Start a person asked for.** With `-wal` or
   `-shm` beside the world and no server running, the world and its `-wal` are copied into
   the quarters and `integrity_check` runs on the copy, which replays the `-wal` there as the
   next boot would. Whatever it finds is a warning: `last_exit_unclean` (with the result),
   `world_damaged`, or `world_unassayable`. Automation §4.2 is unchanged: crash recovery
   reads the same result and locks out at once on a failed check.
4. **The preflight is a request of its own.** An operator-only `preflight` method and
   `mosaic-conan preflight --install <folder>` return the report: refusals, warnings and the
   facts behind them. It changes nothing and runs in any state. 4.2's Start runs the same
   check as its `preflight` stage (`conan-recovery.md` §4.1) and is refused by any refusal.
   No `can.start` exists until Start does.
5. **What else refuses:** a process of any kind running from the install folder
   (`install_in_use`); an uninspectable process named like the server's programs
   (`census_incomplete`); an unreadable or invalid `settings.json` (`settings_unreadable`,
   never the defaults); an unreadable `modlist.txt`, or a line in it that isn't an absolute
   path to a file that can be read (`modlist_unreadable`, `mod_path_not_absolute`,
   `mod_missing`, `mod_unreadable`). A missing `modlist.txt` means no mods: a fact, not a
   failure. **"No SteamCMD running" waits for 9.2:** nothing spawns one before then, and a
   SteamCMD from another launcher can't be tied to this install by its path.

## Amendment — 2026-11-08: Start (slice 4.2)

**User decisions (2026-11-08):**

1. **The stub's command line is `-Port=<game> -QueryPort=<query>`, and nothing else.** It's the
   form the old Mosaic booted with (`docs/evidence/conan-ports-2026-11-01.md` §2), checked by
   the user against Indifferent Broccoli's panel and the old Mosaic's settings screen. No
   `-log` (§3), no map, no `-MaxPlayers`, no `-MultiHome`: the server's own settings apply.
   The old Mosaic offered max players and the bind address as optional launch arguments; they
   would return as Mosaic's own settings once a GUI writes them. Funcom's launcher passes the
   map and `-MaxPlayers=40`; a Mosaic start doesn't.
2. **CPU affinity and priority (§9) leave slice 4.2** for the slice in which a GUI first writes
   Mosaic's own settings. 4.2 builds the suspended start they'll apply in: the stub is created
   suspended, recorded, then resumed. §9's *verify* (the stub may reset the mask) moves with
   them.

**Build choices within this contract (engineer, 2026-11-08), approved by the user on 2026-11-17:**

3. **Detached means outside every job.** The stub is created with `CREATE_BREAKAWAY_FROM_JOB`,
   `DETACHED_PROCESS` and `CREATE_NEW_PROCESS_GROUP`, inherits no handles, and runs in the
   install folder (`games/conan/manager/src/os/spawn.rs`). A job that forbids breakaway refuses
   the start (`manager_in_job`); the stub is never spawned inside it, and is checked to be in
   no job once created. Why: cargo runs everything in a kill-on-close job that forbids
   breakaway, and the old Mosaic fell back to a plain spawn when breakaway was refused
   (`server.rs`, `pz-frozen`), which leaves a server to die with its launcher's job
   (`docs/evidence/conan-start-2026-11-08.md`).
4. **A stub that can't be recorded never runs.** If its record can't be written after
   `CreateProcess`, or it landed in a job, or it can't be resumed, the stub is ended and the
   record rolled back. It has never run an instruction of its own, so ending it loses nothing;
   it's how write-before-act (`conan-recovery.md` §1.3) is kept once a process exists.
5. **A spawned server is Starting while its own start lasts, with or without its control
   window.** The window appears about 3 s into a boot (boot evidence, finding 4). D3's
   `alive_no_control_window` stays for runs Mosaic hasn't just spawned. A starting server
   with no window can be forced, since nothing else can end it (§4.1); it's never forced by
   itself.
6. **A stop or a force asked for during a start takes its place,** one operation at a time
   (`conan-recovery.md` §4): the start's `op_done` is `start_abandoned`, naming the stop.
7. **How a start ends.** Ready (§2): `op_done` is `{ok: Started}`, with the ports the server
   announced and whether they're the ones it was asked for (`ports_as_asked`; a mismatch is
   reported and journaled, never corrected). The stub or the server exiting first:
   `start_failed`. A server that ran is classified as any run is, in `last_exit` (§3 step 4 as
   amended 2026-10-25); a stub whose server never appeared leaves `last_exit` as it was, and
   the start's `op_done` and the journal say what happened.
8. **A start the preflight refuses** answers with the preflight's first refusal as its typed
   error, naming any others in the param `also`.

## Amendment — user decision, 2026-11-08, later: what acknowledges a stop

1. **Either fact acknowledges a stop, as §4 step 2 says, and the log's fact is now read.** A
   stop is acknowledged when its control window has gone, or when `Engine exit requested`
   appears in the run's own log after the stop was asked for. Until now only the window was
   read. Why: the first server Mosaic started logged the request 0.43 s after `WM_CLOSE` but
   kept its window for 65 s, so the progress said "waiting for the server to take the stop"
   for a minute while the server's log said it had (`docs/evidence/conan-start-2026-11-08.md`,
   finding 6, and its update of the same day). A timer on the window was considered and
   rejected: it would make elapsed time trigger a transition (`CLAUDE.md` §2).

**Build choices within it (engineer, 2026-11-08), approved by the user on 2026-11-17:**

2. **"After the stop was asked for" is a place in the log, not a time.** When a stop is
   recorded, before `WM_CLOSE` is posted, the manager reads how long the run's log is and keeps
   that in the stop's record (`log_mark`; `conan-recovery.md`, amendment of the same date). An
   `Engine exit requested` line that begins there or later was written after it. The line's
   reason, `Win RequestExit`, doesn't say who asked (`conan-official-launcher-shutdown.md`), and
   the log's timestamps are never compared with the manager's clock.
3. **The stop never waits on the log.** With no log bound to the run, or a log that can't be
   read at that moment, the stop is recorded with no mark (the memoir says why) and posted as
   before; only its window's going will acknowledge it.
4. **Acknowledgement changes only what's reported.** It's journaled once (`stop_acknowledged`,
   with the fact that made it) and sets `acknowledged` in the snapshot and `op_progress`. No
   transition, guard or force rule reads it, and the exit is classified and verified as before.
   An exit request doesn't promise a clean stop: the Steam server of 2026-09-28 died 3.5 s
   after one (`conan-official-launcher-shutdown.md`). The exit checks (§4 step 5) still decide.

## Amendment — user decision, 2026-11-08, later: a prepared stop delivered by the log

The 2026-10-29 rule above is narrowed by the amendment of the same date to `conan-recovery.md`
(delivery by the log). A prepared stop is delivered, never withdrawn, when the run's log shows
`Engine exit requested` at or after the stop's mark, whether its control window stands or has
gone. Recovery still never posts `WM_CLOSE`.

## Amendment — user decision, 2026-11-08, later: an exit requested outside Mosaic

A server whose own log shows `Engine exit requested`, with no stop of Mosaic's on record, is
Stopping with reason `stopping_outside_mosaic`, window or none, until it exits. Stop is refused
with that reason, and force waits for Stalled. If it dies on the way out it's Stopped
(unverified), never Crashed, and never restarted. The details are in `conan-recovery.md`,
amendment of the same date.

## Amendment — user decisions, 2026-11-08, later: Restart (slice 4.3 opening)

§5's Restart is built as `conan-recovery.md`'s amendment of the same date describes: an
ordinary stop, then an ordinary start, with a record of its own. What it changes in use:
- **A restart that can't finish is refused before anything is touched:** a run whose stop
  couldn't be verified (no log), or settings or a mod list the start would refuse.
- **No verified stop, no start** (§5, unchanged): the server stays stopped, and the restart
  ends `restart_halted` with the stop's outcome.
- **A Stop or a force during a restart wins:** the restart ends `restart_abandoned`, and the
  stop already under way is joined, never repeated.
- **A manual restart whose manager was lost before its start began is never continued**
  (`conan-recovery.md` D6, extended): Start is offered instead.

## Amendment — user approval, 2026-11-18: deployment moves into Mosaic; the Dev Kit launch flow

Source: `conan-dev-workflow.md`, update of 2026-11-17, decisions 10, 14, 15 and 25; the script as
read in `docs/evidence/conan-deploy-script-2026-11-18.md`. Approved by the user
on 2026-11-18, with the points marked Decided.
❓ marks a point still open, with a recommendation.

1. **§8's "Deploy(t).py now" and Decision 4 are replaced,** with §1's Deploy(t) row. Mosaic cooks
   and pushes itself, reproducing what the script does. The user's scripts are never run, called
   or edited by Mosaic. The "configured external tool" and the script calling the CLI are both
   withdrawn.
2. **The manager owns the cook:** the editor gate (by path, §8), the CookInfo sync, the three
   `RunUAT BuildMod` stages, the output checks and the cook report. It's an operation with an
   `op_id`: it carries on with the window closed, and its outcome is recorded. A stage succeeds
   only on exit code 0 **and** `BUILD SUCCESSFUL`. No clock ends a cook; a cancel is an explicit
   decision that ends the build tree (`CLAUDE.md` §2).
3. **The push goes through the running Steam client** (decision 25), in a short-lived helper
   process of Mosaic's own that the manager starts. Neither the manager nor the window loads
   Steam's library. Never a SteamCMD login, and never the frozen app's SteamCMD (`CLAUDE.md`
   §12). A change note is required; a push to a release item sits behind a confirm naming the
   item, as the script's typed `YES` did.
4. **`apply-build`.** The draft doesn't say what becomes of it. **Decided (user, 2026-11-18): the operation
   (§5) and its CLI verb stay;** only the script's hook goes. It's the same path the deploy tab
   and the countdown use, and a verb costs nothing to keep. The alternative was to drop the verb.
5. **The Dev Kit launch** (decisions 7 and 15). Launching it from the window offers a choice:
   launch only, or launch, stop the server and close the window, so the Dev Kit and Mosaic's
   server never fight for memory.
   - **The stop is an ordinary requested stop** (§4), asked for by the user at that moment. It
     isn't a side effect of the window closing: closing a window still never stops anything
     (§6, `CLAUDE.md` §3). It runs while the Dev Kit loads. If it ends unverified, that's
     reported as for any stop.
   - **The manager stays and is the watcher.** It watches the editor by handle (path + PID +
     creation time). When the editor exits, the manager opens the window. The server isn't
     started.
6. **What that flow needs settled:**
   - **A manager starting a window is new;** until now only the window started the manager.
     **Decided (user, 2026-11-18): the window's request carries its own program's path; the manager checks that
     it's the window that belongs to this build (beside the manager's own program) and starts
     it detached and unelevated.** That's a process launch, not a code dependency, so the
     direction in `CLAUDE.md` §6.1 holds. The alternative, a separate small watcher, is what
     decision 15 turned down.
   - **The reopen is recorded with the editor's identity.** A manager restarted while the
     editor runs keeps watching. If the editor has gone by then, the reopen is dropped and
     journaled (*the engineer's default*): hours may have passed.
   - **A Dev Kit started outside Mosaic** is still seen by path and still blocks a cook; nothing
     reopens when it closes.
   - **The Dev Kit root is per user, a manager is per install.** The cook guard and "a cook is
     running" are process facts about the Dev Kit root, so two installs' managers can't cook the
     same tree at once. The manager whose window asked runs the cook.
   - **The Hub,** when it exists: whether it closes too is decided in Phase 7.
7. **Before step A11 is built:** a `conan-recovery.md` amendment for the cook and the push (their
   stages; a manager lost mid-cook or mid-upload); which copy of Steam's library the helper
   loads (the script uses the game client's own; *verify*), a new dependency for the user to
   approve then; and the client test (decision 35).
8. **Text elsewhere this supersedes:** `conan-mods.md`'s header and §3; `gui-plumbing.md` §1's
   table ("`apply-build` from Deploy(t)"); build plan 9.4. `MOSAIC-PLAN.md` §3 and `AGENTS.md`
   list "Universal Deploy(t).py" as a later phase. **Decided (user, 2026-11-18): that phase is
   Mosaic's own deploy made general, with each game's deployment written for that game,** since
   no two games deploy the same way. It follows `CLAUDE.md` §5: the mechanism is shared only
   where two games really share it, and each game's steps stay in that game. `CLAUDE.md` §8 ("External tools (Deploy(t))
   run with validated arguments") and §13 (the script "is an external tool") describe the
   arrangement this retires. No rule there weakens: the webview still gets no shell, `RunUAT`
   runs with validated arguments, and the script is still never edited. The wording is the
   user's to change.

## Amendment — user approval, 2026-11-18: the emergency kill

Source: `conan-dev-workflow.md`, update of 2026-11-17, decision 27. Approved by the user on 2026-11-18, with the points
marked Decided. ❓ marks a point still open, with a recommendation.

1. **Force is no longer offered only when Stalled or without a control window.** This widens §4
   and item 4 of the 2026-10-26 amendment. An emergency kill is allowed on any live run Mosaic
   manages, in any state: Running, Starting, Stopping or Stalled. A Foreign server is still
   never touched without Adopt first.
2. **Why:** a hacker duping or spawning items, identity unknown. A clean stop would save their
   work; the server has to end at once.
3. **One mechanism, not a second kill path.** It's the existing force: the exact process by PID
   and creation time, `force_pending` written before `TerminateProcess` and `forced` only after
   Windows accepts it (amendment of 2026-11-01). What differs is when it's allowed and the
   reason it records.
4. **Always the user's explicit decision** (`CLAUDE.md` §2): an operator request, behind a
   confirm that names the process and says what it does. No policy, schedule or automation ever
   issues it, and the opt-in "stalled + not answering" policy is unchanged.
5. **How it ends:** Stopped (unverified), with its own reason (named when step A3 opens),
   distinct from `forced`; never recoverable, no crash record, journaled with who asked. No
   after-stop snapshot, which is for verified stops. A restart or a countdown under way gives
   way to it, as to a force today.
6. **What it doesn't promise,** said in the confirm and afterwards: the world is SQLite in WAL
   mode, and what the server had committed before the kill stays and is applied when the world
   is next opened. When Conan commits is unknown. The kill stops further saving; it doesn't undo.
7. **The restore offer.** After an emergency kill the window lists the worlds from before it,
   with their times: Conan's rolling backups and Mosaic's slots. A restore is the saves doc's
   mount: the killed world is moved into a slot first (`conan-saves.md`, amendment of
   2026-10-25), marked unverified, so it's kept as evidence and never lost. It needs its own
   confirm, as any mount does. The offer comes from the manager's record of how the run ended,
   so it's still there when the window is opened later.
8. **A deviation in the contract the restore relies on.** `conan-recovery.md` D7 says a
   before-mount slot that fails its check "refuses the mount". By then the world has already
   been moved into that slot, and the live folder is empty. After a kill, the world being
   replaced is the one most likely to fail. **Decided (user, 2026-11-18): the slot is kept and marked
   failed, and the mount goes ahead on a confirm that says so.** Refusing protects nothing at that point.
   The same applies to `conan-saves.md` §7's restore after an unclean stop. It's
   written as dated amendments to the saves and recovery docs when step A2 opens, since 6.1
   builds the mount.
9. **The restore points age.** Conan makes a rolling backup at every boot and every 5 minutes
   and shifts the rest; how many it keeps is unknown (at least 22 seen,
   `docs/evidence/conan-saves.md`). The offer shows each one's time and stays until a restore
   or a dismissal. Mosaic doesn't guess which one is "before the incident".
10. **Proof:** 🖐 an emergency kill of a Running server on the test install, ending unverified,
    then a restore, each approved at the time. `CLAUDE.md` §11 case 2 is unchanged: nothing is
    killed on a clock, and this kill is only ever the user's.

## Amendment — user decisions, 2026-11-18, later: the manager is the Overwatch (step A1)

Decision 29 of `conan-dev-workflow.md` (update of 2026-11-17), with the names the user chose when
step A1 opened. The text above keeps the old names; it's history and isn't rewritten.

1. **The role is the Overwatch.** What every doc above calls "the manager" is the Overwatch, for
   Conan and for any later game. The window, `core/`, `ui/` and the wire say Overwatch.
2. **The Conan Overwatch's program is `DLO.exe`,** for Dev Launch Overwatch (the user's name; it
   was `mosaic-conan.exe`).
   Its crate is `conan-dlo`. Its folder stays `games/conan/manager/`: the user chose not to move
   it. Every `mosaic-conan <verb>` above reads `DLO <verb>`.
3. **The module that owns the install's state is `watchkeeper.rs`** (it was `overwatch.rs`), tested
   in `tests/watchkeeper.rs`. Its handle is `Watch`; `overwatch::TICK` above reads
   `watchkeeper::TICK`.
4. **The wire changed, so the protocol version is 2.** `manager_version` is `overwatch_version`,
   the snapshot's `manager` is `overwatch`, the `manager_*` codes are `overwatch_*`
   (`overwatch_elevated`, `overwatch_in_job`, `overwatch_not_running`, `overwatch_busy`, …), and
   `overwatch_unavailable` is `watchkeeper_unavailable`. A build that speaks version 1 is refused
   at the handshake with `unsupported_protocol_version`.
5. **Two names are a contract and did not change:** the per-install mutex
   `Global\Mosaic-Conan-Manager-<path>` and the pipe `\\.\pipe\Mosaic-Conan-Manager-<path>` (§6).
   An older build left on the machine (`target\debug\mosaic-conan.exe` is one) names the same
   mutex, so an old and a new Overwatch can never both claim an install (`CLAUDE.md` §3).
   Changing either string needs the user's decision.
6. **Nothing kept on disk changed:** the data folder `%LOCALAPPDATA%\Mosaic\conan\<id>\`, the
   ledger, the journal, the memoir's file and `settings.json` keep their names and formats. New
   memoir lines say "Overwatch:" and "watchkeeper:" where older lines say "manager:" and
   "overwatch:".

## Amendment — user decisions, 2026-11-18, later: Scuttle (step A3 opening)

Recommended by the engineer, decided by the user, completing the emergency-kill amendment of the
same date.

1. **Its name is Scuttle:** the method `scuttle`, the CLI's `DLO scuttle`, the exit reason
   `scuttled`. To scuttle is to sink your own ship so nobody else can use it. Force keeps its
   name and its narrower rule (Stalled, or no control window), for a hung server.
2. **When:** on any live run Mosaic manages: Starting, Running, Stalled, and Stopping too, a stop
   already saving included; the scuttle takes that stop's place. A start, a restart or a stop under
   way gives way to it, as to a force. Never a Foreign server; never while a force or scuttle's
   own outcome is unconfirmed.
3. **Its own record:** the ledger's stop record carries `scuttle` beside the force's intent and
   proof, so the reason survives an Overwatch restart (ledger format 11). The exit is Stopped
   (unverified), reason `scuttled`; never recoverable, no crash record, no after-stop snapshot.
   The archive pass after every exit still runs, so Conan's backups from before the incident are
   kept before the next boot can thin them.
4. **The restore offer** is recorded with the scuttle's exit (`restore_offer: open`). The window
   shows it whenever the server is Stopped and the offer is open, however much later it's
   opened: Conan's rolling backups, the archived copies and the slots, each with its time,
   newest first, none chosen for the user. It closes on a restore (any mount that completes),
   a start, or the user's Dismiss (`dismiss_restore`), and says which.
5. **A restore is the mount** (`conan-saves.md` §4 and its amendments), behind its own confirm:
   the scuttled world is moved into a before-mount slot first and kept. A mount stays a request
   answered when done, with no `op_progress` or `op_done` (the user, same date; `TODO.md`'s
   line on it is struck).
6. **Build order:** the Overwatch and the CLI with stand-in tests; then the window (a Scuttle
   control behind a confirm that names the process and says what a scuttle doesn't undo, the
   restore panel, the restore confirm); then 🖐 a scuttle of a Running server on the test install
   and a restore, approved at the time.

## Amendment — user decisions, 2026-11-21: one Scuttle, on the rail, and the stall question

Raised by the user ("we might be adding sophistication with those that isn't entirely
necessary"), recommended by the engineer, decided by the user in chat on 2026-11-21. It
supersedes item 1 of the Scuttle amendment of 2026-11-18 where it keeps Force, and item 4 of the
2026-10-26 amendment where it limits the kill to Stalled or windowless runs.

1. **Force is withdrawn; Scuttle is the one kill.** Once Scuttle existed (any live managed run,
   behind a confirm naming the process), Force's narrower rule guarded nothing: the same kill was
   one button away. The `force_stop` method, the CLI's `force-stop` and the window's Force button
   go. The mechanism is unchanged (the exact process by PID and creation time, `force_pending`
   before `TerminateProcess`, `forced` only once Windows accepts, amendment of 2026-11-01), as are
   Scuttle's rules, its exit reason `scuttled` and its restore offer, now after every kill. A
   hung or windowless server is scuttled like any other.
2. **Records already written still read as written.** A ledger whose stop record is a force (not
   a scuttle) keeps ending as `forced`; the ledger's shape doesn't change, so its format doesn't
   either. Nothing new writes a force that isn't a scuttle. The state the run was in before the
   kill is in the journal (`state` lines), which is how a hang is told apart from a pulled plug.
3. **Scuttle leaves the header.** It sits locked to the bottom of the left rail, below the
   screens, with a hazard sign, drawn unlike a screen entry, and greyed by `can.scuttle` like
   any control (`CLAUDE.md` §6.4). It opens the confirm; it never opens a screen.
4. **The stall question.** When the managed run has been Stalled (no CPU time and no I/O moved,
   `pulse.rs`; never log silence, `conan-automation.md` §3) without a break for the install's
   `stall_ask_minutes` (`settings.json`, default 15, at least 1), the Overwatch says so in the
   snapshot (`stall.ask`), and the window asks "Scuttle it?". The clock decides only when to
   *ask* (`CLAUDE.md` §2: "the policy clocks a user sets"); the answer is always the user's, and
   nothing happens with every window closed. "Not now" is the window's own, for that stall; a
   new stall asks again. A settings file that can't be read never becomes the default: the
   question is asked at once and says why. The setting is edited in `settings.json` until step
   A7's Settings screen.
5. **Never on closing the window.** The user proposed asking at the window's X; withdrawn on the
   engineer's objection: closing never touches the server (`CLAUDE.md` §3), a reflex "yes" at 2 am
   would kill a healthy server mid-save, and the hacker on a Running server is never Stalled.
6. **The opt-in automatic policy** ("stalled + not answering the query port", Phase 10) is
   unchanged, and when it comes it scuttles.

## Amendment — user decision, 2026-12-22: exit code 777003 is a clean exit's

Since 2026-12-12 every clean stop of the DSL test install's server (build CL 2203659) has ended with
exit code 777003, after `Log file closed` and with no `-wal`/`-shm` left
(`docs/evidence/conan-exit-code-777003-2026-12-22.md`). Mosaic classed each `stopped_unverified`,
`exit_code_nonzero`, and took no after-stop snapshot. The user decided (2026-12-22) that such a stop
counts as verified.

1. **777003 joins 0 as a clean exit's code** (`reckoning.rs`, `CLEAN_EXIT_CODES`). It counts only with
   the rest of the clean sequence (§4.5): `Log file closed`, the process gone, no `-wal`/`-shm`, and a
   sound assay. Without them the class is what it was with code 0: `exit_unclean`, `wal_left_behind`,
   `world_in_use`, or a crash when nobody asked.
2. **No other code is admitted.** A new one is evidence first, then a decision like this one.
3. *Verify:* where 777003 is set. Admitting a single observed number, not "any non-zero code after
   a clean log", keeps a real crash's code from ever reading as clean.
