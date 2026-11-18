# Migration and release (LOCKED 2026-10-18)

Grounded in `docs/evidence/migration-release.md`. ❓ marks a decision for you.

## 0. The rule for everything here

**Nothing the frozen PZ app uses is moved, rewritten or shared.** That covers `C:\Mosaic\`'s
root, its `mosaic.exe`, SteamCMD, the PZ install, `pzdata`, `Mosaic-Backups` and its config
in `%APPDATA%\com.cedevkit.mosaic`. The new apps read the old config once, and write none of
those places. The single exception is Q3, and it needs your OK.

## 1. Migrating Conan from the old app

- **There's almost nothing to import.** Under the locked design, mods, ports and RCON live in
  the game's own files, and every automation field in the old slice is a default. The one
  useful fact is the old install's location.
- **So migration is adoption:** the Conan GUI's first run offers the installs it can find (the
  old config's `C:\Mosaic\ConanExilesDedicatedServer`, plus any folder you pick), and you
  choose one. The old config is read once, never written.
- **The stale `com.cedevkit.conanlauncher` config is ignored.** Its folder no longer exists.
- **New app identifiers** (`com.cedevkit.mosaic.hub`, `com.cedevkit.mosaic.conan`). Reusing
  the old identifier would share the frozen app's data folder.
- **❓ Q1. Which install does the manager adopt first?**
  - **(a) The DSL test install, recommended.** It holds your working world and the mods
    you're developing; it's what you run today.
    - It sits under `Downloads`. If you want it somewhere permanent (e.g. `C:\Mosaic\Conan\`),
      move the folder yourself while it's stopped, before adoption. A SteamCMD install folder
      moves cleanly, because SteamCMD is pointed at it with `force_install_dir`.
    - Its 33 `DedicatedServerLauncher*` keys stay in `ServerSettings.ini` (unknown keys are
      preserved, config §3). They're harmless.
    - **Don't run Funcom's launcher on it while the manager owns it.** If the DSL is running,
      the manager's preflight reports it.
  - (b) The old Mosaic install, whose world went through the force-kills.
  - (c) A fresh install the manager provisions. Provisioning stays, for parity with the old
    app.

## 2. Where things live

- **❓ Q2. Recommended layout:**

| What | Where |
|---|---|
| The Hub | `C:\Mosaic\Hub\` |
| The Conan app: GUI + `mosaic-conan.exe` (manager and CLI) | `C:\Mosaic\Conan\` |
| **The Conan manager's own SteamCMD** | `C:\Mosaic\Conan\steamcmd\`: **never the frozen app's** `C:\Mosaic\steamcmd.exe` |
| The manager's data: its settings, queued edits, the journal, the crash count | `%LOCALAPPDATA%\Mosaic\conan\<install id>\` (local, not roaming; outside the app folder, so an upgrade or uninstall can't delete it) |
| Conan save slots | `<Conan install>\Mosaic-Backups\` (pins the saves doc's "server root" to the install folder) |
| Workshop downloads | inside the install (`<install>\steamapps\workshop\content\440900`), as Funcom's launcher does |

- **Why its own SteamCMD:** two programs driving one SteamCMD folder at once (the frozen PZ
  app updating PZ while the manager updates Conan) collide on its caches and locks. Each
  manager's SteamCMD is self-contained, so the apps can't interfere.
- **Why slots never go in `C:\Mosaic\Mosaic-Backups`:** the frozen PZ app lists every slot
  there regardless of game, and can delete it.
- ~~**One-time consequence for (b):** that install's `modlist.txt` points Workshop lines at
  `C:\Mosaic\steamapps\…` (the old shared root). Adopting it means re-downloading its one
  Workshop mod into the install and repointing that line.~~
  - **Correction 2026-10-18 (a fact, not a decision change):** that install already keeps its
    Workshop content inside the install, so no repointing is ever needed (evidence §2,
    updated).

## 3. Retiring Conan from the frozen app

- **❓ Q3. Recommended: at cutover (once Conan is proven), remove the `conan_exiles` entry
  from the frozen app's config, after copying the file to a dated backup.** Its code stays
  frozen; only its game list changes.
  - Why: the frozen app's Conan **Stop is `taskkill /F` by image name**. It sweeps every
    `ConanSandboxServer` on the PC, so one click would kill the new manager's server, in any
    install, mid-save. Its Start also overwrites `modlist.txt` without reading it (audit §3).
  - Until cutover: don't switch the frozen app to Conan.
  - **Alternative:** leave it, and rely on never switching.

## 4. Releases

- **❓ Q4. Recommended:**
  - **One installer, "Mosaic",** containing the Hub and the Conan app (manager included). More
    apps join it as they're built. The frozen PZ app isn't in it: it stays at
    `C:\Mosaic\mosaic.exe`, and the Hub launches it from there.
  - **One version for the suite, starting at 2.0.0.** That never collides with the old
    `v1.x` tags on `Om3ni/Mosaic`.
  - **Every build is traceable:** each one stamps its git commit (shown in the GUI's About and
    in the handshake). A release build refuses a working tree with uncommitted changes. That
    ends "two binaries, one 1.1.0".
  - **Published as today:** MSI + NSIS installers in a GitHub release on `Om3ni/Mosaic`. The
    public README gets rewritten at 2.0.0; today it describes the Conan-only 0.1.0.
  - **No auto-updater in V1.** You download the installer from Releases, as now.
  - **Upgrading never touches a running server.** The installer asks the manager to exit (the
    manager's exit never stops a server, lifecycle §6), replaces the files and restarts the
    manager, which reattaches (lifecycle §7). Windows won't replace a running exe, so this
    step is required.
  - **Alternative:** a separate installer per app.
- **The GUI sets a real content-security policy.** The old app had none (`"csp": null`). The
  webview needs no network access: it talks only to its shell.

## 5. Dependencies: one approval (❓ Q5)

Exact versions are pinned when each is added. "New" means not in the old app.

**Rust**

| Crate | For | |
|---|---|---|
| `tauri` 2 | the GUI shells and the Hub window | in use |
| `tauri-plugin-dialog` | folder and file pickers | in use |
| `tauri-plugin-opener` | open in Explorer, open links | in use |
| `serde`, `serde_json` | the protocol, settings, manifests | in use |
| `rusqlite` (bundled SQLite) | `integrity_check` on copies | in use |
| `windows-sys` (Microsoft's bindings) | process identity with exact creation times, CPU/IO counters, finding the control window + `WM_CLOSE`, port ownership, the named mutex, the pipe's access list, suspended spawn for affinity | **new; replaces `sysinfo`**, whose start times are whole seconds (too coarse for identity) |
| `tokio` | the manager's event loop: pipe server, timers, waiting on processes | **new** |
| `ts-rs` | generating TypeScript from the protocol types (gui-plumbing §3) | **new** |
| `ureq` (with rustls) | Discord webhooks and the Steam Web API. It reads status codes and `Retry-After` for rate limits | **new; replaces spawning `curl.exe` per post**, which live log streams would do every few seconds |
| `jiff` | local time with correct daylight-saving handling for restart slots (automation §2) | **new** |
| `sha1_smol` | build identity hashes (mods §5); tiny, no dependencies | **new** |

**Written in-house, no crate:** the INI reader/writer (the fidelity rules need exact
control), the VDF/ACF parser, RCON, the A2S query, CLI argument parsing (a handful of
subcommands).

**JavaScript / TypeScript**

| Package | For | |
|---|---|---|
| `svelte` 5, `vite`, `@sveltejs/vite-plugin-svelte` | the GUIs | in use |
| `typescript` (strict), `svelte-check` | types + gate | in use |
| `@vanilla-extract/css`, `@vanilla-extract/vite-plugin` | the theme contract and shared styling (locked) | **new** |
| `@tauri-apps/api`, `@tauri-apps/cli`, `@tauri-apps/plugin-dialog`, `@tauri-apps/plugin-opener` | the shells | in use |

- **Dropped: `@sveltejs/kit` + `adapter-static`.** Each app is one window with no routes.
  Plain Vite + Svelte is less machinery.
- **npm workspaces** (built into npm) make `ui/` a shared package. No extra package manager.
- **Gates:** Python, ported from RotD's `check-helpers.py`, plus `.bat` wrappers.

## Decisions (user, 2026-10-18)

1. **The manager adopts the DSL test install first** (your working world and mods). You may
   move the folder somewhere permanent, while stopped, before adoption.
2. **Layout as recommended:** apps in `C:\Mosaic\Hub\` and `C:\Mosaic\Conan\`; the Conan
   manager has **its own SteamCMD**; its data is in `%LOCALAPPDATA%\Mosaic\conan\<install
   id>\`; slots in `<Conan install>\Mosaic-Backups\`; Workshop content inside the install.
3. **At cutover, `conan_exiles` is removed from the frozen app's config,** after a dated
   backup. Its code stays frozen.
4. **Releases:** one "Mosaic" installer (Hub + Conan); suite version 2.0.0; every build stamps
   its commit; release builds refuse a dirty tree; published on `Om3ni/Mosaic`; no
   auto-updater in V1; upgrades restart the manager without touching the server.
5. **Dependencies approved** as listed in §5.

## Amendment — user decisions, 2026-10-25

**R1, approved:** SteamCMD is per install, including its caches, locks and working
directory. Replace the shared `C:\Mosaic\Conan\steamcmd\` location in §2 with
`%LOCALAPPDATA%\Mosaic\conan\<install id>\steamcmd\`, under the already specified
per-install manager data directory. Both Workshop and game-update operations for
that install use this one owner. Never use the frozen PZ app's SteamCMD. Prove two
Conan installs can update independently without sharing SteamCMD mutable files.

**R6, superseding decision 1 and the build plan's round trip:** preserving/transferring
old development worlds is no longer an acceptance requirement. No mandatory DSL →
bench → DSL transfer or subsequent handoff remains. Prove persistence on newly
created development worlds instead. The user selects the server install and, separately,
the save to use; the current Funcom launcher is reported under
`C:\Users\micha\Downloads\DedicatedServerLauncher`. Do not assume that launcher
folder itself is the server install or that its current world is the chosen source.
No existing files are authorized for deletion by this planning decision. The normal
snapshot-first, stopped-only and per-occurrence approval rules remain in force.

Selecting an external world means importing/mounting a copy through the Conan saves
owner; it does not move the server or make Conan open an arbitrary live database path.
The source stays unchanged. Detailed import contract is drafted in
`conan-dev-workflow.md`; preserve new-world persistence proofs regardless of source.

## Amendment — user decision, 2026-10-25: upgrades restart the manager unelevated

§4's "the installer … restarts the manager" is amended: the manager never runs elevated
(`conan-lifecycle.md`, amendment of the same date), so an elevated installer must not be the
process that restarts it. After the files are replaced, an unelevated process restarts the
manager, which reattaches. The mechanism is *verify* at 11.2. The upgrade still never
touches a running server.

## Amendment — user decisions, 2026-11-18, later: the manager is the Overwatch (step A1)

What this doc calls "the manager" is the Overwatch. Its Conan program is `DLO.exe` (it was
`mosaic-conan.exe`), its crate `conan-dlo`, and the module `overwatch.rs` is `watchkeeper.rs`.
The wire's `manager_*` names are `overwatch_*`, at protocol version 2. The mutex and pipe names,
the data folder and every record on disk are unchanged. The text above keeps the old names as
history. Details: `conan-lifecycle.md`, amendment of the same date.
