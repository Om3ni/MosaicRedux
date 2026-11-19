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

## Update 2026-11-17: the dev loop is Milestone A — DRAFT

After slice 5.2 the user tested the build plan's Milestone A ("Cook → Restart → test works")
against their real loop: the window has nowhere near the parity a working dev cycle needs. Mods
are tested alone **and** together with the popular mods players run with them, and the loop
uses every feature of Funcom's launcher. The reference for what a working loop looks like is
the frozen PZ app (`pz-frozen`: its README, `docs/USER-GUIDE.md` and components).

### What parity means (read 2026-11-17)

The frozen app's surface: provisioning; the game switcher; Start / Stop / Restart / Update and
a status pill; mod profiles; Workshop IDs or URLs and local `.pak`s (browse or drag), load order
by drag, downloads before start with retries; mod list import and export; a settings editor
(grouped, searchable, explained) and an editable raw-files view; backups with integrity tags
and a wipe; a live server console and SteamCMD output; an RCON console with a per-game cheat
sheet; a server panel (state, uptime, players, FPS, map, mod count; public and local connect
addresses and passwords, each with a copy button); quick actions (launch the client, check mod
updates, broadcast, restart warnings); scheduled restarts with warnings and Abort; auto-check
mods with restart on change; the build / branch switch.

Funcom's launcher, from its own keys in the install's `ServerSettings.ini`
(`DedicatedServerLauncher*`, names only): scheduled restarts (per day, minimum uptime, three
warning delays and messages); an auto-update strategy and background check delay; backups
(path, trimming limit); Discord (webhooks, username, timestamps; ready, restarted and shutdown
messages); extra command-line parameters; the mod list and its switch; process priority,
affinity mask, all cores; a script to execute; start if not running; SteamCMD disabled. Its
screens also edit the server's settings. Anything beyond these keys (a log view, an RCON
console) is *verify*: the launcher is read, never run (`CLAUDE.md` §1).

### Decisions (user, 2026-11-17)

1. **No mod profiles.** They were tried in the old app and were a mistake. `conan-mods.md` §1
   stands: `modlist.txt` is the one list.
2. **No mod list import or export.**
3. **Load a mod from a path,** as Funcom's launcher does (a local path goes into `modlist.txt` as
   it is: `conan-mods.md` §3, Direct, and `docs/evidence/conan-mods.md` row 4). No dragging from
   the Workshop folder: nobody remembers a hundred mods' Workshop ids; they're looked up.
4. **A full RCON console:** some mods can only be tested through RCON commands.
5. **The server panel.**
6. **Launching the game client waits:** it's handy, but it should follow Conay's logic, which is
   discussed after everything else. Out of scope until then.
7. **Launching the Dev Kit offers, at the same moment, to close and exit Mosaic,** so the two
   never run at once: they fight for memory (the 4.3 proof saw 15.3 GiB of commit for the Dev
   Kit beside an 11 GB server peak, `conan-restart-2026-11-17.md` §4.5). A small, lightweight
   watcher waits for the Dev Kit to close and then relaunches Mosaic (user, 2026-11-18).
8. **Setting up a server, and changing its settings quickly and easily, are part of the loop.**
9. **Schedules are part of the loop.**
10. **High value: the deploy script's cook features in their own tab,** refined: mods detected
    automatically, choose one, edit its description, changelog and the rest in Mosaic's own
    editor, without opening half a dozen programs.
11. **Workshop mods are added as GPortal does it:** a search opens the Workshop, its mods shown by
    their pictures, and a mod is dragged by its picture onto the mod list. A Workshop link can
    also be pasted, or an id typed; either way Mosaic fills in the rest (name, picture) itself.
12. **Three ways to order the mod list,** with one result: drag a row; edit the small position
    number to the left of each row (typing 5 on the fourth mod moves it to fifth; the rows read
    1 2 3 5 4 until the change applies, then 1 to 5 in the new order); or press Enter, or save
    the list, to apply the numbers at once. `modlist.txt` is written as `conan-mods.md` §1 says:
    at once while Stopped, otherwise queued until the server restarts.
13. **The mod list is a list of cards:** each mod's 150×150 picture with its name beside it, as
    usual, and its position number to the left. A mod loaded directly from a `.pak` takes its
    Workshop id from the `modinfo.json` packed in it, and its picture from that Workshop item when
    it has one.
14. **Deployment moves off the Python script and into Mosaic.** Reading a mod's packed
    `modinfo.json` is needed for it anyway. This replaces `conan-lifecycle.md` §8's "Deploy(t).py
    stays the cook-and-push tool" (LOCKED): an amendment there.

### Decisions (user, 2026-11-18)

15. **Launching the Dev Kit (decision 7):** "exit Mosaic" includes a **verified stop** of the
    server, which runs while the Dev Kit loads; the two will likely finish about the same time.
    When the Dev Kit closes, **only the window reopens**; the server isn't started again. **The
    manager stays and is the watcher** (the Dev Kit's exit is a process fact it watches by handle,
    `conan-lifecycle.md` §8), so nothing new is spawned. The user asked for it to be renamed
    "Overwatch": its scope is open, below.
16. **Max players is a field** that updates the server's settings when saved, as in the PZ app
    (`pz-frozen` User Guide, Home → Essentials). Where the value goes (`ServerSettings.ini`'s own
    key, or `-MaxPlayers=` as Funcom's launcher passes it) is *verify*: whichever the server
    honours.
17. **Multihome:** the user won't use it, but others launching servers with Mosaic might: an
    optional network setting, `-MULTIHOME=` (and `-MULTIHOMEHTTP=`), as Funcom's launcher passes
    them (`conan-official-launcher-shutdown.md` finding 5). Not needed for Milestone A.
18. **No "use all available cores":** never used, and nothing shows it does better than Windows'
    own scheduling. Not built unless evidence shows a gain.
19. **The map is selectable,** for a map mod that replaces the game's map: Funcom's launcher
    passes the map path first (`/Game/Maps/ConanSandbox/ConanSandbox`, the DSL install's logged
    command lines, `conan-ports-2026-11-01.md` §2). How a map mod's path is found, and that the
    server boots it, is *verify* before it's built.
20. **No free-text command line.** Each switch is a named setting (16, 17, 19); `-log` stays
    refused (`CLAUDE.md` §9).
21. **RCON, as the PZ app does it:** Mosaic turns RCON on, and the user chooses the password, in
    the network settings beside the ports (`pz-frozen` User Guide, Home → Network & RCON: for
    Conan, the toggle and a password). Written to `Game.ini` only while Stopped. The console has
    free typing, history and a cheat sheet of Conan's standard commands; **no saved commands per
    mod.**
22. **The server panel shows all of it:** players online with their names, FPS, uptime, the
    server's memory and CPU, the mods that loaded and any that failed (also shown on the mod
    list's cards), the local connect address, and the public one (*recommended*: fetched only on
    a button press, as it asks an outside service).
23. **The mod list, as recommended:** the Workshop shown in a second window of Steam's own pages
    to drag from (no key); a mod added only once Steam confirms it, and nothing added when Steam
    can't be reached; edits made while the server runs wait for the user's Restart, shown as
    pending (an amendment to `conan-mods.md` §2's countdown for the window's own edits).
24. **Saves first:** the slot engine and the snapshot after every verified stop (6.1, 6.2) come
    before the mod work; the Saves screen (6.3) later.
25. **Pushes go through the running Steam client,** as the script does: SteamCMD's login logs the
    user's Steam client out, which is the reason it isn't used (user-reported). A short-lived
    helper process of Mosaic's own loads Steam's library, never the manager or the window.
26. **Every start and every restart checks for updates** (server build and Workshop mods). This
    reverses `conan-automation.md` §3's "not Funcom's update at every start" for the server
    build (LOCKED): an amendment there. Workshop mods are already downloaded at every start
    (`conan-mods.md` §4). A server update found then is applied before the server starts
    (decision 28).
27. **An emergency kill** (user, 2026-11-18): an active hacker duping or spawning items, identity
    unknown, means killing the server at once so it doesn't save their work, which a clean stop
    would. On hosted servers the user does it through Discord bots, faster than reaching the
    machine; on a machine the user controls, bots aren't used. So the window offers it on a
    running server, not only when Stalled or without a control window as Force is today (build
    plan 3.2, `conan-lifecycle.md`): an amendment there. Always the user's explicit decision,
    behind a confirm naming the process (`CLAUDE.md` §2); it ends Stopped, unverified, with its
    own reason.
    - **A kill may not undo what's done:** the world is SQLite in WAL mode, a kill leaves `-wal`
      behind (`conan-saves.md` finding 1), and SQLite applies its committed transactions when the
      world is next opened, so what the server had committed before the kill stays. When Conan
      commits is unknown. The reliable undo is a world from before the incident: Conan's rolling
      backups, made every 5 minutes and consistent (findings 2 and 3), or Mosaic's slots. So after
      an emergency kill the window offers a restore, listing those with their times; the
      restore follows the saves rules, so the hacked world is kept as a slot first, never lost.

28. **A server update found at a start or restart is applied before the server starts,** as
    Funcom's launcher does, after the snapshot every update takes first (`CLAUDE.md` §4): stop
    (verified, for a restart) → check → snapshot → update the server and the mods → start. An
    amendment to `conan-automation.md` §3.
29. **"Overwatch" is the manager's name, everywhere:** the name the window and the docs use, and
    the program's own. A rename slice of its own, before the next feature slices, so new code is
    written under the new name (`AGENTS.md`: naming happens during planning). The manager's
    service module, `overwatch.rs` (state and guards), takes a new name in that slice; the
    program's file name and the module's name are proposed at its opening.
30. **The RCON journal keeps each command, its outcome and the reply:** it's the server's
    management record, and what a server owner does with player data in it is the owner's
    responsibility, not Mosaic's to enforce. The RCON password is masked as always (`CLAUDE.md`
    §8); the journal stays in Mosaic's data folder and never goes into the repository.
31. **A position number past the end moves the mod to the bottom** (typing 99 in a list of 20).
    Not a number: refused where it's typed. (0 or less moves it to the top, by the same rule:
    *the engineer's default*, for the user to overrule.)
32. **Settings: every `.ini` that can be edited to a purpose,** with an editable raw view, as the
    PZ app does (`pz-frozen` User Guide, Settings → Raw files: pick a file, find in it, edit,
    save). Edits follow `conan-config.md`'s rules: written while Stopped, queued with their base
    while it runs, a conflict always asks. Phase 8 planned the raw view read-only: an amendment.
33. **Setting up a server is both:** a fresh install into a folder the user picks (11.1, with
    Mosaic's own SteamCMD), and copying one install's setup (its settings and mod list) into
    another. A copy never carries `serveruid.txt` (`CLAUDE.md` §9) or the world, unless a world is
    chosen separately, and the ports must differ (the start's preflight refuses a collision).
34. **Schedules are built whole in Milestone A,** so they aren't redesigned later: scheduled
    restarts with warnings (10.1, 10.2) and the update checks with a restart when an update is
    found (10.3).
35. **The client test is approved in principle** (decision 14's test install): on the DSL install,
    whether pointing the client's `modlist.txt` at the local build (`conan-mods.md` §6) ends the
    mismatch loop, or whether only a copy into its Workshop folder does. The run itself is
    approved at the time, as every live run is.

- **The Discord bots (settled, 2026-11-18):** they serve hosted servers, wherever they're
  pointed; on a machine the user controls they aren't used. Nothing in Milestone A takes
  commands from them; their need here is decision 27. They return with the remote providers.

### Open decisions

- ❓ **Two RCON clients at once:** the window's console beside a hosted server's bots. Whether
  Conan's RCON accepts several connections is *verify*, before the console is built.
- ❓ **The test install's mechanism** (decision 35): chosen from the DSL run's result. Mosaic
  doesn't write into other installs (`CLAUDE.md` §3) or the frozen app's, so the script's copy into
  every Workshop folder isn't reproduced as it is.

### Settled with the recommendation unless the user objects

- **Where a card's picture comes from (decision 13):** images only, from Steam's one image host,
  named exactly in the window's policy (*verify* the host from a real reply). A local mod shows
  its `modinfo.json` name and the picture of the Workshop item its `modinfo.json` names
  (`steamWorkshopFileIds.mainClient`), read from the Dev Kit's source folder or, for a `.pak`
  loaded directly, from the copy packed in it (plain JSON in every pak read,
  `docs/evidence/conan-mods.md`, update of 2026-11-17; finding it through the pak's index is
  *verify*). An unpublished mod shows a placeholder. A Workshop line keeps the id of its folder,
  which can differ from the packed one.
- **The RCON connection** belongs to the manager: the window sends commands through the pipe as
  Operator, so observers can't, and it works with the window closed. RCON stays out of every
  stop (`CLAUDE.md` §9).
- **The deploy tab (decisions 10 and 14)** reproduces the script
  (`docs/evidence/conan-deploy-script-2026-11-18.md`, read, never run): mods detected from each
  `UE4\Content\Mods\<Mod>\modinfo.json` (its `mainClient` id is the release item, the same ids as
  the script's table); the editor gate, by path (`conan-lifecycle.md` §8); the CookInfo sync and
  its rules; the three `RunUAT BuildMod` stages, each succeeding only on exit 0 and `BUILD
  SUCCESSFUL`; the output checks; the cook report; the release, development and new-development
  targets, with the development item's title, public visibility, `Enhanced` tag and banner; a
  required change note; the description and change note edited in Mosaic's own editor, with a
  live byte count against Steam's 8,000-byte limit, written back to `modinfo.json` by its own
  field only, after a backup. No clock ends a cook or an upload: both show their progress and
  run until they finish or the user cancels; a cancelled cook ends its build tree, an explicit
  decision (`CLAUDE.md` §2). The script's minimum pak size is an optional per-mod setting beside
  "newer than this cook's start". Never the frozen app's SteamCMD (`CLAUDE.md` §12). Every test of
  an upload against the real Workshop needs the user's approval at the time.

### Proposed order (for the build plan, once decided)

Milestone A becomes **the dev loop**, in this order:

1. The Overwatch rename (29).
2. Saves 6.1–6.2.
3. The emergency kill and its restore offer (27), on 6.1's restore.
4. The mod list in the window (9.1 with decisions 3, 11, 12, 13, 23 and 31; Local Copy/Direct
   from 9.3) and Workshop downloads at start (9.2), with the update check and apply at every
   start and restart (26, 28).
5. The server console and the server panel (22).
6. The RCON console (21, 30).
7. Settings: every editable `.ini`, the fields, the editable raw view and max players (Phase 8;
   16, 32).
8. Setting up a server: a fresh install and copying a setup (11.1, moved; 33).
9. Schedules, whole: restarts with warnings, the update checks, a restart on a found update
   (10.1–10.3; 34).
10. The Dev Kit launch (15), the cook guard and the build-identity panel (9.3).
11. The deploy tab (9.4, grown by decisions 10, 14 and 25), with the client test (35).

After it: the Hub (7), the rest of automation (10.4–10.6), the Saves screen (6.3), multihome and
the map setting (17, 19), the client launch (decision 6), then the installer, release and
cutover (11.2–11.4).

### The amendment package (approved by the user, 2026-11-18)

The decisions above that reverse or extend a LOCKED doc are written as dated amendments, each
at the end of its own doc. The user approved all of them on 2026-11-18, deciding the open points
marked Decided in each:

| # | Doc | Amendment | Decisions |
|---|---|---|---|
| 1 | `build-plan.md` | Milestone A is the dev loop; the order A1–A11 | all |
| 2 | `conan-mods.md` | the window's edits wait for Restart | 23 |
| 3 | `conan-automation.md` | an update check at every start and restart | 26, 28 |
| 4 | `conan-lifecycle.md` | deployment moves into Mosaic; the Dev Kit launch flow | 10, 14, 15, 25 |
| 5 | `conan-lifecycle.md` (and build plan 3.2) | the emergency kill | 27 |
| 6 | `conan-config.md` (and build plan 8.3) | the raw view is editable | 32 |
| — | `gui-plumbing.md` | companion: the raw view was locked read-only there | 32, 15 |

**Open points the amendments raise** (with a recommendation, in its doc): crash recovery's start
(3, item 7), decided when 10.4 opens.

**`TODO.md`'s line "Lock the new development-workflow contracts before implementation":**

| Its item | After this package |
|---|---|
| External-save import | **Open.** Decision 33 copies a setup without the world; importing a world from outside is still the ❓ in "Open decisions" at the top of this doc. |
| Cook diagnostics | **Partly settled.** Progress, stage results, the output checks and the cook report are settled with the deploy tab. The memory-pressure readings and the warning and error filter are still open. |
| Process suppression targets and recovery | **Settled for Mosaic's own processes** (decisions 7 and 15: the server is stopped and the window closed while the Dev Kit runs). Closing other programs for a cook is **dropped** (user, 2026-11-18), with the cook mode targets, force termination and restoration ❓s at the top of this doc. |
| Funcom-launcher coexistence | **Dropped** (user, 2026-11-18): no button for Funcom's launcher and no handoff. Milestone A replaces that launcher. |

The line stays in `TODO.md` for the two that remain: external-save import, and the cook's
memory-pressure readings and warning filter.

**`CLAUDE.md`:** no §11 regression case changes. §8 and §13 name Deploy(t) as an external tool,
which amendment 4 retires; the wording is the user's to change.

### The Server and Metrics panels, step A5 (user, 2026-11-19)

Decided on the evidence in `docs/evidence/conan-server-stats-2026-11-19.md`, refining decision 22:

1. **Two panels on Home** (user): **Server** for what the server is and how to reach it; **Metrics**
   for the live readings: players, FPS, memory and CPU.
2. **Metrics come from the server's own status report**, every 60 s, shown with its age; memory
   and CPU also from the Overwatch's own reading of the process, every look, each labelled by its
   source, since they don't measure the same thing. What each of the report's `Mem` and `CPU`
   fields means is *verify* against the Overwatch's reading on a live run before any label
   claims it.
3. **Player names from Steam's server query (A2S) on the query port,** *verify* on a live run;
   until it's proven the panel shows the count and says names aren't available yet. Rebuilding
   the list from the log's join and leave lines was declined: leaves aren't named.
4. **Server:** its name, map and max players as the startup report gives them (what the server
   is running); the local connect address; the public one fetched only on a button press; the
   join and admin passwords masked, each with an unhide and a copy (user: "someone somewhere will
   stream their information out"); the mods: how many, which mounted and which failed.
