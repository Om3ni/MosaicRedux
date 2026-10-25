# Conan development workflow — DRAFT (2026-10-25)

Source: user-reported workflow in `../evidence/plan-review-2026-10-25.md` update.
The requested direction is accepted for design. Open decisions below must be resolved
before implementation; no program termination, script edits or publishing occurred.
Owner: Conan manager for process/workflow policy, Conan GUI for presentation; shared
UI only for proven common components. Universal Deploy(t) remains a later phase.

## Workflow to support

Dev Kit work → user compiles/saves → close editor → existing Python cook/push script
→ launch server → launch game. Provide clear actions for these existing steps, with
actual progress and outcomes. Do not substitute a newly invented cooker or claim that
closing the editor proves all work was saved. The accepted manager-owned editor
launch/identity/cook guard is recorded in lifecycle and GUI-plumbing amendments.

The existing script's arguments, working directory, exit behavior, subprocess tree,
outputs and cook/push separation must be inspected read-only before integration.
Logs/commands must be redacted. Keep user script behavior and source intact unless
a specific edit is authorized. Existing GUI/CLI apply-build contracts still apply.

## Proposed design slices (not yet added to LOCKED build order)

| Work | Recommended lead / alternative | Evidence and proof required |
|---|---|---|
| Existing script integration, refining 9.4 | Sol / Opus | Validate real arguments; failed cook cannot become successful push; lost pipe/GUI close cannot fabricate completion; record actual output identity. |
| Resource diagnostics | Sonnet / Sol for view; Sol / Opus for data collection | Identify requested readings and their OS/tool source, unavailable states, sample age and overhead. No claim that Mosaic can embed a Dev Kit window without evidence. |
| Cook-time program controls | Opus / Astra | Explicit target selection, exact identity, unsaved-work behavior, failure/cancel/crash recovery and no cross-instance interference. |
| Funcom-launcher action | Sol / Opus | Verify configured executable and target install; enforce ownership boundary with Mosaic before launch. |

## Open decisions

- **Startup update check — decided:** manager startup and Conan GUI open. See the
  dated automation amendment for the existing found-update policy. Checks are not
  permission for uncontrolled downloads or a second update engine.
- **Diagnostics scope — decided:** memory pressure, cook progress log, filtered
  warnings/errors and completion. ❓ Proposed measurements: available/total physical
  memory, system committed memory/commit limit, and memory used by the observed cook
  processes. Display each distinctly with sample age/unavailable state; do not reduce
  unlike measurements to an unexplained health percentage. Verify OS measurements
  against Windows observations. Cook progress comes from actual script output; do
  not invent a percentage if the script reports only stages. Confirm script exit and
  expected artifacts before reporting success. Warning/error filtering is a view
  over the retained bounded log, not a replacement for the full output or exit result.
  Inspect actual log formats before defining severity patterns. No editor-window
  embedding or undocumented diagnostic API is required for this scope.
- ❓ **Cook mode targets:** recommend an explicit per-program opt-in list; never infer
  that a program is nonessential from its CPU/memory use. Resolve whether suppression
  means graceful close, lower priority or suspension. Those have different effects;
  suspension does not generally release the memory cooking needs.
- ❓ **Force termination:** recommend graceful close first and per-program force opt-in,
  with no automatic time-based escalation. Define what happens if a program refuses,
  and whether the cook waits, is cancelled or proceeds without closing that program.
  Server/manager/PZ protection remains in force; arbitrary image-name killing is out.
- ❓ **Restoration:** choose whether closed programs are relaunched afterwards. Restoring
  a process is not restoring unsaved documents. Specify cancel, failed cook, lost
  manager and already-restarted-program behavior before any suppression feature ships.
- ❓ **Funcom coexistence:** recommend launching it for a separately configured install.
  For the same install, require an explicit ownership transfer with no active Mosaic
  mutation/automation; the existing prohibition on competing controllers still holds.
  The button itself is requested, but its same-install handoff policy is not approved.
- **World selection — requested:** let the user choose the server install and save
  source independently, including an existing world or a new world. Conan's fixed
  `game_0.db` remains the live destination. ❓ Recommend extending the existing save
  mount path to import an external world into a validated Mosaic slot, then mount it:
  show source and destination, require source consistency and a stopped destination,
  copy the complete world unit where relevant, validate the copy and snapshot the
  destination before replacement. Never copy `serveruid.txt`; never modify the source.
  A running source's live database is not a safe import; a consistent completed backup
  is a distinct source. Unknown source build/mod requirements must be visible rather
  than invented. Define mod compatibility checks and damaged/unverified-source
  confirmation before implementation. This extends saves §4's enumerated sources;
  it must be amended there when the detailed contract is approved. New-world creation
  uses the existing snapshot-first wipe path. Exact test paths are chosen at execution,
  not hard-coded to the current Downloads install. Prove new-world/mod-item persistence.

The new controls belong in a later, separately reviewable development-workflow slice
after lifecycle safety is proven. Exact placement is a recommendation for the user,
not an automatic expansion of Milestone A or the definition of "proven".

## Save database inspector — read-only scope approved (user, 2026-10-25)

The user also requests a SQL database explorer ("DB cracker") and verification of
the selected save. Conan's world is SQLite; use the already approved SQLite dependency
through the saves owner rather than add a separate live-world writer.
Recommended lead: Sol / Opus for database inspection and validation, Sonnet / Sol for
the view; Astra / Opus reviews the source-copy and verification boundary.

**Approved scope:** read-only inspection: schema/table list, row counts, paginated
filtered rows, bounded read-only queries and an integrity report on a working copy.
Save editing and repair are outside this scope. The database
must be treated as untrusted input; queries need row/time/output limits and a read-only
connection with prohibited write/attach/extension operations. Exact query restrictions
must be verified with the SQLite interface before promising an unrestricted SQL box.
No automatic export of player data to logs, telemetry, Discord or repository fixtures.

Use an already consistent save/backup or capture while the source is stopped. Copy
the required database/WAL state consistently; do not open a live game's database for
modification or infer that copying just its `.db` copied the latest world. WAL recovery
or integrity work that can write operates only on the disposable working copy; the
inspector subsequently opens the prepared copy read-only. Source files stay unchanged.

Report separate facts:

- **Structural check:** SQLite integrity result on the copy, with source identity and
  capture time; unreadable/incomplete source is an error, not an empty world.
- **Save provenance:** verified clean exit for this captured run, unverified exit, or
  unknown provenance. A passing integrity check never upgrades that status.
- **Game/mod persistence:** only observed game checks can establish that item logic and
  intended game state survived. Table counts can aid diagnosis, not certify gameplay.

Proof: clean/corrupt/truncated databases, missing sidecars, failed reads, oversized
results, prohibited SQL, cancelled query, source mutation and unknown provenance.
No save-editing or repair controls are included. The read-only scope is approved;
query restrictions, copy preparation and the proof procedure still require a concrete
implementation contract. A UI being drawn is not evidence that verification works.
