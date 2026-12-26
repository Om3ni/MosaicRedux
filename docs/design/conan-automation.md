# Conan manager — automation (LOCKED 2026-10-18)

Grounded in `docs/evidence/conan-automation.md`. Builds on the locked lifecycle, config, saves
and mods docs; where it touches them, it says so.

## 0. Where it runs

**All automation runs in the manager's event loop.** That covers schedules, countdowns,
checks, crash recovery and Discord. It keeps running with every window closed; the GUI only
shows it and edits its settings. The PZ app's scheduler was a 1-second tick inside the window,
so closing the window silently switched off restarts, checks and notifications. That bug
class goes away by construction (plan §8: "keeps supervising and running schedules with every
window closed").

**Rule 8 boundary:** slot times, warning offsets, the check interval, the minimum uptime and
Discord's post cadence are **policy clocks you set**. They decide *when to ask* for a restart,
or how often to post. None of them judges a process's state, and none of them triggers a
kill. Every stop they lead to is the process-driven stop from the lifecycle doc.

## 1. One restart engine

Every automatic or warned restart goes through **one path**:

> **arm → countdown with warnings → stop (verified) → apply pending changes → start**

| Trigger | Source |
|---|---|
| A scheduled slot | §2 |
| A pending change: `modlist.txt` edited, queued GUI edits (config or mods), a found Workshop or server update | mods §2 (locked), config (locked), §3 |
| The server's own `RequiresRestart.txt` | §1.1 |
| **Restart with warnings** (manual; the vendor's "delayed restart") | GUI / CLI |
| **Restart now** (manual, no countdown) | GUI / CLI; skips straight to the stop |

Rules:
- **One countdown at a time.** A second trigger during a countdown **joins it**: its reason is
  added and the timer is neither reset nor extended.
- **Arms only in Running.** A change found while Stopped is applied by the next Start, so
  there's nothing to count down.
- **Early shutdown:** if the query port reports zero players, the rest of the countdown is
  skipped (locked, lifecycle §5). *Verify:* Conan's A2S player count is accurate.
- **Warnings** go out via RCON `broadcast` when RCON is on, plus Discord. If RCON is off, the
  GUI says so at arm time ("players won't be warned in-game: RCON is off") instead of
  pretending.
- **Abort** cancels this countdown and broadcasts "Restart aborted". **Pending changes stay
  pending.** They apply at the next stop of any kind and **don't re-arm until something new
  arrives**. That's the PZ app's staged-config rule. Without it, the next update check would
  find the same update and re-arm every interval, making Abort useless.
- **At zero:** stop (verified) → apply → start. A stop that ends unverified halts the restart
  and reports (locked, lifecycle §5). The saves doc's automatic snapshots happen inside this
  path (after the verified stop; before an update).

### 1.1 The server's own restart request

The server binary can write `RequiresRestart.txt`, and Funcom's launcher watches for it. Its
trigger is unknown and has never been observed here. The manager watches for the file while
Running and treats it as a pending change: a countdown, with the file's content as the reason.

## 2. Scheduled restarts

- **The PZ model:** slots = `HH:MM` local time + weekdays, edited in 5/2 or per-day mode. The
  vendor's "base time + N per day" becomes a quick-fill that generates slots ("every 6 h from
  06:00").
- **Warnings:** the PZ list, `{at_secs, message}` with `{t}`. Default 5m / 2m / 1m / 30s / 10s,
  "Server restarting in {t}." The lead = the largest offset (as locked in mods §2).
- **Minimum uptime (decided):** a scheduled slot is skipped if the server process was
  **created** less than the minimum ago (a process fact). It replaces PZ's "within N min of
  the last mod restart" and covers every recent start: a mod restart, crash recovery, a
  manual start, a reboot.
  - Default **2 h**; 0 = never skip.
  - A skip is journaled and shown: "Skipped 06:00: server up 41 min (minimum 2 h)".
- **Missed slots** (the PC was asleep): fire if ≤ 15 min late; otherwise report "missed".
  That's the PZ rule. The manager isn't throttled like a minimised window, but sleep still
  pauses it.
- **Clock changes:** a slot inside a skipped hour (spring forward) fires at the first valid
  minute after it; a repeated hour (fall back) fires once.

## 3. Update checks (completes mods §4)

- **Timer (decided):** **Off** (a "Check now" button only) or **every N minutes**, default
  **30**, minimum 5.
- Runs **only while Running.** While stopped, the next Start downloads anyway (mods §4).
- **Never downloads** (locked, mods §4). A found update becomes a pending change → §1.
- **Server (game) updates, app 443030: handled like Workshop updates (decided).**
  1. The check reads the latest public build id without downloading (*verify:* SteamCMD
     `+app_info_print 443030`) and compares it with the installed `appmanifest_443030.acf`.
  2. A newer build → countdown → stop (verified) → before-update snapshot (locked, saves) →
     update (Updating) → start.
  - Why: once Funcom patches, Steam updates your client automatically. A server left behind
    rejects that client, your dev loop included.
  - Not Funcom's "update at every start": that lets a patch arrive unannounced, mixed in with
    a mod restart.
- A check failure (offline, Steam busy) is skipped and retried next interval. It's reported to
  Discord only if you've chosen that event (§5).

## 4. Crash recovery

### 4.1 What counts as a crash (decided; amends lifecycle §2)

An exit the manager didn't request is classified from process and file facts:

| Class | Facts | Action |
|---|---|---|
| **Crashed** | no `Log file closed`, or a non-zero exit code, or a fresh crash dump under `Saved\Crashes\` | recovery (§4.2) |
| **Stopped outside Mosaic** | the full clean exit sequence (`Log file closed`, exit code 0, no `-wal`) | **not restarted.** Shown and journaled. It gets the after-stop snapshot, because it passed verification. |

- **Evidence:** on 2026-10-18 the server exited cleanly at 13:44:02 with no launcher involved
  (`RequestExit(0)`, then `Log file closed`).
- Windows ending the session closes the server cleanly, so it lands in the second class. The
  manager also suppresses recovery while Windows is shutting down.

### 4.2 Recovery

- **Auto-restart a crash, at most 5 consecutive times, then LOCK OUT.** Carried over from the
  2026-07-17 decision. The lockout shows "needs a human" in the GUI (with **Reset & start**)
  and goes out as a Discord event.
- **Before each auto-restart, capture the crashed world as an unverified slot** (the saves
  manifest's `verified: false`; it joins the after-stop rotation, keep 20). A crash loop can
  then never roll the world forward over the last evidence.
- **The start preflight still runs** (locked, lifecycle §3). If the `-wal` integrity check
  fails, there's no auto-restart: it locks out immediately. Booting a damaged world five
  times only makes it worse.
- **A policy force-kill** (the opt-in "stalled + not answering", lifecycle §4) counts as a
  crash, so it's recovered and counted the same way.
- **On by default,** per instance, with a toggle.
- **The count resets on a clean cycle (decided):** a verified stop (scheduled restarts count)
  or a human pressing Start.
  - It replaces the 2026-07-17 "~2 min of healthy uptime", a clock judging health.
  - Reaching Ready does **not** reset it. Otherwise a server that crashes 10 minutes into
    every boot would loop forever.
  - With daily scheduled restarts, the count effectively resets daily.

## 5. Discord: hooks you configure in a settings menu (decided)

**You choose what each hook gets.** That covers which events notify, and which logs stream
live. This supersedes the 2026-07-18 hooks spec's "curated streams, no per-event toggles"
rule (today's decisions win).

### 5.1 A hook

| Field | What it is |
|---|---|
| **Label** | your name for it ("players", "admin") |
| **URL** | the webhook. Write-only in the GUI: shown masked, never sent back to clients |
| **Events** | a checklist of manager events (§5.2) |
| **Logs** | zero or more logs to stream live (§5.3), each with an optional "only lines containing …" filter |
| **Test** | sends a test message to this hook only |

- Add as many hooks as you like. A hook with nothing chosen is kept but inert.
- **Presets** fill a new hook's checkboxes in one click. They're only a starting point and
  you can change anything afterwards:
  - **Players:** online, offline, restarting, warnings, updates found
  - **Admin:** every event, plus the admin command log
- Config is per manager (per install). The Hub never names a game, so it holds no hooks.

### 5.2 Events

Starting · Online (with the connect address) · Offline · Stopping · Restarting · Restart
warning · Restart aborted · Restart skipped (minimum uptime) · Update found (mods or server) ·
Update check ran (heartbeat) · Update check failed · Crashed (with the log tail) · Start failed
(with the cause) · Stalled · Crash recovery locked out · Stopped unverified · Stopped outside
Mosaic.

Each is a fixed embed in Mosaic's wording (the PZ app's `discord.rs` shape). Editable wording
can come later if you want it.

### 5.3 Live log streams

- **The logs on offer are the ones the manager knows,** picked from a list:
  - **Server log** (`ConanSandbox.log`)
  - **Admin command log** (`ServerCommandLog.log`): every admin command, flying/ghost, and
    non-admin attempts, each marked admin or not
  - **Mosaic journal:** the automation decisions (§6)
  - **SteamCMD output** (updates)

  Never an arbitrary file path. A settings field that could stream any file to Discord would
  be a way to leak files.
- **Follow, never replay:** a stream starts at the end of the log when the manager attaches.
  At each boot it follows the new file from its start. History is never re-posted.
- **Discord's limits shape it:** a webhook accepts ~5 posts per 2 s and a channel ~30 per
  minute, at 2000 characters per message.
  - New lines are batched into one code-block post per hook every few seconds.
  - A burst that doesn't fit is clipped with a marker: "… 1,240 lines skipped; full log on
    disk".
  - A rate-limit reply (`429`) is honoured. Event posts go ahead of log batches.
  - The server log is a firehose: ~2,000 lines at boot and ~1,300 during shutdown teardown.
    Streamed unfiltered it will be clipped. The per-log filter is the way to make it useful,
    e.g. only `LogNet` lines.
- **Secrets are scrubbed:** the instance's `ServerPassword`, `AdminPassword` and
  `RconPassword` values are removed from every outbound line and embed, whatever the source.
  A player typing an admin password into a command would otherwise put it in the admin log,
  and from there in Discord.

### 5.4 Placement

The Discord code lives in `games/conan/manager` until the PZ manager becomes its second
consumer; then it moves to `core/` (plan §4).

## 6. The journal

Every automation decision is journaled with its reason: armed, joined, warned, skipped (and
why), aborted (by whom), fired, missed, crashed, recovered, locked out. It answers "why did my
server restart at 3 am?" The format is append-only JSON lines in the manager's data folder,
rotated. The GUI's history view (topic 6) reads it, and Discord can stream it (§5.3).

## 7. Not carried over

- The vendor's .bat hooks before and after backups. Say if you want them.
- The vendor's web status page. The manager's API covers remote control later (topic 6).
- Restarts as "N per day": a quick-fill for slots only (§2).

## Decisions (user, 2026-10-18)

1. **Minimum uptime,** from the server process's creation time, replaces PZ's skip window.
   Default 2 h.
2. **Update-check timer:** Off, or every N minutes (default 30, minimum 5).
3. **Server updates** are handled like Workshop updates: countdown → snapshot → update →
   start.
4. **"Failed" splits** into **Crashed** (recovered) and **Stopped outside Mosaic** (never
   restarted). Amends lifecycle §2.
5. **The crash count resets on a clean cycle** (a verified stop, or a human Start), never on
   uptime. Cap 5, then lockout.
6. **Discord hooks are configured in a settings menu:** per hook, choose the events and the
   logs to stream live. This supersedes the 2026-07-18 "curated streams, no per-event
   toggles".

## Amendment — startup checks requested, 2026-10-25

**Confirmed triggers: manager startup and Conan GUI open.** These request the
manager-owned update check for the selected install, including while Stopped;
this extends §3's Running-only scheduled checks. Scheduled checks remain available
for long-running headless operation. Concurrent requests join an in-progress check
rather than start competing SteamCMD metadata jobs; failure is reported as a failed
check, never "up to date". A GUI connection alone cannot download or write game files.

Existing found-update policy remains: while Running, join/arm the one warned restart
engine, respecting Abort suppression; while Stopped, leave the update pending for
the next authorized Start/update. A startup check does not start a stopped server.
The stopped-only and snapshot-before-update rules remain. This covers Workshop and
server-build checks, not a Mosaic application self-updater. Update execution still
needs the explicit build slice proposed under R4.

## Amendment — user decision, 2026-10-25 (recovery contract D11)

§4.1's Crashed row named "a fresh crash dump under `Saved\Crashes\`" as a fact. That folder has
never been observed on the development install, even after an unclean exit
(`docs/evidence/conan-run-identity.md` finding 6), so no classification may depend on it.
**Crashed is decided from facts the manager observes itself:** no `Log file closed` after
this run's recorded log offset, or a non-zero exit code when the manager held the handle.
At classification the manager writes its own crash record (`conan-recovery.md` §4.10):
`crash.json`, the run's log tail and the trailing vitals, in the install's data directory.
That record is what the "Crashed (with the log tail)" Discord event and the GUI read. A
vendor or Windows dump, if one ever exists, is an attachment to that record, never its basis.
The user declined having Windows produce dumps (D10).

## Amendment — user approval, 2026-11-18: an update check at every start and restart

Source: `conan-dev-workflow.md`, update of 2026-11-17, decisions 26 and 28. Approved by the user
on 2026-11-18, with the points marked Decided. ❓ marks a point still open, with a recommendation.

1. **§3's "Not Funcom's update at every start" is reversed.** Every Start and every Restart,
   however it was asked for (the window, the CLI, a schedule, a countdown), checks the server
   build and the Workshop mods before the server is spawned, and applies what it finds then.
2. **The order.** Start: preflight → check → [snapshot → update] → spawn. Restart: stop
   (verified) → check → [snapshot → update] → start. The bracketed stages run only when the
   check found something. The snapshot is the before-update slot the saves doc already
   requires; if it can't be made, the update doesn't start (`CLAUDE.md` §4).
3. **What it costs, said plainly.** The reason §3 gave still holds as a cost: a Funcom patch
   now arrives with whatever restart comes next, a mod restart included. It stays visible: the
   Updating state, a journal entry naming the old and new build ids, and the before-update
   slot. Every Restart in the dev loop also waits for the check; how long the build check
   takes is measured when step A4 is built.
4. **The check fails** (Steam unreachable). **Decided (user, 2026-11-18): the start goes ahead on the
   installed build and mods,** with "update check failed" shown and journaled, never "up to
   date". Otherwise a Steam outage keeps a server down through a 3 am scheduled restart.
   Alternative: refuse the start until a check succeeds.
5. **The snapshot fails.** The update doesn't start; that isn't in question. **Decided (user,
   2026-11-18): the
   server still starts on the installed build,** with the update left pending and the failure
   reported: the snapshot protects the update, and starting the old build destroys nothing.
   Alternative: halt and leave the server stopped.
6. **The update fails.** Never reported as a start that worked. The recovery contract's rule
   stands (`conan-recovery.md` §4.6): a partial download is "not the proven build", Retry is
   offered, and a start is allowed only if the install still verifies as some complete build,
   with the build that's running named.
7. ❓ **Crash recovery's own start** (10.4, after Milestone A). "Every start" could be read to
   include it. **Recommend: it checks but doesn't apply:** a crash loop shouldn't change builds
   under the evidence. The update stays pending and arms the countdown once the server runs.
   Decided when 10.4 opens; recorded here so it isn't read either way in silence.
8. **Unchanged:** the check never downloads (mods §4). A check on the timer while the server
   runs still makes a pending change and arms the countdown (§1), with Abort's suppression. One
   SteamCMD per install. The 2026-10-25 startup amendment's checks at manager startup and
   window open stand; an update they find while Stopped is applied by the next Start, by this
   rule.
9. **R4 is placed.** The update executor that had no slice is built in step A4 with 9.2
   (`build-plan.md`, amendment of the same date). Its proofs are R4's: a failed snapshot
   prevents the update; a failed update can't report success; a manager lost in any stage
   follows `conan-recovery.md` §4.6. Reading the public build id without downloading
   (`+app_info_print 443030`) is still *verify*; if it can't be done, that comes back to the
   user before anything is built on it.
10. **§1's trigger table,** "queued GUI edits (config or mods)": the window's mod edits leave it
    (`conan-mods.md`, amendment of the same date, item 1), and so do its settings and ini edits
    (item 5 there; user, 2026-11-18). Both stay pending until the next stop.

`CLAUDE.md` §11 case 8 is unchanged: an update still snapshots first, and doesn't start if the
snapshot fails.

## Amendment — user decisions, 2026-11-18, later: the manager is the Overwatch (step A1)

What this doc calls "the manager" is the Overwatch. Its Conan program is `DLO.exe` (it was
`mosaic-conan.exe`), its crate `conan-dlo`, and the module `overwatch.rs` is `watchkeeper.rs`.
The wire's `manager_*` names are `overwatch_*`, at protocol version 2. The mutex and pipe names,
the data folder and every record on disk are unchanged. The text above keeps the old names as
history. Details: `conan-lifecycle.md`, amendment of the same date.

## Amendment — user decisions, 2026-11-19: step A4.2 opening, SteamCMD, the update check and apply

Drafted by the engineer and accepted whole by the user ("All those recommendations are the shape that I
would choose"); each item is marked Decided. What's already decided and isn't reopened: one SteamCMD per install in its
data folder (`conan-mods.md`, A4 opening, item 2); the check and apply at every start and restart,
in the order and with the failure rules of the amendment of 2026-11-18 above; the check never
downloads; Workshop lines downloaded with `validate` at every start (`conan-mods.md` §4); SteamCMD
spawned detached and found again by its path after an Overwatch restart, never run twice for an
install (`conan-recovery.md` §4.6). Evidence: `../evidence/conan-branches-2026-11-19.md`
(provisional), `../evidence/conan-mods.md` finding 4 (Funcom's command line).

**Blocked until the user is back:** the first run of Mosaic's own SteamCMD, to confirm
`+app_info_print 443030` and its output format. Nothing that parses it is built before that.

1. Decided: **The branch is a per-install setting, `public` (Enhanced, the default) or
   `conan-exiles-legacy` (Legacy, UE4),** kept in `settings.json`, passed as `-beta <branch>`,
   and shown beside the build. A branch not in the app's info is refused, never guessed.
   Whether `-beta default` (Funcom's) means `public` is *verify*.
2. Decided: **The server check:** the chosen branch's `buildid` from `+app_info_update 1
   +app_info_print 443030` against the install's `appmanifest_443030.acf` `buildid`. Newer = an
   update.
3. Decided: **The Workshop check:** Steam's keyless `GetPublishedFileDetails` `time_updated` against
   `appworkshop_440900.acf`, as `conan-mods.md` §4 decided; **a Workshop line whose files are
   missing counts as found.**
4. Decided: **Getting SteamCMD the first time is automatic when it's first needed:** fetched from
   Valve's URL into the install's data folder, unpacked, and kept only when `steamcmd.exe`'s
   signature is valid and its signer is Valve; otherwise refused and reported. Journaled with its
   size and hash. SteamCMD updates itself from Valve at each run, which is part of using it.
   The alternative is a "Set up SteamCMD" button the user presses once per install.
5. Decided: **The Server card shows the build:** "Build 26672347 · Enhanced", then "up to date",
   "update found: 26xxxxxx", "check failed (when)" or "never checked". While Updating, the
   status shows SteamCMD's progress lines.
6. Decided: **The order inside a start's update stage:** the server build first, then every Workshop
   line, in one SteamCMD run, as Funcom's command line does; success needs SteamCMD's exit 0
   **and** the manifests showing what was asked (§4.6's verify stage).

## Amendment — user decisions, 2026-11-20: step A4.2b, how the check runs

Recommended by the engineer while building A4.2b; decided by the user.

1. **HTTPS and zip use Windows' own pieces, no new libraries** (user: "ok"): WinHTTP for HTTPS
   (Valve's SteamCMD download, Steam's Workshop answer), and Windows' own `tar.exe` (System32),
   run with fixed arguments, to unpack SteamCMD's zip. `windows-sys` gains feature flags only.
2. **A check that doesn't answer is tried three times** (user: "2 minutes, restart process, 5
   minutes, restart process, 7 minutes, fail"): SteamCMD's app-info read is given 2 minutes,
   then ended and tried again with 5, then ended and tried again with 7; after that the check
   counts as failed, and a start goes ahead on the installed build (amendment of 2026-11-18,
   item 4). At most 14 minutes. Each try is journaled and shown ("checking for updates, try 2
   of 3"). **This is a clock that ends a process, approved for this one case:** the check only
   reads app info and writes nothing to the install. It never applies to a SteamCMD that's
   downloading an update (`conan-recovery.md` §4.6), and never to a server (`CLAUDE.md` §2).
3. **One SteamCMD at a time per install** (user: "good"): a check asked for while another check
   or an update is running joins the one already running; a second SteamCMD is never started.

## Amendment — user decisions, 2026-11-20: step A4.2c's contract, applying updates at start and restart

Drafted by the engineer; accepted whole by the user ("Yes to all"). Each item is marked Decided.
Already decided and not reopened: the order Start:
preflight → check → [snapshot → update] → spawn and Restart: stop (verified) → check →
[snapshot → update] → start; a failed check or a failed snapshot lets the start go ahead on the
installed build; a failed update is never a start that worked (amendment of 2026-11-18, items
2–6); Workshop lines downloaded with `validate` at every start (`conan-mods.md` §4); SteamCMD
spawned detached, found again by its path after an Overwatch restart, state **Updating**, never
run twice (`conan-recovery.md` §4.6, test 8); D6 (an interrupted start resumes on its own only
when automation asked for it); the check's 2/5/7-minute tries (amendment of 2026-11-20).

**The stages.** A start's record gains three stages before `spawning`, each written before its
side effect, as §4.1's are:

| Stage | Side effect | If the Overwatch was lost here |
|---|---|---|
| `checking` | SteamCMD's app info (leashed, 2/5/7 min); Steam's Workshop answer | re-run: it changes nothing |
| `snapshotting` | the before-update slot (saves §3) | re-run (§4.4) |
| `updating` | SteamCMD, detached, identity (PID, path, creation time) on record before it runs | found by identity: **Updating** until it exits, then `verifying` |
| `verifying` | none: the manifests read | re-run |

Then `spawning` and the rest, unchanged.

1. Decided: **What one SteamCMD run does** (as Funcom's command line does, `conan-mods.md` finding 4):
   `+force_install_dir <install> +login anonymous +app_update 443030 -beta <branch> validate`
   only when the server check found a newer build, then `+workshop_download_item 440900 <id>
   validate` for every Workshop line in `modlist.txt`, then `+quit`.
2. Decided: **When the snapshot is taken:** only when the check found something (a newer server build,
   or a Workshop item whose content differs or is missing). The every-start Workshop `validate`
   with nothing found is a repair of files, not an update, and takes no slot;
   otherwise every start would make a before-update slot.
3. Decided: **The Workshop check:** Steam's `GetPublishedFileDetails` answer for every Workshop line,
   compared by content id (`hcontent_file` against the install's `manifest`,
   `conan-branches-2026-11-19.md` §3). An item Steam says doesn't exist (`result` 9) is a warning
   on its line, never a refusal.
4. Decided: **Verifying:** the server is the build asked for (`buildid`) with `StateFlags` 4, and each
   Workshop line's item has the content id Steam named. **SteamCMD's exit code alone is never
   taken as success.** A mismatch fails the start (`update_failed`, with what didn't match); the
   next Start checks again. A Start is still allowed while `StateFlags` reads 4 (some complete
   build, §4.6); what other values mean is *verify*, and any other value refuses a start until an
   update completes.
5. Decided: **Progress while Updating:** read from SteamCMD's own log files in its folder
   (`content_log.txt`, `workshop_log.txt`), since a detached SteamCMD has no pipe to read.
   Which lines say what is *verify* on the first live run.
6. Decided: **Lost while Updating, then SteamCMD exits:** verified as above. A manual start or restart
   then stops at Stopped with Start offered (D6); one a schedule asked for goes on to spawn. A
   SteamCMD still running when the Overwatch comes back is watched, never started again.
  
7. Decided: **Proofs:** with a stand-in SteamCMD (an Overwatch test, outside cargo's job): a found update
   snapshots, runs, verifies and spawns; a failed snapshot skips the update and starts; a
   mismatch fails the start; an Overwatch killed while Updating finds the same SteamCMD and never
   a second. Live, on the DSL install with approval: a start with nothing found (validate only),
   then a branch switch to Legacy and back, which is a real download of a whole build (the
   installed one is 4.6 GB on disk) and so asked for separately.

## Amendment — user decisions, 2026-12-25: step A9 opening, the Scheduled actions box (LOCKED)

Decided (user, 2026-12-25: "All 3 as recommended."): A, B and C below as recommended. For step A9 (`build-plan.md`: 10.1 to 10.3). The user's direction (2026-12-25): "Look at
how we handle scheduling on project zomboids launcher in Mosaic, and let's mirror that flow." The
frozen app's flow, read from `pz-frozen` (`src/lib/schedule.svelte.ts`,
`src/lib/components/ScheduledActions.svelte`, `src-tauri/src/config.rs`), is mirrored below, with
one change of place: the frozen app ran it on a 1-second tick inside the window, and here the
Overwatch runs it with every window closed (§0). Where the frozen flow and a decision already
locked here differed, the user chose as A, B and C say.

**The box,** under Quick actions on Home, which then takes the title "Quick and Scheduled Actions"
(`ui-spec.md`, amendment of 2026-11-23, item 4), in the frozen box's order:

1. **Scheduled restarts:** a switch, the schedule's summary beside it ("Mon–Fri 04:00 · Sat–Sun
   06:00", or "off"), and **Edit times & warnings**, which opens:
   - **Weekday / Weekend** or **Every day**; two times a day, 24-hour, server-local; one left blank
     is skipped. Kept as slots, one per time with its weekdays.
   - **Warnings,** each a time before the restart (m:ss) and a message, `{t}` the time left;
     removed with ✕, added with **+ Add warning**. The largest is the lead. Default the frozen
     app's: 5:00, 2:00, 1:00, 0:30, 0:10, each "Server restarting in {t}.".
2. **Auto-check mods:** a switch, **every N min** (default 30, at least 5) and **restart on
   change** (default on). The check is the A4 check (server build and Workshop), never a download,
   only while Running.
3. **Skip a scheduled restart within N min** (default 120, 0 never). See A.
4. **Save automation,** lit only when something changed. Nothing applies before it.

**The flow,** as the frozen tick ran it:

- **A slot arms** when it comes within the lead, the server is Running and nothing else is under
  way. The countdown shows beside the state pill as m:ss, with **Abort**.
- **Each warning goes out once** as the countdown passes it, by RCON broadcast; one already past
  when the countdown arms isn't sent. With RCON off the box says players won't be warned in-game;
  the restart still saves by `WM_CLOSE` (`CLAUDE.md` §4).
- **At zero:** the restart path (§1, and the amendment of 2026-11-18: stop verified, check, update
  if found, start).
- **Abort** broadcasts "Restart aborted — carry on!" and that slot doesn't arm again; the next
  day's does.
- **The server stops mid-countdown:** the countdown is cancelled and said so, and the slot isn't
  spent: it arms again if the server is back before it.
- **A slot passed while the Overwatch couldn't act** (the PC asleep): fired if at most 15 min late,
  otherwise reported as missed.
- **An update found by the check,** with restart on change, arms the countdown at the lead. One
  countdown at a time; a second reason joins it (§1).
- **Daylight saving:** §2's rule.

**Where the frozen flow and this doc differ:**

- **A. The skip. Decided: this doc's rule.** Frozen: a slot is skipped if it falls within N min after a mod or config
  restart. Here (§2, decided): a slot is skipped if the server process was created less than N min
  ago, which also covers a manual start, a crash recovery and a reboot. Shown in the frozen box's field,
  worded "skip a scheduled restart if the server has been up
  less than N min".
- **B. An edit saved while the server runs. Decided: it waits for the next stop.** Frozen: it arms the countdown, once per saved set,
  and Abort leaves it waiting for the next stop. Here (amendment of 2026-11-18, item 10, the
  user's): settings and mod-list edits never arm a restart; they wait for the next stop. An edit doesn't restart a live server by itself. Mirroring the frozen app would
  mean every saved setting starts a 5-minute countdown.
- **C. Ending early with nobody on. Decided: kept.** The frozen app always counted down in full. Here (§1,
  locked): the rest of the countdown is skipped when the server reports no players (A2S_PLAYER,
  `roll_call.rs`; *verify* the count). Nobody is warned for nothing.
- **Out of A9,** as in the frozen box's other sections: Discord (10.6) and dev sync.
- *Verify* on a real server, approval each time: a slot that fires and restarts cleanly, its
  warnings in game chat, an Abort, a skip, and a countdown cancelled by a stop.
- **Built to move to PZ** (the user, 2026-12-25: "most of this is generalized to Mosaic, not the
  game"). Under `CLAUDE.md` §5 the PZ Overwatch isn't a consumer yet, so the schedule stays in
  `games/conan`, but its rules (the slots' next time, missed slots, daylight saving, the skip, the
  countdown and its warnings) are written with no Conan knowledge and no dependencies, as the
  save-slot engine was, so that promoting them to `core/` is a file move when PZ's Overwatch is
  built. The Conan parts (RCON broadcast, the player count, the restart path) stay beside the
  watchkeeper and reach the rules only through plain data.
