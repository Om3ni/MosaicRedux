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
