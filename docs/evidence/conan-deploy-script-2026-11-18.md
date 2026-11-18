# Conan: what the deploy script does (2026-11-18)

Read for decision 14 of `docs/design/conan-dev-workflow.md` (update of 2026-11-17): deployment
moves off the user's Python script and into Mosaic, so the script's behaviour is what Mosaic must
reproduce. **Method:** the source of `Deploy(t).py` (pasted by the user; the same definitions as
the file on disk in `C:\Unreal Projects\TheDeadwood\Scripts\`, 432 lines, last written
2026-10-20) and of `deploy-workshop.py` beside it (331 lines, 2026-10-18), which `Deploy(t).py`
imports for its cook. Nothing was run or edited (`CLAUDE.md` §13). Each mod's `modinfo.json` was
read for its ids and field lengths.

## 1. Mods and actions

- **The mods are a table in `deploy-workshop.py`:** each with its release Workshop item and a
  minimum `.pak` size (TheDeadwood 3807179877, 50 MB; VivariumAdminAssets 3808258565, 0.3 MB).
  Both ids equal the mods' own `modinfo.json` `steamWorkshopFileIds.mainClient`. The Dev Kit holds
  two more mods the table doesn't: Sigil (its `modinfo.json` names 3736586761) and
  VivariumAdminAssetsDev (no Workshop id).
- **Five actions,** chosen from a console menu or by arguments: cook and push; cook only; push the
  last cook; cook and test-install (no upload); test-install the last cook.

## 2. The cook (`deploy-workshop.py`)

1. **Editor gate:** refused while `UnrealEditor.exe` runs (by image name, through `tasklist`),
   because the Dev Kit holds asset locks and about 11 GB, and a cook beside it once ran the
   machine down to 0.02 MiB free (the script's note of 2026-09-25). `--allow-editor` skips it.
2. **CookInfo sync:** `UE4\Content\Mods\<Mod>\Local\CookInfo.ini` (`FilesToCook=` and
   `UnselectedFiles=` lines) is the only list the pak stage ships. Every `.uasset`/`.umap` under
   `Local\` that isn't listed and isn't unticked in the Dev Kit (`UnselectedFiles`) is added;
   every listed file that no longer exists, or is unticked, is dropped; `UnselectedFiles` lines
   are never changed; an override outside `Local\` that isn't listed is reported, never added.
   A line of any other kind refuses the cook. The file is backed up beside itself before it's
   rewritten (CRLF).
3. **Build:** `Engine\Build\BatchFiles\RunUAT.bat -NoCompile BuildMod -Mod=<Mod>
   -Project=<UE4>/ConanSandbox.uproject <stage> -ScriptDir=<UE4>/`, run in `UE4\` with stdin
   closed, three times: `-Cook`, then `-Pak -Compress`, then `-FinalPak`, each into its own log.
   A stage succeeds only with exit code 0 **and** `BUILD SUCCESSFUL` in its log's last 4,000
   characters; a failure shows the log's last lines containing "error". Every 10 s it prints the
   log's last line. Ctrl+C ends the whole build tree (`taskkill /T /F`).
4. **Output checks:** `UE4\Saved\Mods\<Mod>\Output\<Mod>.pak` must exist, be newer than the run's
   start, and be at least the mod's minimum size.
5. **Cook report:** from `UE4\Saved\Mods\_Cooked\PackageList.txt`, which the build rewrites on every
   cook: the mod's packages by folder, packages from outside the mod pulled in by references,
   unticked packages that were cooked anyway, and names that look like test or temporary
   assets. Saved beside the logs.

## 3. The push (`Deploy(t).py`), through the running Steam client

- **Steamworks, not SteamCMD:** it loads `steam_api64.dll` from the game's own install
  (`Engine\Binaries\ThirdParty\Steamworks\Steamv164\Win64\`, the game folder found from Steam's
  `appmanifest_440900.acf`), writes `steam_appid.txt` (440900) in its work folder, and calls
  `SteamAPI_InitFlat`. Steam must be running and logged in as the item's owner; no credentials
  pass through the script.
- **Calls** (`ISteamUGC` v021, `ISteamUtils` v010): `StartItemUpdate`, `SetItemContent` (the
  cook's `Output\` folder), `SetItemDescription`, `SubmitItemUpdate` (the change note), progress by
  `GetItemUpdateProgress`, and each result by `IsAPICallCompleted` / `GetAPICallResult`
  (callbacks 3403 `CreateItemResult`, 3404 `SubmitItemUpdateResult`). A development item also
  gets `CreateItem`, `SetItemTitle`, `SetItemVisibility` and `SetItemTags`. Each call is waited on
  for at most 30 minutes.
- **A change note is required** for every push.
- **The description is `modinfo.json`'s:** at most 8,000 bytes (Steam's limit). Edited in Notepad++
  because the console takes one line; saved back by replacing only the `description` value, so
  the Dev Kit's layout survives, with a timestamped backup first. An empty description leaves the
  Workshop's as it is. VivariumAdminAssets' is 7,968 characters today.
- **Three targets:**
  - **Release:** the mod's item from the table; the console asks for `YES` typed, since every
    server running the mod updates.
  - **Development:** the item recorded in the work folder's `dev_items.json`.
  - **New development item:** created, then recorded before the upload (so a failed upload can be
    retried as a development push), titled `<name> [DEV]`, **public** (anonymous SteamCMD on
    dedicated servers is refused unlisted items: the script's note), tagged `Enhanced` (the Dev
    Kit tags every Enhanced upload; an item without it may not be offered to Enhanced clients),
    and its description headed by a "DEVELOPMENT BUILD" banner linking the release item.
  The same build is uploaded to a development item, with the release id still in its packed
  `modinfo.json`: the case seen in Workshop folder 3822592757 (`conan-mods.md`, update of
  2026-11-17).

## 4. The test install (no upload)

- Copies the last cook into the **release** item's folder in three Workshop folders where they
  exist: the client's Steam library, the Funcom launcher's server install, and the frozen Mosaic's
  Conan install (`C:\Mosaic\ConanExilesDedicatedServer`). Each copy is checked by MD5; a folder
  without the item is skipped ("add the mod to that launcher once"); a copy onto a file a running
  game or server holds fails and is reported. Afterwards it says to restart a running Conan server
  (found by image name).
- **Why, in the script's note of 2026-10-18:** the pak carries the release Workshop id, so a
  client always loads its own Workshop copy of the mod; a server on a newer local pak then fails
  the mod check and the client loops (sync, restart, mismatch). Copying the same pak into both
  makes them load the same file. Steam may put the published version back when it next checks
  the item. (User-reported behaviour: it answers `conan-mods.md`'s unknown "whether Conan checks
  that the server's and client's mod builds match": it does, and a mismatch loops the client.)

## 5. A path Mosaic must not reuse

`deploy-workshop.py`'s own upload (unused by `Deploy(t).py`) writes a SteamCMD VDF and runs
`C:\Mosaic\steamcmd.exe +login <user> +workshop_build_item <vdf> +quit`: the frozen PZ app's
SteamCMD, which `CLAUDE.md` §12 protects.
