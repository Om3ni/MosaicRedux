# Evidence: how Conan servers and clients load mods (2026-10-18)

Read-only. Installs: Mosaic dev (`C:\Mosaic\ConanExilesDedicatedServer`), DSL test
(`C:\Users\micha\Downloads\DedicatedServerLauncher\…`), and the game client
(`D:\Steam\steamapps\common\Conan Exiles`). The user's mods: `VivariumAdminAssets` (Workshop
3808258565) and `TheDeadwood` (3807179877).

## Verified

| # | Finding | Evidence |
|---|---|---|
| 1 | **`ConanSandbox\Mods\modlist.txt`:** one absolute `.pak` path per line. It can mix **Workshop copies and local files** (e.g. the Dev Kit's cook output). | DSL modlist: line 1 = `C:\CEDevKit\CEUE5Devkit\UE4\Saved\Mods\VivariumAdminAssets\Output\VivariumAdminAssets.pak`, then 5 Workshop paks. Mosaic: 1 Workshop path. |
| 2 | **At boot the server extracts each mod** into `ConanSandbox\Saved\ExtractedMods\<Mod>-WindowsServer.{pak,ucas,utoc}` and runs from those copies. | log `LogModManager: Mounting mod pak file: <path>` → `extracting …-WindowsServer.pak/.utoc` (DSL 04:39:46; files dated 04:39:46). Mosaic: extracted files dated 20:28:53 UTC = the first boot after the 16:12 download. |
| 3 | **The server declares which Dev Kit builds its mods must come from:** `SetCompatibleDevkitVersions: … [1002]`. | Mosaic log 19:23:30 |
| 4 | **Funcom's launcher updates everything at start, while stopped.** "Starting the game server" runs SteamCMD first (`+app_update 443030 -beta default` + `+workshop_download_item 440900 <id> validate` per Workshop mod), then launches. Local paths in its mod list are passed straight into `modlist.txt` and never downloaded. | `SteamCMDLauncher.bat`; DSL log 04:13:01 / 04:17:29 and 04:39:07 / 04:39:08 |
| 5 | **The user's current dev loop** (as run with the DSL): cook → the server's `modlist.txt` points straight at the cook output → restart → test. Then push. The client loads its **Workshop subscription** copy (`D:\Steam\steamapps\workshop\content\440900\3808258565\…`, per the client's own `modlist.txt`). | DSL `DedicatedServerLauncherModList` = the cook path; client `modlist.txt` |
| 6 | **After a push, the client's copy matched the cook within minutes:** cook 04:37:12 UTC, client copy 04:42:29, both 3,310,051 bytes, sha1 `525d9ccfea0e`. The Mosaic install still holds the older build (`21b417bad67d`, 16:12). | file hashes |
| 7 | **Cook output path:** `<DevKitRoot>\UE4\Saved\Mods\<Mod>\Output\<Mod>.pak` (`deploy-workshop.py`, `select_mod`). | script |

## Inferred

- **Changing a source `.pak` while the server runs doesn't affect the running session.** It
  takes effect at the next boot's extraction. That assumes the server never reads the source
  container after extracting (the extracted `.pak/.ucas/.utoc` form a complete container).
- **The one remaining race:** a cook writing the source `.pak` *during* a boot's extraction.

## Unknown

- Whether `modlist.txt` order is load order (assumed; it's standard).
- What happens to a mod built with a Dev Kit version outside `SetCompatibleDevkitVersions`.
- Whether Conan checks that the server's and client's mod builds match, and how.

## Update 2026-11-17: a mod's own description, and where its picture isn't

Read-only file listings and JSON keys in the user's Dev Kit (`C:\CEDevKit\CEUE5Devkit`), for the
mod list's cards (`docs/design/conan-dev-workflow.md`, update of 2026-11-17).

- **Each mod's source folder, `UE4\Content\Mods\<Mod>\`, holds a `modinfo.json`** (four mods:
  Sigil, TheDeadwood, VivariumAdminAssets, VivariumAdminAssetsDev). Its fields: `name`,
  `description`, `changeNote`, `author`, `authorUrl`, `versionMajor`/`Minor`/`Build`,
  `bRequiresLoadOnStartup`, `steamPublishedFileId`, `steamTestLivePublishedFileId`,
  `steamWorkshopFileIds` (Sigil's: `{"mainClient": "<its Workshop id>"}`), `steamVisibility`,
  `folderName`, `devkitRevisionNumber`, `devkitSnapshotId`, `fileSize`, `minimumVersion`
  (`"Enhanced"`). Beside it: `Content\`, `Local\`, `Shared\` and an empty `active.txt`.
- **The cook packs it:** the cook's `UE4\Saved\Mods\<Mod>\Staged\manifest.json` lists
  `modinfo.json` with the mod's `-Windows`, `-WindowsServer` and `-LinuxServer` `.pak`/`.utoc`/
  `.ucas` files. The cook output is `Saved\Mods\<Mod>\Output\<Mod>.pak` plus the staged per-platform
  paks and their command and pak lists.
- **No image file** in a mod's source folder or its cook output. A mod can't be uploaded without
  a picture (user, 2026-11-17), so it's chosen at upload; the Dev Kit has a default,
  `UE4\Plugins\DreamworldMods\Resources\PreviewImageDefault.png`.
- **The packed `modinfo.json` is plain JSON inside the `.pak`** (a byte search, reading the files
  as data): found uncompressed, tabs and CRLF as in the source file, in all nine paks read, two
  of the user's cooks (`Output\<Mod>.pak`) and the seven shipped mods in the DSL install's
  `steamapps\workshop\content\440900\<id>\`, each a single `.pak` with nothing beside it. Every
  file ends with Unreal's pak footer magic (`0x5A6F12E1`). Each names its Workshop item in
  `steamWorkshopFileIds.mainClient`: for six shipped mods, the id of the folder it came in.
- **The packed id is the item the mod was built for, not always the one that shipped it:** the
  `VivariumAdminAssets.pak` in Workshop folder `3822592757` names `3808258565`, the same id as the
  user's cook (and the client's subscription, row 5). For a Workshop line, the folder in its path
  is the authority; for a `.pak` loaded directly, the packed id is.
- *Not read:* the pak index. Locating `modinfo.json` through it (pak version, index layout,
  whether entries can be compressed or encrypted) is *verify*; a text search is evidence only,
  never the mechanism.


## Update 2026-11-19: build 26672347 words its mounts differently

Read from the DSL install's `ConanSandbox.log` after the update to build 26672347 (Steam), during
step A4.1's live proof.

- **The older line is gone:** `LogModManager: Mounting mod pak file: <path>` (finding 7 of
  `conan-server-stats-2026-11-19.md`) appears 0 times in a boot of this build.
- **The new line, once per mod, in list order:** `LogModManager: Mod '<name>' (<folder>) mounted
  successfully from <path>.` The name is the mod's own (`Tot ! Enhanced Sudo 1.3.85`), the folder
  its folder name (`ModAdmin`), and a full stop follows the path. Before it, per mod:
  `Validating mod file: <path>`, `skip extracting …` or an extraction, and `Mounting mod '<name>'
  (folder '<folder>', Steam Workshop ID <id>)`. A local mod's line names a Workshop id too: the
  cook of `VivariumAdminAssets` loaded by path gave `3808258565`, its packed `modinfo.json`'s.
- **Consequence fixed the same day:** the Overwatch read only the older line, so on this build it
  saw no mounts, and a mod that failed to load would not have been reported. It now reads both
  (`run_log.rs`, `mounted_path`). What this build logs for a mod that **fails** to mount is not
  observed yet (*verify*).

## Update 2026-11-20: the update of 2026-11-17 missed `preview.png`

The update of 2026-11-17 says "No image file in a mod's source folder". That's wrong for two of
the four mods: a read-only listing on 2026-11-20 finds `UE4\Content\Mods\<Mod>\preview.png` for
`TheDeadwood` (5,230 bytes, dated 2026-09-13) and `VivariumAdminAssets` (844,681 bytes, dated
2026-09-26), both older than that update; `Sigil` and `VivariumAdminAssetsDev` have none. The
user names this file as a local mod's picture (2026-11-20). How the earlier listing missed it
isn't known.
