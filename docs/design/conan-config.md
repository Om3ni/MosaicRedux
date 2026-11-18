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
