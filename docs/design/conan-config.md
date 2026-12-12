# Conan manager — config design (LOCKED 2026-10-17)

Grounded in `docs/evidence/conan-config-writes.md`. Follows the lifecycle design's rule:
**the server's files change only while it is stopped.** Covers `ServerSettings.ini`,
`Engine.ini`, `Game.ini` and `Input.ini` under `ConanSandbox\Saved\Config\WindowsServer`.

## 1. Where the truth lives

- **The files on disk are the truth.** The manager keeps no second copy of game settings
  that could drift from them. That's the single biggest departure from the old Mosaic, which
  kept a profile in its own JSON and stamped values into the inis at every start.
- **The manager stores only:**
  1. **Queued edits:** changes you asked for that can't be written yet. Each carries the value
     the file had when you made it (its *base*).
  2. **Its own settings** (ports policy, affinity, Dev Kit root, automation…) in its own
     config file. **Mosaic never writes its own keys into the game's files** (unlike
     Funcom's launcher, which keeps 33 keys inside `ServerSettings.ini`).

## 2. Reading (absorb)

- **No file watcher** (decided). The manager reads the files whenever their contents are
  needed: when the settings view is shown or refreshed, and after every stop. Reading is safe
  while the server runs; only writing isn't.
- **After every stop,** verified or not, the manager re-reads the files before doing anything
  else.
- **Reads are encoding-safe and never fail open** (the old repo's lesson: a failed read
  treated as an empty file once rewrote 139 keys down to 1).

## 3. Writing (apply)

1. **Only in Stopped.** Edits made while running are queued and shown as "pending, applies
   at next stop". Writing while running is pointless anyway: the server discards it at its
   next write (T2).
2. **On a verified stop, or before a start:** re-read (§2), then check each queued edit:
   - **The file still holds the edit's base** → apply it.
   - **The file holds the edit's value already** → drop the edit (nothing to do).
   - **The file holds something else** (the server, in-game, changed that key since you
     queued the edit) → **conflict.** Shown with all three values; you choose. Never resolved
     silently.
3. **Writer fidelity:**
   - keep the `;METADATA=(Diff=true, UseCommands=true)` header
   - CRLF line endings, no BOM
   - key order, unknown keys and comments untouched (they survive the server's own writes
     when present at boot, per T1)
   - change only the lines being edited
   - atomic write (temp file + rename)
   - abort on any read failure
4. **The `Game.ini` `[RconPlugin]` keys are ordinary settings** under these same rules. The old
   Mosaic re-stamped them on every start and clobbered hand edits.

## 4. Values

- **Compared by type, never by text:**
  - floats as **float32** (so `0.5` = `0.50000006` and `1` = `0.99999994`, both observed)
  - booleans as `True`/`False`, case-insensitive on read and written in the file's own casing
  - integers as integers
- **A missing key means "server default".** The server writes the default itself at its next
  write (`ElderThingSpawnRate` appeared that way). The GUI shows it as default, not as empty.
- **Validation lives in the manager,** from a settings schema. The GUI only displays what the
  manager reports.

## 5. Settings schema: where its facts come from

The user's direction: from Funcom's launcher. What it actually provides (checked 2026-10-17):
- **Its log lists every key with its value:** 222 keys, from the server's first-boot write.
  That gives **names and defaults.**
- **Its program knows only 5 of the 220 game keys** and edits `ServerSettings.ini` as raw
  text. So it has **no types, ranges or descriptions** to give.
- **The game's own definition is in the Dev Kit:**
  `C:\CEDevKit\CEUE5Devkit\UE4\Binaries\Win64\UnrealEditor-ConanSandbox.dll` holds the full
  settings list in order (UTF-16), plus reflection names with categories (e.g. `Gameplay`). No
  tooltips or clamp ranges were found next to them, so Conan likely defines none.

**Decided schema (the launcher's data only).** The user's rule: use the Dev Kit only if it
adds descriptions or defaults. It adds neither:
- the UI and code localization tables (`Content\Localization\Exiles_UI`, `Exiles_Code`,
  including an 8 MB manifest) contain no setting labels; zero hits for "Multiplier"
- the DLL's text is engine and console messages
- defaults already come from the launcher's data

| Fact | Source |
|---|---|
| Names, defaults | the server's own first-boot write, i.e. what the launcher logs. Captured from a fresh install. |
| Order | file order, as the server writes it |
| Types | inferred from the default values: `True`/`False` → bool; contains a decimal point → float32; otherwise int. A key whose value isn't parseable is kept as text. |
| Descriptions | none. The GUI shows the key name, readably split ("Item Convertion Multiplier"). |
| Ranges | **none asserted.** Type-checked only. A range is added only after it's observed in the in-game admin panel. |

**No profiles** (decided). Not needed for Conan.

## Decisions (user, 2026-10-17)

1. **The files are the only truth.** The manager holds only queued edits (with their base)
   and its own settings.
2. **Conflicts:** always ask.
3. **No live watcher.** Files are read when needed.
4. **No profiles.**
5. **Schema from the launcher's data only** (names, defaults, file order, types inferred
   from defaults). The Dev Kit would be used only for descriptions or defaults, and it has
   neither (checked).

## Amendment — user decision, 2026-10-25

R2's recommendation is accepted: investigate and specify a bounded comparison for
verified float settings, including defaults serialized without a decimal point,
before implementing 8.1/8.2. §4's claim that float32 conversion alone makes the
example pairs equal is withdrawn; the reproducible check is in
`../evidence/plan-review-2026-10-25.md` R2. No rounding/tolerance constant is approved
yet, and a setting name alone is not evidence of its type.

Required evidence: raw observed values, independently established setting types,
comparisons before/after server rewrites, and examples of deliberate small edits.
The proposal must state which differences it suppresses and which edits it could
hide. Unknown settings retain their bytes and receive no guessed numeric tolerance.
Do not implement exact equality as a supposedly finished noise solution or choose
a blanket rounding rule to fill this gap. Existing writer fidelity still applies.

## Amendment — user decision, 2026-11-01: the manager's own settings file (slice 4.1)

§1 item 2's "own config file" is `settings.json` in the install's quarters
(`%LOCALAPPDATA%\Mosaic\conan\<install id>\`, `conan-recovery.md` §1.1), never in the game's
folders. Slice 4.1 gives it its first keys, the instance's ports, which the lifecycle
amendment of the same date makes Mosaic's own setting:

```json
{ "format": 1, "ports": { "game": 7777, "query": 27015 } }
```

No file means those values. A file that can't be read, isn't this shape, holds an unknown
key, a zero port, or the same port twice is an error that refuses Start; it never reads as the
defaults (`CLAUDE.md` §4). Until a GUI writes it (Phase 5 onward), it is edited by hand.

## Amendment — user approval, 2026-11-18: the raw view is editable

Source: `conan-dev-workflow.md`, update of 2026-11-17, decision 32. Approved by the user on 2026-11-18, with the points
marked Decided. ❓ marks a point still open, with a recommendation.

1. **The raw view of each file can be edited and saved,** as in the PZ app (pick a file, find
   in it, edit, save). The read-only decision it reverses is `gui-plumbing.md`'s Decision 4
   (§7, Q4) and build plan 8.3; both carry an amendment of this date. This doc never mentioned
   the raw view; it gains the rule for how a raw edit is queued.
2. **How a raw save is queued.** Decision 32 says "like the fields'". **Decided (user, 2026-11-18): the manager
   compares the saved text with the text it sent, key by key, and turns each difference into the
   same edit a field makes** (a changed value, an added key, a removed key), each with its base.
   §3 then applies as written: the same writer changes only the edited lines, while Stopped;
   edits made while the server runs are queued; a conflict is per key, with three values. The
   window never writes a file; it sends the text to the manager.
   - The alternative, declined (`gui-plumbing.md` Q4's): the whole file as one queued edit with a whole-file
     conflict. The server rewrites its inis at every exit, with float noise, so a whole-file
     edit queued while it runs would conflict nearly every time.
3. **What a raw save can't express as per-key edits:** a comment or blank line changed, keys
   reordered, a section moved. **Decided (user, 2026-11-18): refused where it's saved, naming
   the line.** The alternative was a whole-file write, only while Stopped. A key that
   appears more than once in a section is edited by its occurrence; whether the server's files
   hold any is *verify* in 8.1.
4. **Secrets stay masked in the raw view** (`CLAUDE.md` §8), as in the fields. A masked value
   left as it is isn't an edit; showing one is an explicit action. A file that can't be read
   never opens as an empty editor (§2). Mosaic's own keys are never written into these files
   (§1).
5. **Which files.** Decision 32 says "every `.ini` that can be edited to a purpose"; this doc
   covers four. Any other is added by name, with evidence, when step A7 opens. Never an
   arbitrary path.
6. **Unchanged:** R2's float comparison is still open and still comes before 8.1; a raw edit is
   compared by the same rule as a field's. The RCON toggle and password (decision 21) are
   `Game.ini` keys under §3 item 4. Where max players goes (decision 16) is *verify*; if the
   server honours only `-MaxPlayers=`, it becomes Mosaic's own setting and amends
   `conan-lifecycle.md`'s command line (2026-11-08, item 1) when step A7 opens.

`CLAUDE.md` §11 case 7 is unchanged, and now covers raw edits too.

## Amendment — user decisions, 2026-11-18, later: the manager is the Overwatch (step A1)

What this doc calls "the manager" is the Overwatch. Its Conan program is `DLO.exe` (it was
`mosaic-conan.exe`), its crate `conan-dlo`, and the module `overwatch.rs` is `watchkeeper.rs`.
The wire's `manager_*` names are `overwatch_*`, at protocol version 2. The mutex and pipe names,
the data folder and every record on disk are unchanged. The text above keeps the old names as
history. Details: `conan-lifecycle.md`, amendment of the same date.

## Amendment — user decision, 2026-11-18: `settings.json` gains `archive_keep`

The archive of Conan's own backups (`conan-saves.md`, amendment of the same date) adds one key to
the shape above, still format 1: `"archive_keep"`, how many archived copies to keep, a whole
number; 0 turns the archive off. Absent means 50. Any other value or type is an error that
refuses Start, as the rest of the file's are; never the default.

```json
{ "format": 1, "ports": { "game": 7777, "query": 27015 }, "archive_keep": 50 }
```

## Amendment — user decisions, 2026-11-19: step A7 opening, Home's Essentials and Network & RCON

Drafted overnight by the engineer; the user accepted every recommendation the next morning
("Im good with all recommendations"), and replaced item 2's map paths with map mods. Each item
below is marked Decided. Evidence: `../evidence/conan-essentials-2026-11-19.md` (where every
field lives) and the float check below. The rest of this doc (fidelity, queued edits, conflicts
that ask, reads that never fail open) applies unchanged.

### The fields, in the original's order

| Panel | Field | Stored in | Kind |
|---|---|---|---|
| Essentials | Server name | `Engine.ini` `[OnlineSubsystem]` `ServerName` | text |
| Essentials | Join password | `Engine.ini` `[OnlineSubsystem]` `ServerPassword` | secret, masked with an unhide; empty = open |
| Essentials | Max players | Mosaic's `settings.json`, passed as `-MaxPlayers=` | integer |
| Essentials | Map | Mosaic's `settings.json`, passed as the first argument | choice |
| Essentials | Region | `ServerSettings.ini` `[ServerSettings]` `serverRegion` | choice, 0–5 |
| Essentials | Admin password | `ServerSettings.ini` `[ServerSettings]` `AdminPassword` | secret |
| Essentials | PvP | `ServerSettings.ini` `[ServerSettings]` `PVPEnabled` | switch |
| Network & RCON | Game port, query port | Mosaic's `settings.json` (already), `-Port=`/`-QueryPort=` | integer |
| Network & RCON | Bind IP (multihome) | Mosaic's `settings.json`, ` -MULTIHOME=` only when set | IPv4 or blank |
| Network & RCON | RCON switch, port, password | `Game.ini` `[RconPlugin]` `RconEnabled`, `RconPort`, `RconPassword` | switch, integer, secret |

Ini fields follow this doc: absorbed at read, written only while Stopped, queued with their base
while it runs, conflicts ask. Launch-argument fields are Mosaic's own and take effect at the next
start, never written into a game file (`CLAUDE.md` §12).

### Open decisions

1. Decided: **Max players, map and bind IP are Mosaic's own settings** in `settings.json`, passed on the
   command line, since no ini key for them is observed. If a live check later finds
   an ini key the server honours, this is amended with that evidence.
2. Decided (user, 2026-11-19), replacing the recommendation of a map path: **a modded map is
   added as a mod, and every map mod becomes a choice in the Map dropdown** beside Exiled Lands
   (`/Game/Maps/ConanSandbox/ConanSandbox`). A map mod that isn't the chosen map is **scrubbed
   from `modlist.txt` and kept in the server's mods folder**, so it's still there to choose
   later. Like every `modlist.txt` change, the scrub is made only while the server is Stopped,
   and queued while it runs. Siptah's separate path is shown only if a live check shows the
   server still loads it on its own. *Verify* before it's built (step A4's mod list): how a mod
   is recognised as a map mod, and the map path it gives for the first argument, both read from
   the mod's own files; never guessed from its name. **Deferred (user, 2026-11-19):** no map mod
   replaces the main map today, so the dropdown and the scrub wait for the user's own map mod
   (`conan-mods.md`, A4 opening, item 5); Map stays a read-out on the Server card.
3. Decided: **Region** offers Funcom's launcher's list, 0 Europe to 5 Japan, and shows any other number
   the file holds as itself, never rewritten.
4. Decided: **The join password is written to `Engine.ini` only.** `ServerSettings.ini`'s empty
   `ServerPassword=` is left as found. Which one the server honours when both hold a
   value is a live check before A7 writes either.
5. Decided: **R2, the float comparison** (amendment of 2026-10-25). From the two installs' files
   (what was typed before the server rewrote each value isn't observed: the left side is inferred):

   | Found in the file, beside the value it most likely was | float32 distance | Class |
   |---|---|---|
   | `0.1` → `0.100000001`, `1.1` → `1.10000002`, `0.15` → `0.150000006` | 0 ULP: the same float32, printed to 9 digits | A |
   | `0.5` → `0.50000006`, `1` → `0.99999994` | 1 ULP: a different float32 | B |

   A key the server has written with a decimal point is a float key, and two values of a
   float key compare equal when their float32 values are equal (class A) or 1 ULP apart (class
   B). Every other key, and every key never seen with a decimal, compares by its bytes. **What
   it could hide:** a deliberate edit of exactly 1 ULP (for `0.5`, typing `0.50000006`), which
   no field in the window can produce at the precision it shows. **Before it's built,** a live
   check on the DSL install: set a known float key to `0.5` while Stopped, run, stop cleanly,
   and read what the server wrote, so class B is seen happening, not inferred from two files.
6. Decided: **Where the panels go:** Home's left column, as the original; the full settings screen
   (every key, the raw view) stays the Settings screen's.

## Step A7 opening, 2026-11-22: what's left to decide

Recommended by the engineer; **decided by the user, 2026-11-22, 16:24 UTC: "They are approved"**, all
seven items as recommended. Multihome (item 8) was discussed and declined for good: separate ports
are enough for two servers on one machine. The ❓ below stand as the record of what was asked. Everything above stands, and the 2026-11-19
opening's decisions are not reopened: the fields and where each lives, max players and the ports
as Mosaic's own launch settings, region 0–5, the join password in `Engine.ini` only, R2's float
classes, the panels on Home's left. The user's priority is Home at parity with the original
(`ui-spec.md`, amendment of 2026-11-22). ❓ marks a point open, with a recommendation.

1. ❓ **Two slices, Home first.** *Recommended:* **A7.1**, Essentials on Home with the settings
   engine under it: one key read and written by this doc's fidelity rules, edits made while the
   server runs queued with their base and applied at the next stop, conflicts that ask with three
   values, R2's float comparison. **A7.2**, the Settings screen: every key, grouped and searchable,
   the schema from the first-boot write, and the editable raw view. *The alternative:* the whole
   of 8.1–8.3 in one slice, with Home waiting for it.
2. ❓ **The original's "Restart now / Later", kept safely.** The original wrote a setting while the
   server ran and then offered a restart; the server discards such a write (T2). *Recommended:* a
   save while the server runs is queued ("applies at the next stop"), and Home then offers
   **Restart now** (Mosaic's verified Restart, which applies it between the stop and the start) or
   **Later**. Same two choices, nothing lost.
3. ❓ **The RCON switch and password join the same queue.** A6 refuses them while the server runs.
   *Recommended:* they're ordinary `Game.ini` settings (§3 item 4), so a change made while running
   is queued like any other and applied at the next stop, with the same Restart now / Later.
4. ❓ **Max players.** *Recommended:* `max_players` in `settings.json`, 1 to 200 (the original
   app's range; no range is observed in the game), passed as `-MaxPlayers=` only when set; unset
   shows "server default" and passes nothing. Takes effect at the next start.
5. ❓ **The ports become editable on Home.** They're Mosaic's own (`settings.json`), so a change is
   written at once whatever the server is doing and takes effect at the next start; the Server card
   already says when the running server's ports differ from the settings. Checked as the file is
   (no 0, not the same port twice) and by the start's preflight for collisions.
6. ❓ **A second join password.** *Recommended:* Mosaic never writes `ServerSettings.ini`'s
   `ServerPassword`; if it holds a value, Home says "a second join password is set in
   ServerSettings.ini; which one the server uses isn't known", instead of a live check of which one
   wins. Today it's empty on both installs.
7. **The live proof (🖐, approved at the time),** on the DSL install: R2's class B seen happening (a
   float key set to `0.5` while Stopped, read back after a clean run), and regression case 7 by
   itself: an edit queued while running and applied after the stop, and a conflict made by an
   in-game change to the same key, produced through RCON's `SetServerSetting` (the server's own
   admin path, which writes its file at once, T2) rather than by a person in the game.
8. **Not in A7:** multihome (decision 17: not needed for Milestone A) and the Map dropdown (deferred
   2026-11-19 until a map mod exists); both stay as they are.

## Amendment — user decision, 2026-12-01: the original's settings facts stand (step A7.2)

§5's schema (key names only, no descriptions, no ranges) is amended for the Settings screen
(`conan-settings-screen.md`, decisions of the same date). The user: "We can use
Conan-server-launcher as a source of truth for the settings. There was quite a bit of work figuring
out what values are there, and all of that still stands true. Including region values." So the frozen
app's Conan settings list (`src-tauri/src/games/conan.rs` and the schedule code in
`src-tauri/src/state.rs`, at `pz-frozen`) is evidence for the 64 settings it names: their labels,
descriptions, groups, types, ranges, list names and the weekly schedules' encoding. Keys it doesn't
name keep §5 as written: their split name, no description, no range, typed per R2. The Dev Kit
finding of §5 is unchanged.
