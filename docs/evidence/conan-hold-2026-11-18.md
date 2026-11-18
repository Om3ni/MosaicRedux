# Conan: the after-stop snapshot on a real server (2026-11-18)

Step A2's live proof, approved by the user for this run (2026-11-18). One start and one stop of
the Funcom DSL test install through the Overwatch, to see the snapshot taken after a verified
stop (`docs/design/conan-saves.md`, amendments of 2026-11-18). Times are UTC.

## 1. Setup

- **Install:** the Funcom DSL test install (`…\Downloads\DedicatedServerLauncher\ConanExilesDedicatedServer`),
  server build `25792439` (`steamapps\appmanifest_443030.acf`). `Game.ini`: `RconEnabled=False`.
- **Overwatch:** this tree's `target\debug\DLO.exe`, built from `72c0b7a` plus the uncommitted
  step A2 work, started with `Start-Process`, outside cargo, with `LOCALAPPDATA` pointed at a
  scratch folder. Mosaic's real data folder for this install was not read or written.
- **Scratch records:** a first scratch folder made before the Overwatch had run held only
  `settings.json`; the Overwatch read it as a data folder whose ledger was lost, so the state was
  Unknown (`ledger_missing`) and the preflight refused. That is the design (`conan-recovery.md`
  §1.4), not a fault. The folder was removed, the Overwatch made its records first, then
  `settings.json` (game port 7787, query port 27025) was added.
- **Before the start:** nothing running from the install, no `-wal`/`-shm`, no
  `Mosaic-Backups` folder. The world, read on a copy: 757,760 bytes, `integrity_check` ok,
  `actor_position` 145, `buildings` 90, `properties` 314. Conan's own backups: rolling 1–7 and
  the upgrade snapshot.

## 2. What happened

| Time (UTC) | Source | Event |
|---|---|---|
| 14:43:58.76 | Overwatch | server 10460 created; the start's preflight clear |
| 14:44:05.88 | server | `CreateBackup: … game_0.db backup complete` |
| ~14:44:27 | CLI | `start` returns: ready, ports 7787/27025 as asked |
| 14:44:34 | CLI | `stop` asked |
| 14:45:40.74 | Overwatch | exit classified `stopped_by_mosaic`, exit code 0, world assayed sound |
| 14:45:40.80 | Overwatch | slot `after-stop 2026-11-18T14-45-40Z` captured |
| 14:45:40.92 | CLI | `stop` returns, its outcome naming the slot (`"snapshot": {"taken": …}`) |

The journal holds them in this order: `stop_requested`, `stop_acknowledged`, `world_assayed`
(sound), `run_exited` (`stopped_by_mosaic`), `after_stop_snapshot`, `op_done`. The ledger ended
at format 10, `last_exit.snapshot` taken, no `stowage`.

## 3. Checked independently of the Overwatch

- **The slot holds the world as the stop left it:** the world and the slot's `game_0.db` are
  the same 757,760 bytes with the same SHA-1 (`9545b9f2…`); both pass `integrity_check` on a
  copy, with the same row counts as before the run (145, 90, 314).
- **The manifest:** trigger `after_stop`, `verified_stop` true, check sound, server build
  `25792439`, one file, `game_0.db`.
- **Nothing else of Mosaic's was written into the install** than `Mosaic-Backups\` and the slot
  in it. No staging folder, no `game_0.db.incoming-*` in `Saved`.
- **Nothing ran from the install afterwards.**

## 4. Found, not looked for

- **The server thins its own rolling backups at boot.** Before the run: `game_0_backup_1` to
  `_7` (written 2026-11-17 23:12, 20:34, 20:29, 20:23, 20:19, 2026-11-08 10:51, 2026-10-31
  19:23). After it: `_1` to `_5`, being the new boot backup (14:44:05) and the old 23:12, 20:34,
  2026-11-08 and 2026-10-31 copies. The three from 20:29, 20:23 and 20:19 are gone. Mosaic
  deleted nothing (no `rolling_backup_deleted` in the journal; the hold deletes Conan's backups
  only in a wipe asked to). Funcom's launcher keys say its own backups and trimming are off
  (`DedicatedServerLauncherBackupEnabled=False`, `…TrimmingEnabled=False`, `…TrimmingLimit=7`), and
  the launcher wasn't running. **The rule the server thins by is unknown** (*verify*); it looks
  like keeping fewer of the close-together ones. It answers part of `conan-saves.md` evidence's
  "Unknown: the cap on rolling backups": the cap isn't a plain count of the newest. It matters
  for the restore list after an emergency kill (step A3): a backup listed before a boot may be
  gone after it, so the list is read when it's shown, never kept.

## 5. Not observed here

- A mount or a wipe on a real server, and an interrupted one: stand-in proof only
  (`games/conan/manager/tests/hold.rs`).
- A clean exit from outside Mosaic snapshotted on a real server: stand-in proof only.
- Whether SteamCMD's `validate` leaves `Mosaic-Backups\` alone (*verify* before any update).
- A production-size world: the copy here took under 0.1 s on a 0.76 MB world.

## 6. Updated 2026-11-18, later: a lead on the thinning (read, never run)

- **The server program names three backup settings together:** `MaxPeriodicBackupsToKeep`,
  `PeriodicBackupInterval` and `MaxUpgradeBackupstoKeep` (one ASCII string each in
  `ConanSandboxServer-Win64-Shipping.exe` at 0x8eb1b90, beside `BlockVPNConnections`; the same
  names, with no owning class in the symbols, in the Dev Kit's `UnrealEditor-ConanSandbox.dll`).
  `MaxPeriodicBackupsToKeep` is the likely rule behind §4's thinning. **Where it's read from is
  unknown:** none of the install's inis holds it, and the binaries name no section (*verify*: a
  candidate section, then a live boot showing its effect).
- **The server restores a damaged world from its own backups:** the program holds "Corruption
  detected in game database. Restoring previous backup." and "Backup restore failed, shutting
  down." So Conan's rolling backups are part of its own recovery, and Mosaic must never move or
  delete them as a matter of course (a wipe that's asked to is the one exception, saves §5.4).
- Method: `tools/Evidence/pestrings.py` and `findstr.py`, read-only.

## 7. Updated 2026-11-18, later: the archive on a real server

The user approved one more start and stop of the test install (2026-11-18, 22:03 UTC) to prove the
archive of Conan's backups (`conan-saves.md`, amendment of 2026-11-18, later still). Same setup as
§1: `target\debug\DLO.exe` from `13ae3ae` plus the uncommitted archive work, the same scratch
data folder, ports 7787/27025, `archive_keep` absent (50).

- **Before the start** (22:04:30): the start's pass copied all six of Conan's backups, five rolling
  and the upgrade snapshot, into `Mosaic-Backups\conan-archive\`, each named by its write time in
  UTC (`conan_backups_archived`, when "before a start"). The start then went ahead, ready on
  7787/27025.
- **The boot** wrote a new backup at 22:04:37 and **thinned nothing this time:** six rolling
  backups after it, each the old one moved up a number. §4's thinning therefore isn't at every
  boot; its rule stays unknown (*verify*).
- **The stop** (22:05:06 → 22:06:15) was verified and its world snapshotted
  (`after-stop 2026-11-18T22-06-15Z`). Its pass copied the one new backup and nothing twice:
  Conan had renumbered every file, and none was copied again.
- **Checked without Mosaic:** each of the seven archived copies has the same SHA-1 as the Conan
  file with its write time and size. Conan's files are all still in place. The snapshot's
  `record_failures` was empty, and nothing ran from the install afterwards.
