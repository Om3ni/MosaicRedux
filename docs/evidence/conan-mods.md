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
