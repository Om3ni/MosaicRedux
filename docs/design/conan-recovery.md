# Conan operation recovery — DRAFT (2026-10-25)

User requested explicit recovery contracts in response to R3. This draft closes the
questions on paper for review; it does not approve a persistence format or new policy.
Evidence: `../evidence/plan-review-2026-10-25.md` R3; locked lifecycle, saves, config
and automation designs. Owner: `games/conan/manager`; no Hub or GUI recovery policy.
Recommended lead: Opus, alternative Astra; Fable for unresolved contract analysis.

## Proposed common contract

Before a side effect, durably record the authorized intent, `op_id`, install identity,
operation stage and recovery references in the manager's own data. If that write fails,
do not perform the side effect. Record completed stages only after observing their
postconditions. A recorded intent is not evidence that the side effect happened.
Exact versioned format, atomic replacement and durability mechanism must be specified
before 2.3; no store implementation is chosen here.

Only one mutating operation owns an install at a time. Startup first reconciles its
record with process identity, files and operation children. Unreadable/corrupt records
are reported; they never become an empty successful history. Do not replay a command
merely because its reply was lost. Reconnects recover the existing operation result.

Exit verification must identify the current run and its log generation/boundary,
including truncation/rotation, rather than searching any log for `Log file closed`.
No current-run proof means unverified. A recorded identity alone cannot make a
Starting or Stopping process Running. Missing process-query permission is Unknown,
not absence. Foreign identities remain untouched.

## Operation recovery proposal

| Interrupted operation | Reconciliation and proposed next action | Required failure proof |
|---|---|---|
| Start before/after spawn | Find the exact server/stub and pending launch record first. Observe existing matching processes; never duplicate a launch. Ambiguous association becomes Foreign/Unknown. A confirmed failed launch is reported. | Crash before spawn, after spawn but before identity recording, suspended child, missing executable, PID reuse. |
| Stop | Matching live server plus durable stop intent remains Stopping; resume observation. If delivery is not established, revalidate the exact window/process before considering delivery. Once exited, verify this run's log and world copy. | Manager loss before/after `WM_CLOSE`; missing window; old exit marker; log rotation; read failure; RCON off. |
| Restart / apply-build | Recover the current constituent stage. Proceed only when the previous stage's postconditions are proven and the recorded request authorizes the next stage. No verified stop means no update/start. | Loss at every stage boundary; lost response does not duplicate update or spawn. |
| Capture | A complete verified slot can be recognized; an incomplete temporary slot cannot be listed as valid. Retain/report failures until safe cleanup is established. | Partial copy, disk full, failed check, failed manifest write, cleanup denied. |
| Mount / wipe | Validate the saved recovery snapshot and exact target before interpreting staged changes. An incomplete replacement must block Start. Report interrupted state and offer an explicit recovery action. Never assume an empty destination means a completed wipe. | Loss after snapshot, during removal, during replacement and before completion record. |
| Workshop / game update | Reconcile any still-running SteamCMD child before another operation. Partial install is not launchable as a proven update. Report the stage and offer retry/repair; a world snapshot is not rollback of server binaries or mods. | Lost pipe/manager, child still alive, partial download, update failure, disk full, stale build metadata. |
| Config / modlist apply | Re-read destination and durable base/value. Recognize already-applied changes; retain conflict behavior if another writer changed it. Do not blindly repeat an old write. | Rename completed but record missing; source read fails; external edit; corrupt pending record. |
| Countdown / crash recovery | Preserve pending reasons, Abort suppression, handled schedule occurrences and crash count so a manager restart neither re-arms old work nor clears lockout. Reconcile the current server before action. | Restart after Abort, repeated DST hour, loss during crash capture, count-write failure. |
| Manager upgrade | Reattach the exact server and recover operations through these same rules. Unsupported durable-record version reports incompatibility, never an empty record. | Upgrade with Running/Stopping server; pending file operation; incompatible record. |

## Decisions to lock

- ❓ **Automatic continuation:** recommend continuing only a previously authorized,
  non-destructive next step with proven prerequisites; interrupted mount/wipe/update
  requires an explicit recovery action when its outcome is ambiguous. Alternative:
  require manual resumption for every interrupted compound operation, simpler but
  weaker unattended operation. Specify the per-stage choices before implementation.
- ❓ **Stop request delivery:** recommend recognizing a proven acknowledgement and
  observing thereafter; for ambiguous delivery, decide whether re-posting to the
  revalidated control window is allowed. Do not infer delivery from elapsed time.
- ❓ **Interrupted mount recovery:** recommend explicit restore/retry using the retained
  snapshot. Automatic rollback is an alternative but is itself a destructive write
  and needs an approved contract. A snapshot alone does not implement recovery.
- ❓ **Upgrade during active work:** recommend deferring manager replacement while a
  file-changing operation/SteamCMD is active, without stopping a server. Alternative:
  design a durable child/operation handoff; more complexity. The existing lesson that
  rebuilding a manager can kill its SteamCMD child must be tested, not assumed fixed.

No new timeout-based state transitions, kills, hidden fallback or game-file metadata.
All tests first use controlled fixtures/helper processes. Real-server proofs require
the user's per-occurrence authorization and a disposable development world.
