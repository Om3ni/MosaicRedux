# Conan operation recovery (LOCKED 2026-10-25)

What the manager does when it comes back after losing track of an install: a crash, a kill,
an upgrade, or a reboot. Required by R3 before slice 2.3 and before any operation that changes
files. The first draft (2026-10-25) stated the principles; this version turns them into one
record, one reconciliation procedure and a stage table per operation. The user decided every
D-numbered question on 2026-10-25 (§7): each recommendation was accepted as written, except
D10, which was declined. The "Recommend" paragraphs stay as the record of why.

Evidence: `docs/evidence/conan-run-identity.md` (log binding and rotation),
`conan-boot-process-facts.md` (what appears when during boot), `manager-pipe-security.md`
(the claim survives a kill), `conan-official-launcher-shutdown.md` (the stop sequence),
`conan-saves.md`, `plan-review-2026-10-25.md` R3. Serves the locked lifecycle, saves, config,
mods and automation docs; where it would change one, it says so and asks.

## 0. The rules this contract keeps

- **Process truth, not clocks** (`CLAUDE.md` §2). Recovery reads what exists: processes,
  windows, ports, files, the run's log. No step waits "N seconds and then assumes".
- **A record is intent, never evidence.** The ledger says what Mosaic set out to do and how
  far it had proven itself; the world says what happened. Where they disagree, the world wins
  and the disagreement is reported.
- **Never launch a second server, never repeat a destructive write, never fabricate success.**
  When the facts don't settle it, the state is Unknown or Foreign, the operation is halted,
  and the user is asked. That costs a human a decision; the alternative costs a world.
- **A clock may order evidence, never trigger action.** Timestamps bind a run to its log and
  put journal entries in order. That's all.

## 1. The ledger: the manager's one durable record

### 1.1 Where

Under the per-install data directory already decided in `migration-release.md`:
`%LOCALAPPDATA%\Mosaic\conan\<install id>\`. It holds the ledger, the journal (automation §6),
the manager's log (TODO, slice 2.1), SteamCMD (R1) and queued edits (config §1). Nothing of
Mosaic's is ever written inside the game's folders (`CLAUDE.md` §12).

- **D1. `<install id>`** is undefined in the locked docs. **Recommend: the SHA-1 of the
  install's final path (UTF-16LE), lowercase hex,** with an `install.json` beside the ledger
  naming the path for humans. It's the same key the mutex and pipe use (`Install::manager_name`),
  so one path always means one manager, one pipe and one data directory; a path can be too
  long or hold characters a folder name can't, which the hash sidesteps. `sha1_smol` is already
  approved for build hashes. *Alternative:* the sanitised path itself; readable in Explorer,
  but long paths break it. **Moving an install folder orphans its directory:** the manager
  reports "no ledger for this path; one exists for `<old path>` (last seen …)" and offers to
  adopt it. It never guesses.

### 1.2 What

One file, `ledger.json`, small, rewritten whole. Its fields, all optional except `format`
and `install`:

| Field | Holds | Written when |
|---|---|---|
| `format` | the ledger format version (1) | always |
| `install` | the final path | always |
| `run` | the server run Mosaic knows: `{pid, created, image, stub_pid, stub_created, log_open_stamp, log_offset, origin}` where `origin` is `spawned` / `adopted` | at spawn (§4.1), at Adopt, cleared when the run's exit is classified |
| `operation` | the one mutating operation in progress: `{op_id, kind, requested_by, requested_at, stage, stage_facts, authorizes}` (§4) | before its first side effect; at each proven stage; removed when it completes or is abandoned |
| `stop` | a stop requested by Mosaic for `run`: `{op_id, requested_at, acknowledged}` | before `WM_CLOSE` is posted; `acknowledged` set when the window is seen gone |
| `countdown` | `{restart_at, reasons[], warned[]}` | automation §1 |
| `suppressed` | pending changes an Abort told us not to re-arm for: `[{kind, identity}]` where identity is e.g. the found build id or the modlist hash | automation §1 "don't re-arm until something new arrives" |
| `crashes` | `{consecutive, locked_out, last}` | automation §4.2 |
| `schedule` | the last handled occurrence per slot | automation §2 (missed slots, repeated hour) |

The journal (append-only JSON lines, already locked) records every change to the ledger with
its reason, so the history of a decision is never only in the ledger's current state.

### 1.3 How it's written

- **Atomic replace:** write `ledger.json.new`, flush it to disk (`FlushFileBuffers`), then
  `ReplaceFileW` over `ledger.json`. The old content is never truncated in place, so a crash
  mid-write leaves either the old ledger or the new one, never a torn file. (The config
  writer uses the same temp-and-rename rule, config §3.)
- **Write before act:** an operation's intent is written, and the write confirmed, before its
  first side effect. **If the write fails, the operation doesn't start** and the failure is
  the result.
- **Record after proof:** a stage is marked done only after its postcondition was observed
  (the process exited; the file is in place with the expected size; `quick_check` ok).
- **D2. Store.** **Recommend this JSON file.** The whole ledger is a few hundred bytes and
  changes a few times per operation; a database adds a dependency and a second failure mode
  for nothing. `rusqlite` stays for `integrity_check` on world copies, where it's needed.
  *Alternative:* a SQLite ledger. Transactions for free, but it hides what's in it from a
  2 am human with Notepad.

### 1.4 When it can't be read

A missing ledger on a directory that exists, an unparseable one, or one whose `format` is
newer than this manager knows: **the install's state is Unknown with the reason shown**, every
mutating `can` flag is denied with code `ledger_unreadable` / `ledger_newer`, and the manager
still serves status. The only way out is explicit: **Discard ledger** (the file is renamed
`ledger.json.unreadable-<utc>` first, never deleted) or install a newer manager. An unreadable
history is never treated as an empty one (`CLAUDE.md` §4, reads never fail open).

## 2. Run identity: binding a server to its log

Verification of a stop or a crash depends on *this run's* log, so the binding is part of the
contract (evidence: `conan-run-identity.md`).

1. **At spawn or Adopt, record the run:** PID, creation time, final image path (the identity
   from `CLAUDE.md` §2), the stub's PID and creation time, and the log binding below.
2. **The log binding is the `Log file open` stamp read from the file**, plus the byte offset
   where that line ends. Never the file's NTFS creation time (tunneling makes it lie, finding
   3). The stamp is local time and lands 0–2 s after the process's creation time; the run's
   log is the file whose open stamp is ≥ the process creation time (local) and earlier than
   any later run's. *Verify:* more boots, and a boot across a daylight-saving fall-back, where
   local stamps repeat (the frame counter in the next line disambiguates; *verify*).
3. **At Adopt, the log may already be mid-run:** record the current stamp and offset anyway.
   Verification only needs lines after the offset.
4. **Finding the run's log later:** `ConanSandbox.log` if its open stamp matches the record;
   otherwise the `ConanSandbox-backup-*.log` whose open stamp matches (someone booted the server
   while the manager was away). No file with the recorded stamp → the exit **cannot be
   verified**: Stopped (unverified), reason `log_missing`.
5. **`Log file closed` counts only after the recorded offset, in the recorded run's file.**
   Anything else is the stale-marker trap.
6. **Exit code:** available only while a handle is held at exit. After a manager restart it is
   unavailable, and classification uses the log and the world files alone (§3, table 2).

## 3. Reconciliation when the manager starts

Runs before anything else, every time the manager starts (first start, restart, upgrade,
reboot). State is **Unknown** until it finishes, and it finishes only by observing.

**Step 1: read the ledger** (§1.4 if it can't be read).

**Step 2: take the census** of processes running from the install (Phase 1's census, by final
path), and of `steamcmd.exe` running from this install's data directory.

**Step 3: match the recorded run against the census.**

| Recorded run | Census | Result |
|---|---|---|
| none | no server | **Stopped**, then the `-wal` check (saves §7): `-wal`/`-shm` present → "last exit was unclean", integrity on a copy, offer the recovery mount points. |
| none | a server | **Foreign** (lifecycle §7). Reported with its facts; never touched. Adopt is the user's decision. |
| matches (PID + creation time + image) | alive | **go to table 2** |
| recorded, but the PID is gone or belongs to another process | no server | **the run exited while the manager was away:** classify it from its log and files (**table 3**), then Stopped. |
| recorded, PID reused or mismatched | a different server from this folder | the recorded run exited (table 3) **and** a server the manager didn't start is running: **Foreign**. Never adopted automatically, even though it's "probably" the DSL or the user: `CLAUDE.md` §3. |
| recorded | the PID exists but can't be inspected | **Unknown**, reason `process_inaccessible` (an elevated or other-account process; user decision 2026-10-25). Nothing is launched. |

**Table 2: a matched, living run.** Identity is not readiness (lifecycle amendment
2026-10-25). The facts decide:

| Control window | Ports (game + query) | Ledger `stop` | State |
|---|---|---|---|
| present | both owned | — | **Running** |
| present | not both | none | **Starting** (if `origin = spawned`) or **Unknown, alive, not ready** (if adopted and never seen ready). Observed until ports appear or it exits. |
| absent | any | requested by Mosaic | **Stopping**; the record's `acknowledged` becomes true now (the window is gone), and the stop continues to be observed to its exit (§4.2). |
| absent | any | none | **D3**, below. |
| present | — | requested, not acknowledged | the request was recorded but delivery never confirmed: **D4**, below. |

- **D3. Alive, no control window, no Mosaic stop on record.** Either someone else closed
  it (the DSL, a user, Windows logging off), or it's hung in early boot before the window
  appears (~3 s after creation, boot evidence). **Recommend: report `Unknown (alive, no
  control window)` with CPU/IO facts, observe until it exits, then classify the exit (table
  3); never Stopping, because Mosaic didn't ask, and never Starting, because that implies we
  spawned it.** If it exits with the clean sequence it's *Stopped outside Mosaic*; otherwise
  Crashed. *Alternative:* call it Stopping on the strength of the missing window. Simpler to
  show, but it claims knowledge the manager doesn't have, and a boot hang would be shown as a
  shutdown.
- **D4. Stop recorded, window still present.** The manager posted `WM_CLOSE` (or died
  before it could) and the window never vanished. Posting is cheap and idempotent at the
  vendor's layer: a second `WM_CLOSE` to a server already exiting is ignored (the window is
  gone, so there's nothing to post to). **Recommend: re-validate the window belongs to the
  recorded process, then re-post once, journaled as `stop_reposted`.** The stop was
  authorized by the user; repeating its delivery fulfils that authorization rather than
  extending it. *Alternative:* never re-post; report "stop requested, delivery unknown" and
  wait for the user. Safer in principle, but it leaves a 2 am restart stuck for no reason the
  user would endorse.

**Table 3: classifying an exit the manager didn't watch** (automation §4.1, minus the exit
code, which is gone):

| This run's log (§2.4) | World files | Class |
|---|---|---|
| `Log file closed` after the recorded offset | no `-wal`/`-shm` | **Stopped outside Mosaic** (or the completion of Mosaic's own recorded stop → **Stopped, verified** once `integrity_check` on a copy passes) |
| `Log file closed` | `-wal`/`-shm` present | **Stopped (unverified)**, reason `wal_left_behind`: a clean log with a dirty world is a contradiction, reported as such |
| no `Log file closed` | any | **Crashed** (unverified). Crash recovery (automation §4.2) applies **only if** the run was `spawned` by Mosaic; an adopted run that dies while the manager was away is reported, not restarted: the manager never watched it run and can't know what it was doing. |
| log not found | any | **Stopped (unverified)**, reason `log_missing` |

The "fresh crash dump under `Saved\Crashes\`" marker in automation §4.1 has never been seen on
this install (finding 6). The class rests on what Mosaic observes and records itself (§4.10);
a vendor dump, if one ever appears, is an attachment to that record, not its basis.

**Step 4: resume or abandon the recorded operation** (§4), now that the server's state is known.

**Step 5: publish.** Every outcome above becomes a journal entry with its facts and a
snapshot revision. "Reconciled: run 7364 matched, Running, no operation pending" is as loud
as "Reconciled: recorded run exited unwatched; classified Crashed; recovery suppressed:
adopted run".

## 4. Operations: stages, what's recorded, what resumes

**One mutating operation per install at a time** (the ledger's single `operation` field
enforces it). Each has an `op_id`, the client that asked, and `authorizes`: the list of
stages the request covers, so a resumed operation can never do more than was asked. A stage
is written **before** its side effect as `stage: X, started`, and **after** proof as
`stage: X, done` with the facts that prove it.

**D5. Automatic continuation after a manager restart.** **Recommend: resume only a stage
that is (a) authorized by the recorded request, (b) non-destructive from where it stands,
and (c) whose prerequisites are re-proven from the world, not from the ledger. Every
destructive stage whose outcome can't be proven from the world halts with an explicit
recovery action offered.** The per-operation tables below say which is which. *Alternative:*
halt every interrupted compound operation for a human. Simpler, but it turns a manager
restart during a 3 am scheduled restart into a server that stays down until morning, which is
the unattended failure this project exists to remove.

### 4.1 Start

| Stage | Side effect | Proof | If the manager died here |
|---|---|---|---|
| `preflight` | none | no process from the folder, ports free, `-wal` check, modlist resolves, memory | re-run; nothing happened |
| `spawning` | `CreateProcess` (suspended) of the stub | — | **a suspended stub may exist that no record names.** The census shows a stub from the folder with zero CPU and no window: it's reported **Foreign**, with the fact "0 CPU time since creation". The user ends it; Mosaic doesn't guess. Conan's own "Server already running" refusal is a second guard against a double launch. |
| `spawned` | affinity/priority set, then resume | the record holds the stub's identity before resume | the run exists; proceed to identify |
| `identifying` | none | the Shipping child appears as the stub's child (census `started_by_stub`) | resume: observe; if the child never appears and the stub exits, Start failed |
| `starting` | none | ports owned (lifecycle §3) | resume observing (table 2) |

Recovery rule: a Start resumes only in its observation stages. A `spawning` interrupted
before the identity was recorded is never retried automatically.

### 4.2 Stop

| Stage | Side effect | Proof | If the manager died here |
|---|---|---|---|
| `requested` | `WM_CLOSE` posted | — | D4 |
| `acknowledged` | none | control window gone | observe |
| `exiting` | none | process handle signalled, exit code read | after a restart there is no handle: wait for the PID to vanish (process fact), exit code unavailable (§2.6) |
| `verifying` | copy `game_0.db` for `integrity_check` | `Log file closed` after offset in this run's log; no `-wal`/`-shm`; `integrity_check` ok on the copy | re-run the checks; they're read-only and idempotent |
| `verified` / `unverified` | journal + after-stop snapshot (saves §3.4) if verified | — | the snapshot stage is the capture operation below |

RCON is never on this path (lifecycle §4), so "RCON off" changes nothing here.

### 4.3 Restart and apply-build

Stop (4.2) → [snapshot (4.4) → update (4.6)] → Start (4.1), each stage proven before the next
begins. The record's `authorizes` says which were asked for. **No verified stop, no next
stage** (lifecycle §5): an unverified stop halts the restart and reports.

If the manager died between a verified stop and the start: Stopped, verified, with a journal
entry "restart interrupted after stop; Start not resumed automatically" and the Start
offered. **D6. Resume the Start automatically?** **Recommend: yes, when the restart was
scheduled or automation-triggered and the stop verified** (the conditions in D5 hold: the
user authorized a restart, Start is non-destructive, preflight re-proves the world). **No
for a manual Restart:** the human who pressed it may have moved on. *Alternative:* never.

### 4.4 Capture (snapshot)

Copy into a staging folder `<slots>\.incoming-<op_id>\`, fold and `quick_check` there, write
the manifest last, then rename the folder to its slot name. Interrupted anywhere: an
`.incoming-*` folder exists and **no slot does**. It's listed as "incomplete capture from
<when>", never as a slot, and removed only by the explicit Delete. The capture that was
interrupted is re-run from scratch if its operation resumes.

### 4.5 Mount and wipe

The destructive pair. Today's locked sequence (saves §4): snapshot → clear → copy in.

| Stage | Side effect | If the manager died here |
|---|---|---|
| `snapshot` | 4.4 | re-run 4.4; nothing destructive has happened |
| `clearing` | the live world unit is removed | **the world is partly or wholly gone, and its snapshot exists and verifies.** Start is denied (`can.start = mount_interrupted`). |
| `copying` | slot files written as `game_0.db.incoming-<op_id>` then renamed into place | same denial; a half-copied `.incoming-*` file is recognisable |
| `done` | manifest noted, run bookkeeping reset | — |

- **D7. Interrupted after `clearing` began. Decided (user, 2026-10-25), in two parts:**
  1. **Saves §3–4 are amended (dated amendment in `conan-saves.md`): snapshot-and-clear is one
     step.** The live world unit is **moved** into the before-mount slot, file by file, instead
     of copied and then deleted. A move on one volume is atomic per file, so no interruption
     can lose the world: the only partial state is "some files moved", and **completing the
     move is always safe and is resumed automatically** (authorized, non-destructive, re-proven
     by the files' presence). The before-mount slot is then the only copy, so a failed
     `quick_check` on it keeps the slot, marks it failed, and refuses the mount; it is never
     removed.
  2. **Interrupted in the copy stage** (the destination is empty, the slot untouched): Start
     stays denied and **two explicit actions are offered, neither taken automatically:**
     *Complete the mount* (re-verify the slot from disk, copy it in) or *Restore the snapshot*
     (mount the before-mount slot). Both are mounts into an empty destination; the choice of
     world is the user's. The rejected alternative, completing automatically because the user
     asked a minute ago, rests on exactly the kind of assumption this document refuses.
- **Wipe** is mount with no copy stage: snapshot → clear. Interrupted during `clearing`: the
  remaining world files are removed on resume (authorized, and the snapshot verifies), or the
  snapshot is restored on request. Start is denied until one happens, so a half-wiped world
  is never booted.
- The "also delete rolling backups" option runs **after** `clearing` is done and is not
  resumed: each `game_0_backup_N.db` deletion is journaled, and what remains is reported.

### 4.6 Workshop and game updates (SteamCMD)

| Stage | Side effect | If the manager died here |
|---|---|---|
| `snapshot` | 4.4 | re-run |
| `downloading` | `steamcmd.exe` child | **the child survives the manager** (it's spawned detached, like the server; `CLAUDE.md` §9). Reconciliation finds it by path under the data directory: state **Updating**, observed until it exits. Never a second SteamCMD for this install. |
| `verifying` | none | `appmanifest_443030.acf` build id / Workshop item manifests match what was asked | re-run |
| `done` | — | — |

A SteamCMD that exits while the manager was away leaves no exit code; verification reads the
manifests. A partial download is "not the proven build": reported, with Retry offered, and
Start allowed only if the install still verifies as *some* complete build (the server refuses
a broken install itself; *verify*). **A world snapshot is not a rollback of binaries.** The
upgrade snapshot `game_0_upgrade_tags_*.db` is the server's own and stays a mount source.

### 4.7 Config and modlist apply

Each queued edit carries its base (config §3). Apply = re-read → compare → write atomically.
Resume = the same procedure: an edit already in the file is dropped (nothing to do), an edit
whose base still holds is applied, anything else is a conflict and asks. **The procedure is
idempotent by construction, so it is always safe to resume.** A `.new` file left beside an ini
is removed and the write repeated. A corrupt queued-edit file follows §1.4: reported, not
emptied.

### 4.8 Countdown, suppression, crash count, schedule

All four live in the ledger, so a manager restart neither re-arms old work nor forgets a
lockout.

- **D8. A countdown interrupted.** `restart_at` has passed, or warnings were missed.
  **Recommend: never fire a restart whose warnings weren't all delivered. If the reasons
  still stand (re-checked: the update is still pending, the slot is still due within the
  missed-slot window, automation §2), start a fresh countdown with full warnings, journaled
  `countdown_restarted`. Otherwise drop it, journaled.** *Alternative:* fire immediately if
  `restart_at` passed. That restarts a populated server with no warning because a manager
  blinked.
- **Suppression** (`suppressed`) survives restarts: the same found build id or modlist hash
  doesn't re-arm; a new one does.
- **Crash count and lockout** survive restarts. A manager restart is not a clean cycle
  (automation §4.2 lists what is: a verified stop, or a human Start).
- **Schedule:** the last handled occurrence per slot, so a repeated hour fires once and a
  manager restart doesn't re-fire a slot already handled.

### 4.9 Manager upgrade

The installer asks the running manager to exit (`CLAUDE.md` §14). The manager:

1. refuses while an operation is in a destructive or child-owning stage (`clearing`,
   `copying`, `downloading`, `spawning`): reply `busy {op_id, stage}`; the installer waits or
   the user cancels. **No timeout on the installer's side kills the manager**; it's a human
   decision to abort an install.
2. otherwise writes the ledger, closes the pipe and exits; servers keep running (§3 of
   `CLAUDE.md`).
3. the new manager reconciles (§3) and refuses a ledger `format` it doesn't know (§1.4).

**D9.** **Recommend this deferral.** *Alternative:* a durable handoff of SteamCMD children
across manager versions. More machinery for a case the deferral avoids entirely.

### 4.10 The crash record Mosaic writes

The server's own crash reporting can't be relied on (no `Saved\Crashes\` after a real unclean
exit, evidence finding 6), and we don't ship the server, so we can't make it report. But the
manager is the one process whose job is to be watching when the server dies, and it can
author the crash evidence itself from facts it holds at that moment. **A crash is recorded by
Mosaic, from Mosaic's observations; nothing vendor-side is required.**

`crashes\<run creation time, UTC>-<pid>\` under the install's data directory, written at
exit classification:

| File | Holds | Source |
|---|---|---|
| `crash.json` | run identity; exit code (if watched, §2.6) and its meaning (`0xC0000005` access violation …); classification (table 3) and which facts drove it; the last vitals sample before exit (CPU, I/O, control window, ports); uptime from creation; `-wal`/`-shm` present; the server's `Session CrashGUID` from the log; the active operation and countdown, if any | the manager's own observations, the ledger, the run's log |
| `log-tail.log` | the last N lines of this run's log, after the recorded offset | the run's log (§2) |
| `vitals.jsonl` | the trailing window of CPU/IO samples the manager kept in memory (bounded) | the manager's sampling |

This is what Discord's "Crashed (with the log tail)" event and the GUI's crash view read.
The folder is bounded like a slot rotation (keep the newest 20 by default); older records are
pruned, journaled.

- **D10, declined (user, 2026-10-25): no Windows minidumps.** Having Windows write a minidump
  for the server (a `LocalDumps` registry sub-key, as FileZilla and NVIDIA do for theirs) was
  considered and rejected as bloat: it's a machine-wide administrator setting whose output
  only Funcom could read, and nothing in this contract would use it. Mosaic's own crash record
  is the whole crash story. Don't re-propose it without a concrete need.
- **D11. Amend automation §4.1.** Its Crashed row names "a fresh crash dump under
  `Saved\Crashes\`" as a fact. **Recommend a dated amendment replacing it with Mosaic's own
  crash record (this section), and listing a vendor or WER dump as an optional attachment.**
  Without the amendment an implementer would build a check for a folder that has never
  existed.

## 5. Clients, replies and replay

- Every mutating request returns an `op_id` at once (gui-plumbing §2). Its outcome arrives as
  `op_done` and is kept in the journal, so a client whose reply was lost asks `op_status
  {op_id}` and gets the recorded result. **A lost reply never causes a second request to act:**
  a repeated `stop` while `operation` holds a stop for the same run joins it and returns the
  same `op_id`.
- A client that reconnects after a manager restart gets the new snapshot; the revision gap
  tells it to resync. The reconciliation journal entries are the explanation it shows.

## 6. What must be proven (feeds the build-plan ledger)

Controlled first, with the stand-in and a scratch install; then once on the real development
install with per-occurrence approval.

1. Ledger write-before-act: kill the manager between the ledger write and the side effect, and
   between the side effect and the proof; both resume correctly.
2. Torn ledger: a truncated and a garbage `ledger.json` → Unknown, `ledger_unreadable`, every
   mutating `can` denied, status still served; Discard renames, never deletes.
3. Run binding: stale `Log file closed` in an earlier run's file is **not** accepted; a run
   whose log was rotated away is found by its open stamp; a missing log gives `log_missing`.
4. Table 2: each row reached with the stand-in (window present/absent, ports owned/not,
   stop recorded/not).
5. Table 3: exit while the manager is down, with and without `Log file closed`, with and
   without `-wal`.
6. A suspended stub with no record is reported Foreign, with its zero-CPU fact.
7. Mount interrupted after `clearing`: Start denied; both recovery actions work; nothing
   automatic happens.
8. SteamCMD child surviving a manager kill: found, Updating, never duplicated. **This is also
   the test of the `CLAUDE.md` §9 lesson** (rebuilding the manager killed the download): the
   child must be spawned detached for this to pass.
9. Countdown interrupted: no restart fires without full warnings.
10. Lockout and suppression survive a manager restart.
10a. A stand-in killed with an exception exit code produces a complete `crash.json` and log
    tail; the same stand-in dying while the manager is down produces a record with "exit code
    unavailable" and a classification from the log alone.
11. Upgrade request during `downloading` is refused with `busy`; after it, the manager exits
    and the new one reattaches.

## 7. Decisions (user, 2026-10-25)

Each recommendation accepted as written unless the row says otherwise.

| # | Decision | Recommendation |
|---|---|---|
| D1 | `<install id>` | SHA-1 of the final path, plus `install.json` |
| D2 | Ledger store | one `ledger.json`, atomic replace via `ReplaceFileW` |
| D3 | Alive, no window, no Mosaic stop | `Unknown (alive, no control window)`, observe, classify at exit |
| D4 | Stop recorded, window still present | re-validate the window, re-post `WM_CLOSE` once, journal it |
| D5 | Automatic continuation | only authorized, non-destructive, re-proven stages |
| D6 | Resume Start after an interrupted automated restart | yes for scheduled/automatic; no for manual |
| D7 | Mount interrupted after clearing | saves amended to move-not-copy (an interrupted move completes itself); an interrupted copy halts with two explicit actions |
| D8 | Interrupted countdown | never fire without full warnings; restart the countdown if reasons stand |
| D9 | Upgrade during active work | defer the exit; installer waits, no kill |
| D10 | Windows minidumps for the server (`LocalDumps`) | **declined by the user, 2026-10-25:** Mosaic's record is the whole story |
| D11 | Automation §4.1's "crash dump" fact | amend to Mosaic's own crash record (§4.10); a dump is an attachment |

Unchanged from the first draft: no timeout-based transitions, no kills, no hidden fallback,
no Mosaic metadata in game files. Real-server proofs need your approval each time and a
development world.

## Amendment (user, 2026-10-25, slice 2.3 review)

1. **Table 3 gains a row: the world is in use.** When the recorded run's exit is classified
   while another server from the install is running, that server has the world open, so
   whether the old run left `-wal`/`-shm` behind can't be known. A clean log alone is not the
   full clean sequence:

   | This run's log (§2.4) | World files | Class |
   |---|---|---|
   | `Log file closed` after the recorded offset | unknowable: another server from the install runs | **Stopped (unverified)**, reason `world_in_use` |

   Observed in the stand-in proofs: a new boot after the old run's clean close holds the
   world open (`games/conan/manager/tests/overwatch.rs`, the rotated-log proof).
2. **Where two behaviours are built.**
   - **D4's re-post** of `WM_CLOSE` is part of the stop, build-plan slice 3.1. Until then a
     recorded stop whose window is still present is reported as Unknown, reason
     `stop_delivery_unconfirmed`, and nothing is posted.
   - **The integrity check behind `unclean_world`** (a copy of the world, `PRAGMA
     integrity_check`) is part of the preflight, build-plan slice 4.1. Until then the
     snapshot reports the leftover `-wal`/`-shm` and claims nothing about the world.
3. **The ledger gains `last_exit`** (§1.2), from the lifecycle amendment of the same date
   (how a run ended is not a state): `{class, reason, pid, created, exit_code, recoverable,
   observed}`, written in the same atomic write that clears `run`, so the class survives a
   manager restart or upgrade and never disagrees with the record. The ledger's `format`
   becomes **2**; a format-1 ledger reads as one with no exit recorded and is written back as
   format 2.
4. **A first crash record lands in slice 2.3** (user decision, from the 2.3 review): §4.10's
   `crashes\<run created, UTC>-<pid>\` with `crash.json` and `log-tail.log` (the run's last
   200 lines after its recorded offset), written at a Crashed classification, watched or not,
   before the ledger forgets the run; the newest 20 are kept, and each pruning is journaled.
   `crash.json` holds the run's identity, the exit code with its Windows name where it has
   one, the exit time and uptime when watched, the classification and the facts it was drawn
   from, the last look's window and ports with the CPU and I/O totals read through the handle
   at exit, and the server's `Session CrashGUID`. The snapshot's `last_exit.crash_record`
   names the folder. **Still to come:** `vitals.jsonl` (needs the sampling history) and the
   active operation and countdown (need the operations), with 4.3/10.4 as planned. A record
   that can't be written is reported in `record_failures`; it never holds the exit back.

## Amendment (user, 2026-10-26, Phase 3 opening)

From the decisions recorded in `conan-lifecycle.md` (amendment of the same date), and the
build choices for slice 3.1 that follow from this contract.

1. **Table 3 depends on the recorded stop.** Its rows stand for a run Mosaic didn't ask to
   stop. With a stop on record:

   | Recorded | This run's log | Exit code (watched) | Class |
   |---|---|---|---|
   | force | any | any | **Stopped (unverified)**, reason `forced`; no crash record |
   | stop | any | non-zero | **Stopped (unverified)**, reason `exit_code_nonzero`; crash record written |
   | stop | no `Log file closed` | 0 or not watched | **Stopped (unverified)**, reason `exit_unclean`; crash record written |
   | stop | `Log file closed`, other rows of table 3 | — | as table 3 (`world_in_use`, `wal_left_behind`, `log_missing`) |
   | stop | `Log file closed`, no `-wal`/`-shm` | 0 or not watched | **Stopped, verified** once `integrity_check` on a copy passes; otherwise `integrity_failed` (the check ran and said no) or `integrity_unreadable` (the copy or the check couldn't be made) |

   None of these is recoverable.
2. **How verification copies the world (§4.2 `verifying`).** The copy goes in the install's
   quarters (`assay\`), never in the game's folders, and is removed after the check. It's
   refused as `world_in_use` if a server from the install is running, or if the world or its
   `-wal`/`-shm` change while it's copied.
3. **D4 as built.** A recorded stop whose control window is still present is re-posted
   **once**, durably: the stop record carries `reposted`, so a second manager restart doesn't
   post again. Only a stop this manager process didn't post itself is re-posted. One it did
   post whose window stays is Stopping, unacknowledged, until it exits or the user forces it.
   `stop_delivery_unconfirmed` (amendment of 2026-10-25, item 2) is retired.
4. **`op_status` (§5) is deferred to slice 4.3,** the first compound operation. Until then, a
   client that missed a stop's result finds it in the snapshot: `stop` carries the in-flight
   stop's `op_id`, and `last_exit.op_id` the stop the run ended under. `op_done` carries the
   outcome as it happens. Recorded in `TODO.md`.
5. **The ledger's `format` becomes 3:** `stop` gains `reposted` and `forced` (when a force was
   recorded), and `last_exit` gains `op_id`. A format-1 or format-2 ledger reads as a subset
   and is written back as format 3.

## Amendment (user, 2026-10-26, Phase 3 review)

From the review of slices 3.1–3.2; the user chose items 2 and 3.

1. **When the world counts as open.** One rule, `Census::world_occupied`. A server from the
   install runs, or a process named like one can't be inspected (a suspect, so "none runs"
   can't be said). A stub alone doesn't count: it hasn't opened the world, and a server it
   starts is seen by the next check. While the world counts as open, its `-wal`/`-shm` say
   nothing about a run that has ended. That applies at a **watched** exit as well as an
   unwatched one, so table 3's `world_in_use` row covers both. The assay asks the same
   question **before and after** its copy (item 2 of the Phase 3 opening amendment), so a
   server that starts while the copy is made refuses it.
2. **A spent re-post is withdrawn** (amends item 3 of the Phase 3 opening amendment). A
   recorded stop whose one automatic re-post is spent, whose control window still stands,
   and which this manager process didn't post itself, reached nothing. That happens when
   the re-post failed, or a manager died after making it. The stop record is withdrawn, as a
   failed operator stop's already is. The run is reckoned as it is without it (Running, or
   Stalled over Running). The journal records `stop_not_delivered` with why. The stop's
   `op_done` ends with the typed error `stop_not_delivered`. It's never posted again by
   itself; `can.stop` allows the operator to ask anew, which is a new stop. A withdrawal that
   can't be written leaves the state Unknown (`ledger_unwritable`) and is tried again at the
   next look. A stop this process posted or re-posted itself, whose window stays, is still
   Stopping, as before.
3. **`op_done.outcome`** is `{"ok": ExitFacts}` or `{"err": ConduitError}`, the shape of a
   response's result (`gui-plumbing.md` §2: "its result or typed error"). A withdrawn stop
   leaves no `last_exit`, so until `op_status` (4.3) a client that missed its `op_done` sees
   only the run's state; the journal holds the record (`TODO.md`).
4. **`op_progress` is sent** as `gui-plumbing.md` §2 already says: at every look the
   overwatch takes on its own clock while a stop's run is watched alive,
   `{op_id, kind, activity, acknowledged}`. The snapshot keeps `activity` as state.

## Amendment (user, 2026-10-29, Phase 3 correctness review)

1. **D4's automatic re-post is retired.** The operator chose to prevent an unexpected later
   stop when a failed `WM_CLOSE` and a failed ledger rollback leave a prepared stop record.
   A stop is written as *prepared* before `WM_CLOSE`; only a successful post is then recorded
   as `posted`. Recovery never posts `WM_CLOSE` for a prepared record. With the control
   window still present, it withdraws that record, journals `stop_not_delivered`, ends its
   operation with that typed error and shows the run as it is. A confirmed `posted` stop
   remains Stopping across a manager restart; its window and exit are still observed.
   If a prepared record's window has already gone, delivery cannot be attributed to Mosaic:
   the live state is Unknown (`stop_delivery_unconfirmed`), and an exit is Stopped
   (unverified) for that reason. A manager that posted `WM_CLOSE` but could not yet write
   the confirmation retries the write before each observation. If it dies before that
   write lands, recovery treats the record as prepared. This favors an honest unverified
   result over a second post. The format-3 `reposted` field is read for compatibility but
   never causes another post. Format 4 adds `stop.posted`; older records read it as false.
2. **Progress belongs to its tick.** At the start of each tick look, the previous activity
   is cleared. If CPU or I/O cannot be sampled at that look, `activity` is null in the
   snapshot and `op_progress`; the prior reading is never reported as current movement.
   The prior counters remain available to compare with the next successful sample.

## Amendment (user, 2026-11-01, ledger failure trace)

1. **A reported file replacement failure may have changed the directory.** `ReplaceFileW`
   errors 1176 and 1177 do not promise that `ledger.json` remains at its old name when no
   backup path was supplied (evidence: `conan-ledger-replace-force-2026-11-01.md`). §1.3's
   old-or-new claim is narrowed: the file is never truncated in place, but an interrupted
   replacement may also leave the target name missing. After *any* failed ledger write, the
   manager rereads the actual `ledger.json` before another decision. Missing or unreadable
   means Unknown with mutation
   denied under §1.4; a stranded `.new` file is not promoted automatically. It never treats a
   failed write as proof that the proposed ledger landed or that the old one survived.
2. **Force has intent and proof.** Format 5 adds `stop.force_pending`, written before the
   exact-process `TerminateProcess` call. `stop.forced` is written only after that call
   returns success. A later exit with pending force but no confirmed force is Stopped
   (unverified), reason `force_outcome_unconfirmed`, never recoverable, and is never labeled
   `forced`. A live run with pending force is Unknown until its record can be resolved; no
   recovery step repeats a force request. A manager that observed success retries the
   confirmation before its next look. Format-3/4 `forced` records are read as pending,
   because the older writer recorded them before the OS call. Their outcome remains
   conservative. A confirmed force keeps the existing `forced` exit classification.

## Amendment (user, 2026-11-01, slice 4.1 opening)

**The ledger's `format` becomes 6: `footprint`.** The start preflight's memory check
(`conan-lifecycle.md`, amendment of the same date, item 2) compares free memory with what the
install's server last needed. `footprint {pid, created, peak_working_set, peak_commit,
observed}` records the peaks of the last run the manager **watched** to its exit, read
through its handle, written in the same write that records `last_exit`. An exit the manager
didn't watch leaves the previous footprint, which names its own run. Windows keeps a
process's peak counters for its whole life, so a manager restart mid-run loses nothing. A
format-1 to format-5 ledger reads as one with no footprint.


## Amendment (2026-11-08, slice 4.2)

Build choices within §4.1, recorded with the lifecycle amendment of the same date, approved by
the user on 2026-11-17.

1. **The ledger's `format` becomes 7: `operation`, for a Start:** `{op_id, kind: "start",
   requested_at, stage, ports, stub}`, where `stage` is `spawning`, `spawned`, `identifying`
   or `starting`, `ports` is what the server was asked to bind, and `stub` is
   `{pid, created, image, thread}` from `spawned` on. §1.2's `requested_by` and `authorizes`
   wait for the slices that need them: no client's name reaches a command yet, and a plain
   Start authorizes only itself. A format-1 to format-6 ledger reads as one with no operation.
2. **`spawned` is resumed idempotently.** A manager that finds a start at `spawned` resumes the
   recorded stub's first thread, once this look's census has proven the stub (PID, creation
   time, path) and the thread is proven the stub's. A suspended thread starts; a running one
   is left as it is. That is what "proceed to identify" needs when a manager stopped between
   the record and the resume. It's never a second spawn.
3. **`identifying`:** the server is the recorded stub's child (its parent, and created after
   it: the census's `started_by_stub`). It's recorded as `run`, `origin: spawned`, in the same
   write that records `starting`, and watched by its handle from then on. Its log is bound from
   the log's start, as soon as the log has opened. A server whose stub has gone can't be
   proven the start's own: it's Foreign, and the start failed.
4. **`spawning` with no stub on record** is abandoned (`start_interrupted`), never retried. A
   stub it left is Foreign, with its zero CPU time (proof 6).
5. **`op_status`** (§5, slice 4.3) must answer for a start too: until then, a client that
   missed a start's `op_done` finds a ready server in the snapshot, and a failed or abandoned
   start only in the journal (`TODO.md`).

## Amendment (2026-11-08, later: stop acknowledgement)

Build choices within the lifecycle amendment of the same date (the user's decision that either
fact acknowledges a stop), approved by the user on 2026-11-17.

1. **The ledger's `format` becomes 8: `stop.log_mark`,** the length of the run's log when the
   stop was recorded, before `WM_CLOSE` was posted. A format-1 to format-7 stop reads with no
   mark, and only its window's going acknowledges it.
2. **`acknowledged` is set by either fact** (§1.2, table 2, §4.2): the control window gone, or
   `Engine exit requested` in the run's log beginning at or after `log_mark`. A posted stop
   whose window still stands is Stopping, as before; the log's fact only acknowledges it
   sooner. The journal's `stop_acknowledged` names the fact.
3. **A prepared stop is unchanged.** One whose post was never confirmed is withdrawn while its
   window stands (amendment of 2026-10-29), whatever its log says. With a window that can
   outlive the request by a minute, a manager lost between the post and its confirmation
   would withdraw a stop the server had taken, show the run Running while it tears down, and
   class its exit as outside Mosaic. Whether the log's fact should confirm delivery is the
   user's decision (`TODO.md`).

## Amendment (user, 2026-11-08, delivery by the log)

1. **The run's log proves a prepared stop delivered** (amends item 1 of the 2026-10-29
   amendment, and item 3 of the amendment of 2026-11-08, later). A stop whose post was never
   confirmed was delivered when the run's log shows `Engine exit requested` beginning at or
   after the stop's `log_mark`, whether its control window still stands or has gone. Recovery
   records it posted and acknowledged in one write, journals `stop_delivery_confirmed` (with
   the mark and the fact) and `stop_acknowledged`, and the run is Stopping; its window and its
   exit are then observed as any posted stop's are. An exit nobody watched is classed as a
   posted stop's would be. Recovery still never posts `WM_CLOSE`. With no such line after the
   mark (no mark, no log heard, or a request before it), the 2026-10-29 rule stands: withdrawn
   while the window stands, `stop_delivery_unconfirmed` once it has gone. Why: the server
   Mosaic started on 2026-11-08 kept its window for 65 s after the request
   (`docs/evidence/conan-start-2026-11-08.md`, finding 6), so a manager lost between its post
   and the post's confirmation would have withdrawn a stop the server had taken, shown the run
   Running while it tore down, and classed its exit as outside Mosaic.

**Build choices within it (engineer, 2026-11-08), approved by the user the same day:**

2. **`stop.posted` now means delivered,** with no format change. It's true after a confirmed
   post, or after delivery proven by the log; the journal's `stop_delivery_confirmed` says
   which. A new field only to tell the two apart wasn't added: nothing decides differently on
   it.
3. **What the mark can't tell.** `Win RequestExit` doesn't name who asked
   (`conan-official-launcher-shutdown.md`). An exit asked for by someone else after the stop
   was recorded, when Mosaic's own post never happened, is counted as Mosaic's delivery. That
   needs a manager lost between the record and the post, and someone closing the server before
   a manager returns. Mosaic had been asked to stop it, and it stopped either way; what's lost
   is the attribution (`stopped_by_mosaic` rather than `stopped_outside_mosaic`). An unclean
   end is Stopped (unverified), as any recorded stop's is, never Crashed.

## Amendment (user, 2026-11-08, an exit requested outside Mosaic)

1. **A run whose own log shows its exit requested, with no stop of Mosaic's on record, is
   Stopping,** reason `stopping_outside_mosaic`, whether its control window still stands or
   has gone (amends table 2: its Running row and D3). Someone else asked it to exit: Funcom's
   launcher, a person or another program; `Win RequestExit` doesn't say who
   (`conan-official-launcher-shutdown.md`). D3 stands for a windowless run whose log says
   nothing of the kind. Why: a clean exit no launcher asked for took four minutes to tear down
   on 2026-10-18 while the DSL called it running (`conan-automation.md` §3), and a server
   Mosaic started kept its window for 65 s after the request
   (`docs/evidence/conan-start-2026-11-08.md`, finding 6). Mosaic showed such a server Running,
   then Unknown, while it shut down. "Terminated" was considered and rejected: the process is
   alive, and saving, until it exits.
2. **Such a run that dies on the way out is Stopped (unverified), never Crashed** (amends
   table 3's "no `Log file closed`" row): reason `exit_unclean`, or `exit_code_nonzero` for a
   watched exit; a crash record is written, and it's never recoverable, so crash recovery
   never restarts a server someone asked to stop. Why: run 28488 was asked to exit by Funcom's
   launcher and died in its silent teardown (`conan-crash-record-smoke-2026-10-25.md`, update
   of 2026-10-26); as Crashed, a run Mosaic had spawned would have been restarted. A clean exit
   is Stopped outside Mosaic, as before. A process that vanishes with nothing in its log asking
   is still Crashed: a crash and an outside kill (`taskkill /F`) look the same.

**Build choices within it (engineer, 2026-11-08), approved by the user the same day:**

3. **Guards.** Stop is refused with `stopping_outside_mosaic`: there's no stop of Mosaic's to
   join, and the server has already taken a request. Start is refused with the same reason.
   Force follows the usual rule, only once Stalled: a window gone in a shutdown is no reason to
   force, as it isn't for Mosaic's own acknowledged stop (`conan-lifecycle.md`, amendment of
   2026-10-26, item 4).
4. **A start's server** whose exit is requested is Stopping too. Its start completes if the
   server owns its ports, and otherwise fails at the exit, as any start does.
5. **`crash.json` format 2** adds `classification.exit_requested`: the run's log shows its exit
   requested, whoever asked. With `stop_requested` false, the request came from outside Mosaic.
6. **Nothing new in the ledger.** The state rests on the run's log, which is heard again at
   every look and after a manager restart. A run with no log found is reckoned as before. No
   `op_progress` is sent, since no operation of Mosaic's is under way; the journal's `state`
   entry carries the reason.

## Amendment (user, 2026-11-08, slice 4.3 opening: Restart and `op_status`)

Recommended by the engineer and decided by the user before slice 4.3, in which Restart (§4.3)
and `op_status` (§5) are built.

1. **A restart is its own record, made of an ordinary stop and an ordinary start** (amends
   §1.2, §4's "the ledger's single `operation` field" and §4.3). The ledger's `format` becomes
   **9**: `restart {op_id, requested_at, stage, stop, start}`, where `stage` is `stopping`,
   `stopped` or `starting`, `stop` is its stop's `op_id`, and `start` its start's, once it has
   one. Its stop is an ordinary `stop` record and its start an ordinary start `operation`, each
   with its own `op_id`, progress and `op_done`; the restart has a third `op_id` and its own
   `op_done`. Its record is written with its stop's, before `WM_CLOSE`; `stopped` in the same
   write that records the stop's verified exit; `starting` in the same write as its start's
   `spawning`. One operation is still under way at a time: a restart's stop and its start never
   overlap. Why: every `op_id` ends exactly once, and a Stop pressed during a restart joins the
   stop already under way. The rejected alternative, one `op_id` across both halves inside
   `operation`, would end one `op_id` twice and put restart-only branches into the stop and the
   start.
2. **A restart that can't finish is refused before its stop is sent:** when the run has no log
   its stop could be verified by (`log_missing`), or when its start would be refused for a
   reason a stop can't change: `settings.json` or `modlist.txt` can't be read, or a mod line
   isn't an absolute path, names a mod that's missing, or one that can't be read (the
   preflight's own refusals, `conan-lifecycle.md`, amendment of 2026-11-01, item 5). A held port
   or a process in the folder can only be judged once the server has gone, so the start's own
   preflight checks them, as any start's does. Why: otherwise a typo in `modlist.txt` makes
   Restart mean "stop and stay down".
3. **A Stop or a force during a restart: the restart gives way,** and ends `restart_abandoned`,
   naming the operation that took its place. During its stop, a Stop joins that stop, so nothing
   is posted twice, and a force joins it as a force joins any stop. During its start, either
   takes the start's place, as it would any start's (`conan-lifecycle.md`, amendment of
   2026-11-08, item 6). Why: "I want it down" never waits for a boot, which a hang could make
   endless.
4. **D6 extended: a manual restart whose manager was lost before its start began is never
   continued.** Found at reconciliation during its stop, the stop is seen through as any
   recorded stop is; found `stopped`, the install is Stopped, verified. Either way the restart
   ends `restart_interrupted`, journaled with "Start not resumed automatically", and Start is
   offered. Found `starting`, its start is watched to its end as any start is (D5), and the
   restart ends with it. Until slice 10.1 every restart is manual.
5. **`op_status {op_id}`** (§5): an operation under way is answered from the ledger, with its
   record as the snapshot shows it; one that has ended from the journal, where every `op_done`
   is now also written whole, as one `op_done` entry, and `op_status` finds it. An `op_id` the
   journal doesn't hold is the typed error `op_unknown`: it keeps ten files of 4 MiB, and holds no
   `op_done` entry from before this build. A journal file that can't be read is an error, never
   "unknown". Observers may ask: it's status, as the snapshot is. The rejected alternative, a
   separate bounded file of outcomes, is faster to read but a second record of what the journal
   already holds.
6. **`crash.json` format 3 adds `under_way`:** the stop, start and restart on record when the
   run died, as the snapshot shows them (§4.10's "active operation"). The countdown joins with
   10.1, which brings countdowns, and `vitals.jsonl` with 10.4, which reads it (`build-plan.md`,
   amendment of the same date).

**Build choices (engineer), approved by the user with the decisions above:**

7. **Guards.** Restart is allowed exactly when Stop is, and refused with Stop's codes; also
   `not_running` when nothing runs (Start is the way), and `log_missing` (item 2). A repeated
   Restart joins the one under way. During a plain stop it's refused `stopping`; during a plain
   start it's allowed, and its stop takes the start's place as a Stop's would. While a restart
   is on record and its start doesn't exist yet, Start is refused `restarting`; once it exists, a
   Start joins it, as it joins any. `can.stop` is allowed during a restart's stop and between its
   stop and its start, since a Stop then makes the restart give way (item 3), though a plain
   stop under way shows `stopping`.
8. **When the start follows.** At the first look after the verified stop at which nothing runs
   from the install: never on a timer. A lone stub is waited for: the old run's stub exits in
   the same 0.5 s sample as its server in every observed stop
   (`conan-official-launcher-shutdown.md`). A server found instead refuses the start, as
   `install_in_use`. A Stop in that moment ends the restart and joins its stop, which has
   already ended (`op_status` has its outcome).
9. **Outcomes.** `{ok: {stopped, started}}`: how the old run ended, and the server started.
   Otherwise `restart_halted` (its stop ended unverified or was never delivered; the server
   stays stopped), `restart_start_failed` (its start was refused, or failed; the params name
   the start and its code), `restart_abandoned` or `restart_interrupted`. The warnings its
   start's preflight goes ahead despite are journaled with that start's `start_requested`, as
   any start's are.
10. **What clients see.** The snapshot's `restart {op_id, requested_at, stage, stop, start}` and
    `can.restart`. A restart sends no `op_progress` of its own; its stop and start send theirs.
    The CLI gains `restart` and `op-status`.

## Amendment — user decisions, 2026-11-18, later: the manager is the Overwatch (step A1)

What this doc calls "the manager" is the Overwatch. Its Conan program is `DLO.exe` (it was
`mosaic-conan.exe`), its crate `conan-dlo`, and the module `overwatch.rs` is `watchkeeper.rs`.
The wire's `manager_*` names are `overwatch_*`, at protocol version 2. The mutex and pipe names,
the data folder and every record on disk are unchanged. The text above keeps the old names as
history. Details: `conan-lifecycle.md`, amendment of the same date.

## Amendment (user, 2026-11-18, later: step A2 opening)

From the decisions recorded in `conan-saves.md` (amendment of the same date).

1. **§1.1's "nothing of Mosaic's is ever written inside the game's folders" has one exception:**
   the slots folder `<install>\Mosaic-Backups\` (saves §2), so a world's move into its slot
   stays on one volume.
2. **D7, part 1, is amended:** a before-mount or before-wipe slot that fails its check is still
   kept and marked failed, but it no longer refuses the mount or wipe by itself. The operation
   goes ahead when the request accepted replacing a damaged world; otherwise it halts as
   `mount_interrupted` does, with Start denied and the explicit actions offered. Nothing is
   ever completed automatically.
3. **A queued Start** (saves amendment, item 4) is not a recorded operation while it waits: an
   Overwatch lost then finds no start on record and offers Start, as D6 says for a manual one.
