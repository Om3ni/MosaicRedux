# Conan manager — saves design (LOCKED 2026-10-18; §1–§6 port the PZ app's pattern)

Grounded in `docs/evidence/conan-saves.md`. The user's direction (2026-10-18): wiping and
mounting worlds should be effortless, and **the pattern built for PZ should carry over to
Conan.** Reference implementation: `conan-server-launcher` at tag `pz-frozen`, `saves.rs`
plus `commands.rs` (`wipe_savegame`, `capture_backup`, `load_backup`, `list_backups`,
`delete_backup`) and `BackupsView.svelte`. Lifecycle rules apply: saves change only while
Stopped, and "verified" means a clean exit sequence, not just an integrity check.

## 1. One place knows the save set (from PZ)

A single `saves` module is the only code that knows which files make up a Conan world, and
wipe, capture and mount all use it. For Conan the set is **the world unit:** `game_0.db` plus
`-wal` and `-shm` if present. Everything else in `ConanSandbox\Saved` belongs to someone else:

| Files | Owner | Treatment |
|---|---|---|
| `game_0_backup_N.db` | Conan (it rotates them) | mount sources (§4); deleted only by an explicit wipe option (§5) |
| `game_0_upgrade_tags_*.db` | Conan | a mount source ("before the last server update"); never deleted |
| `serveruid.txt` | the server's identity | never touched, never copied to another instance |
| `Config\`, `Logs\`, `ExtractedMods\` | other designs / regenerable | not part of saves |

## 2. Slots are the worlds (from PZ)

- **A slot is a named copy of a world** in `<server root>\Mosaic-Backups\<name>\`. It sits
  next to the server, so it travels with it, and outside `ConanSandbox\Saved`, so Conan can't
  touch it. "Dev world" and "Clean test world" are just slots. There's no separate "named
  worlds" concept.
- **`manifest.json` per slot** (PZ's fields, adapted):
  - game id
  - **server build id** (Conan's equivalent of PZ's branch field; from the app manifest)
  - captured-at
  - files
  - per-db integrity result
  - plus, for Conan: the trigger (manual / auto-before-mount / auto-after-clean-stop /
    auto-before-wipe) and whether the last stop was verified
- **Names are sanitised** to one safe path segment, using PZ's `sanitize_slot_name` rule.

## 3. Capture (from PZ)

1. **Only in Stopped.** "Stop the server to capture — a live world can't be safely copied."
2. **Never overwrites an existing slot.** A half-written slot is removed on any failure, so a
   partial copy can't pass as good.
3. **Integrity on the copy:** open it **read-write** so SQLite folds any leftover `-wal` into
   the copied db, then run `PRAGMA quick_check`. That's PZ's technique: the slot ends up
   holding one self-contained db.
4. **Automatic captures:**
   - **after every verified stop** (keep the newest **20**; user decision)
   - **before every mount**
   - **before every wipe**
   - **before every "apply new build"**

   Before-mount, before-wipe and before-update slots are **not** auto-pruned. PZ keeps only 3
   before-load slots because PZ worlds can be hundreds of MB; Conan worlds are ~1 MB.

## 4. Mount = load a slot over the live world (from PZ)

1. **Only in Stopped.**
2. **Gates** (PZ's model: refuse what can't be fixed; let you confirm what's legitimate):
   - **Server build mismatch** (the slot was captured on a different build) → warn;
     confirmable. A deliberate rollback is legitimate.
   - **Integrity:** re-check the slot's db from disk (it may have rotted since capture).
     Corrupt → refused unless confirmed.
   - PZ's server-name gate has no Conan equivalent: the world file name is fixed.
3. **Snapshot the current world first.** If that snapshot fails, the mount aborts. **Never
   wipe an un-backed-up world** (PZ's rule).
4. **Clear the live world unit,** including any stale `-wal`/`-shm`, then copy the slot in.
5. **Mount sources:** Mosaic slots, **Conan's rolling backups**, and the **upgrade snapshot**
   (user decision). A Conan backup is mounted through the same path: snapshot, clear, copy it
   in as `game_0.db`. Conan's file itself stays where it is, untouched.
6. Afterwards, the run bookkeeping is reset (the world changed underfoot), as PZ does.

## 5. Wipe (from PZ, plus a snapshot first)

1. **Only in Stopped.**
2. **Snapshot first** (a Conan addition; PZ's wipe doesn't). Conan worlds are tiny, and a
   wipe is the most destructive button there is.
3. **Remove the world unit.** A fresh world is generated at the next start.
4. **Option, off by default:** "also delete Conan's rolling backups" (PZ's
   `delete_backups`). For a truly fresh start where old backups would only invite a mistaken
   mount. The upgrade snapshot and `serveruid.txt` are never removed.
5. "No world files found" is reported as such, as in PZ.

## 6. List and delete (from PZ)

Slots are listed newest first. A folder without a readable manifest isn't a slot. Delete
takes a sanitised name, so a crafted name can't escape the slots folder. Conan's own backups
appear in the list as a separate, read-only group.

## 7. After an unclean stop

`-wal` present while stopped → the last exit was unclean. The manager says so, doesn't treat
a passing `quick_check` as proof the world is complete (evidence §4), and offers the newest
after-clean-stop slot and the newest Conan rolling backup as mount points.

## Placement note

By the plan's placement rule (two or more consumers → `core/`), this engine starts **inside
the Conan manager**, written with no dependencies. It moves to `core/` when the PZ manager
arrives as its second consumer. The plan's `core/` list names a "backup engine" early;
corrected there.

## Decisions (user, 2026-10-18)

1. Automatic snapshot after every verified stop: **yes**; keep the newest **20**.
2. Conan's rolling backups and the upgrade snapshot are **mount sources**.
3. Slot contents: **the world only** (no `serveruid.txt`, config or mod manifest).
4. Native save slots: investigated. They're the client's single-player menu, and a dedicated
   server always uses `game_0.db`. Separate worlds are **Mosaic slots + mount** instead.
5. Wipe and mount follow **the PZ app's pattern** (this document).
