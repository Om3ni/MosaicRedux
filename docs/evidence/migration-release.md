# Evidence: what there is to migrate, and how Mosaic ships today (2026-10-18)

Read-only. Secrets were redacted when printed.

## 1. The old configs

| File | State |
|---|---|
| `%APPDATA%\com.cedevkit.mosaic\launcher-config.json` (3,873 bytes) | **current.** `activeGame: project_zomboid`; games `conan_exiles` + `project_zomboid`; global `discord` (disabled, no URL). |
| `%APPDATA%\com.cedevkit.conanlauncher\launcher-config.json` (345 bytes) | **stale.** The pre-rename Conan-only app. Its `server_root` `C:\CEDevKit\DedicatedServerLauncher` no longer exists. |

**The `conan_exiles` slice holds almost nothing the new design keeps in Mosaic's own data:**

| Field | Value | Under the locked design |
|---|---|---|
| `server_root` | `C:\Mosaic` (the server is in `C:\Mosaic\ConanExilesDedicatedServer`) | **the one useful fact:** an existing install to offer for adoption |
| `profiles.Current.mods` | one Workshop mod, `3808258565` | `modlist.txt` is the truth (mods §1). Nothing to import. |
| `ports` | 7777 / 27015 / RCON off / 25575 | the game's files are the truth (config §1). Nothing to import. |
| `restart_*`, `mod_check_*` | restarts off, check off, warnings = the defaults | defaults; nothing to import |
| `dev_sync_*`, `launch_values`, `client_exe`, `server_name`, `server_args` | empty / off | nothing to import |
| `discord` (global) | disabled, no URL | nothing to import |

## 2. `C:\Mosaic` today: four things in one root

| What | Paths |
|---|---|
| **The frozen PZ app**, installed by its NSIS installer into a custom folder | `mosaic.exe`, `mosaic_lib.dll`, `Mosaic.exe.bak`, `Uninstall Mosaic.lnk` |
| **SteamCMD's own files** (the old app's `steamcmd.exe` at the root) | `steamcmd.exe`, `steamapps\` (incl. `workshop\content\<app>`), `appcache\`, `config\`, `depotcache\`, `package\`, `logs\`, Steam DLLs … |
| **Both server installs** | `ConanExilesDedicatedServer\`, `ProjectZomboidDedicatedServer\` |
| **Data** | `pzdata\` (PZ's config base), `Mosaic-Backups\` |

- **`C:\Mosaic\Mosaic-Backups` is the frozen PZ app's slot store.** Slot `123` (2026-06-13) is
  a PZ world (`gameId: project_zomboid`, `Saves/…` + `db/servertest.db`). The two evidence
  folders from 2026-10-17 sit beside it; they have no `manifest.json`, so the app ignores
  them.
- **The frozen app lists every subfolder there that has a readable `manifest.json`, with no
  game filter** (`saves.rs:416`). It can delete any of them (`saves.rs:432`). Its load gates
  check the server name and branch, not the game.
- **Old path rules** (`paths.rs`): "server root" = the shared root (`C:\Mosaic`); the server
  install = root + the game's subfolder; SteamCMD = `root\steamcmd.exe`; Workshop content =
  `root\steamapps\workshop\content\<app>`. Funcom's launcher instead runs SteamCMD with
  `+force_install_dir <install>`, so its Workshop content lands **inside the install**
  (`…\ConanExilesDedicatedServer\steamapps\workshop\content\440900`, DSL log 2026-10-18).
  - **Updated 2026-10-18 (later): the Workshop part above is wrong.** `paths.rs:61-65` builds
    it from `install_dir`, not the root. A grep had shown those lines without their base, and
    it was misread. On disk, the old Mosaic install's `modlist.txt` points at
    `C:\Mosaic\ConanExilesDedicatedServer\steamapps\workshop\content\440900\…`, and
    `C:\Mosaic\steamapps\` holds only `libraryfolders.vdf`. **Both launchers keep Workshop
    content inside the install.**

## 3. The frozen app's binary

- `C:\Mosaic\mosaic.exe` is **byte-identical** to `src-tauri\target\release\mosaic.exe`,
  built **2026-08-03 01:26:01**. The newest app build is that one; the debug build is from
  2026-08-02. The 2026-10-17 files in `target\debug\deps` are `cargo test` harnesses.
- **It was built from the `pz-frozen` tree** (inferred from timestamps): every source file in
  the dev-sync commit `c971d1c` was last written between 01:19:53 and 01:23:12 that night,
  before the build, and no source file has changed since. `tools/flush-workshop.ps1`
  (2026-08-16) is a script, not compiled in.
- **Its version label is ambiguous:** it says 1.1.0, but the published GitHub release
  `v1.1.0` is from 2026-08-02 06:22 UTC, the night *before*, without dev sync. **Two
  different binaries carry "1.1.0".**

## 4. How releases work today

- **Manual:** `tauri build` (bundle targets "all") → MSI + NSIS installers in
  `target\release\bundle\` → uploaded as GitHub releases.
- **Public repo `Om3ni/Mosaic`** (local clone `C:\VSCodeProjects\Mosaic-release`): one commit
  (README + MIT licence, 2026-06-06). The README describes the Conan-only 0.1.0 app.
  Releases: v0.1.0 (06-06), v0.2.0 (06-11), v1.0.0 (07-02), **v1.1.0 Latest (08-02)**.
- **No auto-updater** (`tauri.conf.json` has none). App identifier `com.cedevkit.mosaic`. CSP
  disabled (`"csp": null`).

## 5. Dependencies in the old app

- **Rust:** `tauri 2`, `tauri-plugin-opener`, `tauri-plugin-dialog`, `serde`, `serde_json`,
  `rusqlite 0.32` (bundled SQLite), `sysinfo 0.39` (process names and command lines).
- **HTTP:** no crate. `net.rs` spawns Windows' built-in `curl.exe` for each Discord post and
  for the public-IP lookup.
- **JS:** `svelte 5`, `@sveltejs/kit` + `adapter-static`, `vite 6`, `typescript 5.6`,
  `svelte-check`, `@tauri-apps/api` / `cli` / `plugin-dialog` / `plugin-opener`.
- **RotD's gates** (to port, plan §5 rule 9): `tools\Gates\check-helpers.py` + `.bat` +
  `helper-baseline.json` (Python).

## 6. Conan installs on this machine

| Install | State |
|---|---|
| `C:\Users\micha\Downloads\DedicatedServerLauncher\ConanExilesDedicatedServer` | **the DSL test install, in use:** running now (PID 520 since 09:48 local). Your working world and the mods you're developing. Its own SteamCMD sits next to it. Carries the DSL's 33 `DedicatedServerLauncher*` keys in `ServerSettings.ini`. |
| `C:\Mosaic\ConanExilesDedicatedServer` | the old Mosaic install. Its world went through the force-kills (evidence copy in `C:\Mosaic\Mosaic-Backups\conan-evidence-2026-10-17\`). Uses the shared `C:\Mosaic\steamcmd.exe`. |
| `D:\Steam\steamapps\common\Conan Exiles Dedicated Server` | the untouched Steam copy. Ran once, 2026-09-28. |
