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
