# Conan manager — mods and the dev loop (LOCKED 2026-10-18)

Grounded in `docs/evidence/conan-mods.md`. Locked rules that apply: **mod files change only in
Stopped**; "apply new build" = stop (verified) → update → start; the Dev Kit is launched from
the GUI; Deploy(t) stays the cook/push tool (GUI external tool + `mosaic-conan apply-build`).

## 1. The mod list: `modlist.txt` is the truth (decided)

- The manager parses `ConanSandbox\Mods\modlist.txt` and keeps no second list. Each line is:
  - **Workshop:** a path under `…\workshop\content\440900\<id>\`. The id is read from the path.
  - **Local:** any other path (§3).
- **Order = load order** (assumed; the server reads the file top to bottom).
- **Edits made in the GUI** (add, remove, reorder, switch mode) are queued while running and
  applied in Stopped. A conflicting hand edit is shown, never silently resolved.
- The old Mosaic overwrote this file at every start with no read-back (audit §3). That stops.

## 2. A detected change means a restart countdown (decided: the PZ app's logic)

- **What counts as a change:**
  - `modlist.txt` edited outside Mosaic. The manager checks this one file for changes while
    the server runs; the server itself only reads it at boot.
  - Queued mod edits from the GUI.
  - A Workshop update found by the update check (§4).
- **What happens:**
  1. The GUI warns **"Server restarting in 5:00"** (the lead = the largest player warning;
     default 300 s, from the PZ app's `default_warnings(300)`).
  2. Players are warned at 5 min, 2 min, 1 min, 30 s and 10 s ("Server restarting in {t}.")
     via RCON `broadcast` when RCON is available. That's an optional transport; the
     countdown doesn't depend on it.
  3. Discord is notified (the automation topic).
  4. The status shows `RESTART m:ss` with **Abort**, as in the PZ app.
  5. At zero: **stop (verified) → apply** the mod changes (Workshop downloads, Local copies,
     modlist edits) **→ start**. It's the same path as "apply new build".
- **Rule-8 note:** the countdown is a **player-facing grace period**, a policy you set. It is
  not a lifecycle trigger. The stop it leads to is still driven entirely by process facts,
  and nothing is killed on a clock.
- PZ's "intelligent skip" (a scheduled restart shortly after a mod restart is skipped) lives
  in the automation topic (5).

## 3. Local mods: dual citizenship (decided)

Each Local entry has a **mode**, chosen per mod:

| Mode | `modlist.txt` points at | Behaviour |
|---|---|---|
| **Copy** (default) | a copy in the game's own **`ConanSandbox\Mods\`** folder | At each start (Stopped) the manager copies the current cook output in and records its sha1. The build is pinned per session, and a cook can rewrite its output at any time without racing the server's boot extraction. |
| **Direct** | the cook output itself (`<DevKitRoot>\UE4\Saved\Mods\<Mod>\Output\<Mod>.pak`) | What Funcom's launcher does: zero copying, always the newest cook at boot. The GUI notes the one remaining race (a cook finishing *during* boot extraction). The running build's sha1 is still recorded at start. |

"Apply new build" for a Local mod = stop (verified) → (Copy mode: copy the latest cook) →
start. With Deploy(t): cook-only → apply-build. No push is needed for server-side testing.

## 4. Workshop mods

- **Downloaded only while stopped,** as Funcom's launcher does it: at Start and in "apply new
  build", SteamCMD runs `+workshop_download_item 440900 <id> validate` for every Workshop
  line before launch.
- **The update check runs manually, or on a schedule you choose** (decided). Its timer
  options live in the scheduling/automation topic (5).
- **The check never downloads.** It compares Steam's published `time_updated` (the keyless
  `GetPublishedFileDetails` Web API) against the installed copy recorded in
  `appworkshop_440900.acf`. A found update triggers §2.
- Why not SteamCMD `validate` for the check: it downloads as a side effect, which is how the
  old Mosaic's 16:12 swap happened.

## 5. Build identity panel (decided: yes)

For each mod you develop, three builds side by side, each with time and sha1:

1. **Latest cook:** `<DevKitRoot>\UE4\Saved\Mods\<Mod>\Output\<Mod>.pak`
2. **Server is running:** the sha1 recorded at the last start (the Copy-mode copy, or the
   Direct-mode file)
3. **Client has:** the Steam client's Workshop copy, or the local build when the client
   toggle (§6) is on

Mismatches are flagged, e.g. "client is behind the server: push, or wait for Steam". It's a
live view, not stored in save slots.

## 6. Client side: a toggle (decided)

**"Point my game client at the local build":** a per-user boolean, **off by default**.
- **Off:** the client keeps loading its Workshop subscription copy. You sync it by pushing.
- **On:** the manager points the client's `modlist.txt` at the same local build the server
  runs. It writes only while the client is closed, a process fact, and keeps the client's
  original line so turning it off restores it exactly.

## 7. Dev Kit compatibility

At boot, the manager reads the server's `SetCompatibleDevkitVersions` line and every
`LogModManager` mount line. A mod that fails to mount is reported with its log line, never
discovered later as missing content.

## Decisions (user, 2026-10-18)

1. **`modlist.txt` is the truth.** A detected change (external edit, queued GUI edits, or a
   found Workshop update) gives a **5-minute warned restart countdown with Abort**, the PZ
   app's logic.
2. **Local mods have two modes:** Copy into `ConanSandbox\Mods\` (default), or Direct to the
   cook output. Chosen per mod.
3. **The build-identity panel:** yes.
4. **Client:** a user toggle to point it at the local build (off by default).
5. **The Workshop update check:** manual, or on a user-chosen schedule (topic 5).

## Amendment — user approval, 2026-11-18: the window's edits wait for Restart

Source: `conan-dev-workflow.md`, update of 2026-11-17, decision 23. Approved by the user on 2026-11-18, with the points
marked Decided. ❓ marks a point still open, with a recommendation.

1. **An edit made in the window no longer starts a countdown.** §2's "queued mod edits from the
   GUI" leaves the list of changes that do. An edit made while the server runs (add, remove,
   reorder, switch mode) is queued as §1 says and shown as pending, on the mod list and beside
   the status: "applies at the next restart". No countdown, no warnings, no Discord post.
   Decision 1 above is amended to match.
2. **When it applies:** at the next stop of any kind, as §1 already says: the user's own
   Restart or Stop, a scheduled restart, or a countdown something else started. While Stopped,
   an edit is written at once.
3. **What still starts the countdown:** `modlist.txt` edited outside Mosaic, and a Workshop
   update found by a check while the server runs. Both unchanged.
4. **Why:** the list is edited in bursts (several mods added, then reordered). A countdown
   armed by the first edit would restart the server before the list was finished, and the
   person editing is the person who knows when it is.
5. **Settings edits made in the window.** `conan-automation.md` §1 arms the countdown for
   "queued GUI edits (config or mods)"; decision 23 names only the mod list. **Decided (user,
   2026-11-18): the same rule for settings and ini edits, the raw view's included:** pending until
   the next stop, no countdown. `conan-config.md` §3
   already words it that way ("pending, applies at next stop"), and an editable raw view
   (decision 32) that started a five-minute countdown on every save would be a trap.
   The alternative was for settings edits to keep the countdown. `conan-automation.md` §1's
   trigger table is amended to match (same date).
6. **Text elsewhere in this doc that the other amendments of this date supersede:** the header's
   and §3's "Deploy(t)" as the cook and push tool (`conan-lifecycle.md`); §4's update check,
   which now also runs at every start and restart (`conan-automation.md`). §4's "downloaded only
   while stopped" and "the check never downloads" are unchanged.
7. **Decided for the window, and no reversal of this doc** (detailed when step A4 opens): no
   profiles and no list import or export (decisions 1, 2); a mod loaded from a path (3); the
   Workshop added by search, link or id, and only once Steam confirms it (11, 23); ordering by
   drag or by position number (12, 31); the list as cards (13).

`CLAUDE.md` §11 case 7 is unchanged: nothing is written while the server runs.

## Amendment — user decisions, 2026-11-18, later: the manager is the Overwatch (step A1)

What this doc calls "the manager" is the Overwatch. Its Conan program is `DLO.exe` (it was
`mosaic-conan.exe`), its crate `conan-dlo`, and the module `overwatch.rs` is `watchkeeper.rs`.
The wire's `manager_*` names are `overwatch_*`, at protocol version 2. The mutex and pipe names,
the data folder and every record on disk are unchanged. The text above keeps the old names as
history. Details: `conan-lifecycle.md`, amendment of the same date.
