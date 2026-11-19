# Evidence: what a Conan server keeps in `ConanSandbox\Saved` (2026-10-17)

Read-only. Three installs:
- **Mosaic dev:** `C:\Mosaic\ConanExilesDedicatedServer`
- **DSL test:** `C:\Users\micha\Downloads\DedicatedServerLauncher\ConanExilesDedicatedServer`
- **Untouched Steam copy:** `D:\Steam\steamapps\common\Conan Exiles Dedicated Server`

Plus strings from `ConanSandboxServer-Win64-Shipping.exe` (178 MB).

## Verified

| # | Finding | Evidence |
|---|---|---|
| 1 | **The world is `game_0.db`,** in SQLite WAL mode. `-wal`/`-shm` exist while it's open and remain after an unclean exit. After a clean exit they're gone. | all three installs; the clean exits in `conan-official-launcher-shutdown.md` |
| 2 | **Conan's own rolling backups:** `game_0_backup_N.db`, with **N=1 the newest.** One is made at **every boot** and **every 5 minutes of uptime**, and the others shift up. **None is made at shutdown.** Each is a copy of the world at that moment (its size matches the db). | Mosaic dev: boots 19:23:33 / 19:28:52 / 19:33:38, then 19:39:03 → 21:10:05 every ~5:00. DSL: boot 03:30:42, then 03:36:04, 03:41:04, 03:46:04, 03:51:04. No files at the exits 01:30:57 / 02:03:18 / 02:32:33. |
| 3 | **The rolling backups taken while running are consistent.** `PRAGMA integrity_check` = ok. | DSL `game_0_backup_2.db` (03:46:04); Mosaic `game_0_backup_5.db` (from the evidence copy) |
| 4 | **`integrity_check` does NOT prove the game state is complete.** The world the old Mosaic's kill left behind passes it, and that's the world whose modded item had lost its logic. **Only a clean exit sequence proves the save finished.** | Mosaic evidence copy `game_0.db` = ok (checked without its 276 KB `-wal`, i.e. the last checkpointed state) |
| 5 | **`game_0_upgrade_tags_%d30_1.db`** is written at the first boot of a new server build or a fresh install: a pre-upgrade snapshot. The literal `%d30` comes from the server's format string `upgrade_tags_%d`. | Mosaic dev 10-17 19:23:33; DSL 00:26:30; Steam 09-28 23:56:55; string in the exe |
| 6 | **`serveruid.txt`** (32 bytes) is created at first boot. It's the server's unique ID (`ServerUId`, replicated to clients), so it identifies the **server**, not the world. | file; exe strings `ServerUId`, `OnRep_ServerUId` |
| 7 | **Not world data:** `Config\` (settings), `Logs\`, `ExtractedMods\` (mod content unpacked at load; regenerable). | listings |

## From the server binary (names only; behaviour unverified)

- **A native save-slot system:** `SaveGameSlots`, `GetSaveGameSlots`, `CreateSaveGameByDBName`,
  `SetCurrentSaveGameSlotIndex`, `SetCurrentSaveGameFile`, `DeleteSaveGame`. The `_0` in
  `game_0.db` is a slot index. How a slot is selected (admin panel? a setting?) is unknown.
- **`PeriodicBackupInterval`:** the 5-minute cadence is a configurable property. Where it's
  set is unknown; it isn't in `ServerSettings.ini`.
- **`^merge_\d*\.\d*\.\d*\.\d*_\d*\.db$`, `UDbTransfer::SaveWorldState`:** Conan's own
  database merge/transfer files.
- **`*DLC_EXT_DLC_Siptah*`:** map detection. The Isle of Siptah world's db name is unverified.

  *Updated 2026-11-19 (the user's account, not yet observed):* Siptah now loads onto the main
  map as one volume, so a server no longer loads one of two separate maps; moving between the
  regions is thought to be gated in the game's code. If so, there is no map to choose at
  launch, and the string above may be a leftover. *Verify* from the server's boot log and
  binary when step A7 opens.

## Save slots, investigated (2026-10-18, read-only)

Sources: the server exe; the Dev Kit's `UnrealEditor-ConanSandbox.dll` (mangled symbols give
owning classes); the `Exiles_UI` localization manifest; a DSL boot log.

- **The slot system belongs to the client's main menu** (single-player/co-op saves):
  - `UMainMenuBase::GetSaveGameSlots`
  - `UConanGameInstance::{Get,Set}CurrentSaveGameSlotIndex`, `SetCurrentSaveGameFile`
  - `UFuncomGenericLibrary::{CreateSaveGameByDBName, DeleteSaveGame, GetSaveGameSlots}`
  - the constant `MaxSaveSlotIndex`
  - `ContinuePreviousClientSession: Could not parse slot index from save name '%s'`
- **Db names are built as `%s_%d.db`,** giving `game_0.db` for slot 0.
- **No server-side way to choose a slot was found:** no launch switch, no config key, no admin
  command in either binary, no save-slot text in the UI localization. All three servers only
  ever had `game_0.db`. **Conclusion: a dedicated server always uses slot 0.** (A hidden
  switch can't be ruled out, but there's no evidence of one.)
- **The UE4 → UE5 rename:** `Migrated game.db from UE4` / `Error copying game.db from UE4`.
  Conan Exiles Enhanced migrated the old `game.db` to `game_0.db`, so older guides and tools
  that expect `game.db` are out of date. Related names in the exe: `Game.db`,
  `game_build_*.db`, `b_wipeallbackup.db`.
- **The boot backup is logged:** `LogDreamworld: Display: CreateBackup: database <path>`.

## Unknown

- The cap on rolling backups. The Mosaic dev install keeps at least 22, including one from
  2026-10-08.
