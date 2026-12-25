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

## Amendment — user decisions, 2026-11-19: step A4 opening, and A4.1's contract

The user accepted every recommendation at A4's opening ("Those recs are good as is").

1. **A4 is three slices,** each gated and shown before the next: **A4.1** the mod list in the
   window (cards, reordering, a local `.pak` added by path, edits queued while the server runs;
   no SteamCMD); **A4.2** Mosaic's own SteamCMD, Workshop downloads at start, the server's build
   (installed and latest, on the Server card), the update check and apply at every start and
   restart with the snapshot first, and the branch; **A4.3** the Workshop: the search window,
   adding by link or id, pictures.
2. **SteamCMD is one copy per install, in that install's Mosaic data folder** (build plan R1,
   accepted). Never `C:\Mosaic`'s, never the frozen app's (`CLAUDE.md` §12).
3. **The branch (Legacy or Enhanced) is a per-install setting** shown beside the build; the branch
   names are read from SteamCMD's app info, never guessed (A4.2).
4. **SteamCMD is downloaded from Valve's own URL once per install,** the file named and sized for
   the user's approval the first time.
5. **Map mods are deferred** (user: no map mod replaces the main map today; everything is
   additive). The Map dropdown and the scrub of unchosen map mods (`conan-config.md`, A7 opening,
   item 2) are built when the user's own map mod exists, from its files.
6. **A4.1's live proof:** the list edited while the DSL test server runs, the edit queued,
   applied at the restart, `modlist.txt` written only while Stopped. Approved at the time.

### A4.1's contract (the engineer's, from the rules above and §1)

- **The model:** each `modlist.txt` line is a **Workshop** entry when its path runs through
  `\workshop\content\440900\<digits>\` (the id is those digits), otherwise **Local**. Its name,
  until A4.3 reads the packed `modinfo.json`, is the `.pak` file's stem. Whether its file resolves
  is reported per line; a running server's mounted mods are matched to lines (A5's
  `not_mounted`).
- **One edit, the whole list:** the window sends the list it wants with the **base** it was made
  from (a hash of the file's bytes, or "absent"). The Overwatch checks every path: absolute,
  ending in `.pak`, no line twice (compared case-insensitively, as Windows paths are). A line
  that's being **added** must resolve to a readable file; a line already in the list is kept
  even if its file is missing (a Workshop mod not downloaded yet), and is reported.
- **While Stopped it's written at once,** if the file still holds the base (else
  `modlist_changed`, and the window shows the file as it is now). The writer keeps the format
  observed in both installs: CRLF, no BOM, a final newline; atomic (a temporary file, then a
  rename). The file it replaces is kept first in the install's data folder (`modlists\`, the
  newest 20), so a write can be undone by hand.
- **Otherwise it's queued** in the install's data folder (`pending-modlist.json`: the base, the
  list, when), so it survives an Overwatch restart. A later edit replaces the queued one and
  keeps the first base. Shown as pending, "applies at the next stop"; it can be discarded.
- **It applies at the next stop of any kind and before every start** (amendment of 2026-11-18,
  item 2): the file still holds the base → written; the file already holds the queued list →
  dropped; anything else → a **conflict**, kept with all three lists, and a start is refused
  (`modlist_conflict`) until the user keeps theirs or the file's. Never resolved silently.
- **The snapshot** carries the list, the pending edit, a conflict, and whether an edit now is
  written or queued. The window computes none of it (`CLAUDE.md` §6.4).
- **Not in A4.1:** the countdown for a `modlist.txt` edited outside Mosaic (§2) comes with the
  schedules (A9), which own countdowns; Copy mode for Local mods (§3) with A4.2's start-time
  work; pictures and Workshop names with A4.3.

## Amendment — user decisions, 2026-11-20: step A4.3 opening, the Workshop

Recommended by the engineer and accepted whole by the user ("Yes to all"). Already settled and
not reopened: decisions 11, 13 and 23 of `conan-dev-workflow.md` (search in a window of Steam's
own pages, a link or an id pasted, added only once Steam confirms it, nothing added when Steam
can't be reached; the cards with a 150×150 picture and the mod's name) and the recommendation on
pictures (one image host, `images.steamusercontent.com`, `conan-branches-2026-11-19.md` §3).

1. **Adding a Workshop mod not yet downloaded:** the Overwatch confirms the id with Steam (found,
   and an item of app 440900). While Stopped it's downloaded at once by the install's own
   SteamCMD (one at a time) and its line written once the file exists; while the server runs it's
   queued with the docket and downloaded in the next start's update stage, before the spawn.
2. **The browsing window** is a separate window on `steamcommunity.com`'s Conan Workshop pages,
   with **no access to Mosaic at all** (no commands, no events; a plain view). The Mods screen
   accepts a dropped Workshop link. That a dragged item hands over its link is *verify* before
   it's built; pasting a link or an id is the fallback either way.
3. **Workshop lines' pictures and names** come from the Steam answer the update check already
   reads; the window's content-security policy gains `images.steamusercontent.com` for images
   only.
4. **A local `.pak`'s picture and name** (its packed `modinfo.json`, found through the pak's
   index) is **A4.4**, opened read-only on the user's cooks; until then a local mod shows its
   file's name and a plain placeholder.
5. **A mod Steam says no longer exists** gets a warning tag on its card; its line is left as it
   is (A4.2c's contract, item 3).

## Amendment — user decision, 2026-11-20: the Workshop is searched through Steam's Web API

Replaces item 2 of the A4.3 opening above, and decision 23's "the Workshop shown in a second
window of Steam's own pages (no key)" (`conan-dev-workflow.md`). Steam's own pages put a content
gate before Conan's Workshop for anyone not signed in to Steam ("This game contains content you
have asked not to see"), seen in a browser on 2026-11-20; the user chose the GPortal-like way
instead ("B it is").

1. **A Steam Web API key, the user's own,** is kept by the Overwatch as a secret: masked, never
   logged, journaled or put in a snapshot (`CLAUDE.md` §8). The user makes it on Steam and types
   it into Mosaic; Mosaic never makes or fetches one.
2. **The Mods screen gets its own search grid:** Steam's Workshop queried with that key, each
   result shown with its picture and name, and dragged onto the list (or added with a button).
   No Steam page, no sign-in, no content gate.
3. **Which call, and what it answers, is *verify*** against a real reply before it's built on:
   the query, its paging, its mature-content filter, and the fields it returns.
4. **Unchanged:** a mod is added only once Steam confirms it; pasting a link or an id still works,
   and needs no key.

## Amendment — user decisions, 2026-11-21: one live search replaces the link-and-id box

1. **The search updates as the user types** (user: "as you search the names of mods it populates a
   list in real time"): a short pause after the last key, then one search; only the latest
   search's answer is shown. Just the cards.
2. **Each card has Add and Go to mod.** Go to mod opens the mod's Workshop page in the user's own
   web browser, a separate program: the window builds the address itself from the item's digits
   (`https://steamcommunity.com/sharedfiles/filedetails/?id=<id>`) and opens nothing else.
3. **The add-by-link-or-id box is removed** (user: "you can already search the workshop BY ID",
   seen in `conan-branches-2026-11-19.md` §6). Adding goes through a card; dragging a card onto
   the list stays. The Overwatch's `add_workshop_mod` and the command line's `add-workshop-mod`
   stay, for the cards and for running with every window closed.

## Amendment — user decision, 2026-11-21: a local picture is sent as a miniature

The user found a Dev Kit mod's card blank: its `preview.png` is 845 KB, over the 40 KB a picture
could be sent whole since the reconnect loop of the same date (`TODO.md`, step A4.3). Offered:
(A) the Overwatch shrinks it, a new dependency; (B) the window's shell reads the file itself, a
first file read for a shell that only relays. **Decided (user): A** ("Im ok with this").

1. **`mod_picture` sends a miniature,** made by `miniature.rs`: fitted inside 150×150 with its
   shape kept, by averaging the pixels each covers (weighted by alpha), encoded at most
   `miniature::MOST` (40 KB) or made smaller again (120, then 96, which always fits). A picture
   already inside 150×150 keeps its size.
2. **Any `preview.png` up to 16 MiB is offered** (`local_picture`); a file that isn't a PNG that
   can be read is refused with why, and the card keeps its placeholder.
3. **The dependency is the `png` crate (`=0.18.1`),** already in the lock through the window's
   own build, rather than `image`: it's the PNG half of `image` alone, which is all this needs.

## Step A4.4 opening, 2026-11-21: a local mod's name and Workshop id, from its `.pak` — DRAFT

Recommended by the engineer, for the user to decide. Evidence:
`docs/evidence/conan-pak-index-2026-11-21.md` (thirteen mod paks, the user's cooks and the Workshop's,
read through their index). It settles decision 13's "a mod loaded directly from a `.pak` takes its
Workshop id from the `modinfo.json` packed in it" and item 4 of the A4.3 opening. ❓ marks a point
open, with a recommendation.

1. **The mechanism is the index, never a text search:** the footer 204 bytes from the end, the
   full directory index, the `/modinfo.json` entry, its 53-byte header, its bytes. Only what was
   observed is accepted: pak versions 11 and 12, an unencrypted index, the entry neither compressed
   nor encrypted. Anything else is a line problem said in words (`pak_unreadable`, with why), and
   the line keeps its file's name. Never an empty name standing in for a failed read (`CLAUDE.md`
   §4). The `.pak` is read only, a few hundred bytes from its end and the entry itself (at most
   64 KiB, Steam's description limit being 8,000 bytes).
2. ❓ **What it gives a Local line.** *Recommended:* its **name** is `modinfo.json`'s `name` (the
   server's own name for the mod, finding 7) and its **Workshop id** is
   `steamWorkshopFileIds.mainClient` (finding 6); `steamPublishedFileId` is never used. The file's
   stem stays visible as the line's detail, since it's what `modlist.txt` holds. *The alternative:*
   the folder name (`folderName`), shorter but not what players or the log see.
3. ❓ **Its picture.** *Recommended, in order:* the Dev Kit's `preview.png` when the pak is a Dev Kit
   cook and the file fits one message (today's rule, 2026-11-20: it's the picture you'll upload);
   else the Workshop item's picture for that id, read with the Workshop lines' own keyless call at
   the update check; else the placeholder. *The alternative:* the Workshop picture first, which
   shows what players see now but hides a new picture you haven't pushed yet.
4. ❓ **A Local line with a Workshop id isn't a Workshop line.** *Recommended:* it's never updated,
   downloaded or replaced by SteamCMD, and a Workshop line for the same id beside it is reported
   (the server would mount the same mod twice; *verify* what Conan does then), never removed.
5. **When it's read:** once per file, kept against the file's size and last-written time, so a new
   cook is read again and the publish of every look costs no I/O.
6. **Where it lives:** `games/conan/manager` alone (one consumer, `CLAUDE.md` §5). ❓ Its name:
   *recommended* **`lading.rs`**, the bill of lading: what a `.pak` says it carries. It sits with
   the watch's other shipboard names (watchkeeper, quartermaster, stowing, refit).
7. **Proof:** unit tests on bytes built to the observed layout, and refusals for each unaccepted
   shape; then a read of the user's three cooks and the DSL install's Workshop paks through the
   Overwatch, compared with this evidence. No server is started.

**Decided (user, 2026-11-21, 02:53 UTC):** asked "are the four A4.4 recommendations fine as they
stand?", the user answered "yes". Items 2, 3 and 4 and the name in item 6 are decided as
recommended; the ❓ above stand as the record of what was asked.

## Amendment — user requests, 2026-11-21: the mod list's pictures and links

Four gaps the user found in the Mods screen, the same night.

1. **Pictures on the list are 75×75,** half decision 13's 150 ("reduce our image size by about
   50%"). The search grid keeps 150×150 to browse by. The miniature stays 150 (`miniature.rs`),
   which is sharp at twice the size on a high-density screen.
2. **A line's picture opens its Workshop page** in the person's browser: a Workshop line's item,
   or a Local line's packed item (A4.4). A line with neither has no link.
3. **"Go to mod" opened the Documents folder,** not the page: the shell gave the address to
   `explorer.exe` as an argument, which this machine's Explorer didn't take as a web address.
   Fixed: the address goes to Windows' shell to open (`ShellExecuteW`, `os/shell.rs`), as a
   double-click on a link would.
4. **A line's path shows its file in its folder,** selected, in Explorer. The window sends the
   line's path; the shell opens it only when it's an absolute path to an existing `.pak` file
   (`signpost.rs`), so nothing but a mod's folder is ever opened, and nothing is run.
5. **The "Mod list" title opens the list as text** (asked at 03:40), for typing, copying and
   pasting paths, one per line in load order. It's edited inside the window, not in an outside
   editor: saving is the same `set_mod_list` as every other edit, so it's written at once while
   Stopped, queued for the next stop while the server runs, and refused by line when the Overwatch
   can't take a path (`CLAUDE.md` §4). An outside editor would write `modlist.txt` while the server
   owns it, with nothing to stop it. A refused save keeps the text as typed.
6. **A Workshop link pasted into the search box is searched by its id** (03:57: "Web address in
   the search bar still doesn't work"). The box searched the link's own words, which match no mod;
   the Overwatch now takes the id out of a Steam link (`workshop::id_in`, the same parser as
   `add_workshop_mod`) and searches for that, as a typed id already was.

## Amendment — user decision, 2026-12-23: the snapshot carries the mod list's counts, not its lines

**Why.** Switching the DSL test install to the live server's 70 mods put the snapshot over the
conduit's 64 KiB message limit at 67 lines: every line went out with its path, name and picture
link, and the queued edit repeated them. The Overwatch refused to send it, and the window and the
command line both lost it (`mosaic_core::conduit::MAX_MESSAGE_BYTES`; the switchboard's refusal,
`TODO.md`'s 64 KiB lines). The user chose to take the lines out of the snapshot over raising the
limit ("Yes, go ahead", 2026-12-23), noting that a phone watching Home needs only the summary.

1. **The snapshot's `mod_list` is a summary:** how many lines the file holds, the base, a
   `revision`, what an edit does now, the queued edit's line count and time and its conflict's
   line count, the download in progress, how many mods wait for the next start, and the problems.
   Its size no longer depends on how many mods there are. Home's `reach.mods` carries counts too
   (`mounted`, `not_mounted`).
2. **The lines are asked for with `mod_lines`:** `{list: file | queued | conflict, from}`, answered
   in pages bounded at 40 KiB, each with the revision it was read at, the total and where the next
   page starts. Every page holds at least one line, so every read moves on. A queued or conflict
   list that doesn't exist is `no_modlist_edit`; an unreadable file is its read error, never an
   empty list (`CLAUDE.md` §4). Operators only: an observer still asks only for status.
3. **The revision** is a hash of everything `mod_lines` would answer: every list's lines and every
   line's facts (a name read from the Workshop, a mount seen). The window asks again whenever it
   changes, and keeps a read only when all its pages share the snapshot's current revision. Until
   then the list shows as being read, and nothing on it can be edited.
4. **Edits are unchanged:** `set_mod_list` still takes the base, so an edit made from lines read at
   an older base is refused as `modlist_changed`, as before.

## Amendment — user decision, 2026-12-23: SteamCMD is running while anything runs from its folder; a waiting mod follows the download

**Why.** On the day SteamCMD updated itself, the SteamCMD process Mosaic started exited after 3 s
while another carried its download on for 78 s more. Mosaic took the exit as "done", ran four
more SteamCMDs against the same install, and one item's record was lost from Steam's
`appworkshop_440900.acf` (`docs/evidence/conan-steamcmd-relaunch-2026-12-23.md`). Mods added in a
row were also sent to the next start while the server was stopped, only because a download was
running. The user approved both fixes ("yes", 2026-12-23).

1. **SteamCMD runs while any process runs from the install's own SteamCMD folder,** found by its
   final path (`steamcmd::running`), never its name; the whole folder, since an update renames
   `steamcmd.exe`. A process named `steamcmd.exe` that can't be inspected counts as running, and
   so does a scan that fails. Each install has its own SteamCMD, so no install waits on another's.
2. **A download is over only when the one launched has exited and nothing runs from that
   folder:** a Workshop add's download (`settle_fetch`) and a start's or an update's stage alike,
   including one an Overwatch restart lost.
3. **A start's update never launches a second SteamCMD:** while one runs from the folder, it waits,
   journaled once as `steamcmd_waited`. Nothing here waits on a clock; it looks again at each look.
4. **A mod added while SteamCMD is busy with a stopped install waits for it**
   (`after_download: true` in the reply; journal `workshop_mod_queued` with `until` and `why`),
   instead of being refused or sent to the next start.
5. **Waiting mods are downloaded one by one whenever the install is free:** stopped, with no
   restart, operation or check under way and nothing running from SteamCMD's folder
   (`fetch_waiting`, at each look). That includes mods added while the server ran, once it has
   stopped. A failed download stops the chain and is shown as the download's problem; a later
   successful download clears it. The rest still go with the next start's update, as before.

## Amendment — user decision, 2026-12-24: the search works without a key

Amends item 1 of the amendment of 2026-11-20. The content gate behind that decision no longer
appears: signed out, Steam's own Workshop page for Conan answers a search with its results in the
page's data (`docs/evidence/conan-branches-2026-11-19.md`, updates of 2026-12-24). Of three
options (the page only, the key only, both) the user chose both ("3, because its the smallest
change").

1. **With a key kept, the search asks the Web API with it,** as before.
2. **With none, it reads Steam's Workshop page,** signed out: `steamcommunity.com/workshop/browse/`
   for Conan's app, most popular this week first, 30 a page. Only the ids, titles, pictures and
   sizes are read; the authors' Steam ids and names on the same page are never kept.
3. **The page is undocumented.** A page whose shape has changed is an error that says so, never an
   empty result. Pasting a link or an id still works either way.
4. **The key is optional:** the Mods screen shows the search whether or not one is kept.
5. *Verify:* whether a signed-out search holds back mature-tagged items.
