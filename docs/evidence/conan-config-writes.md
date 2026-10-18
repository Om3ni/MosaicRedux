# Evidence: when and how a Conan server writes its own config (2026-10-17)

Read-only observation of the install managed by Funcom's Dedicated Server Launcher (DSL):
`C:\Users\micha\Downloads\DedicatedServerLauncher\ConanExilesDedicatedServer`.
Config folder: `ConanSandbox\Saved\Config\WindowsServer`. The shutdown timings come from
`conan-official-launcher-shutdown.md`.

## Verified

| # | Finding | Evidence |
|---|---|---|
| 1 | **A clean exit rewrites every config file.** `ServerSettings.ini`, `Engine.ini`, `Game.ini` and `Input.ini` are all written within 12 ms, right before `Log file closed`. | mtimes 01:30:57.534 / .544 / .545 / .546 UTC; `Log file closed` at 01:30:57.552 (third shutdown) |
| 2 | **A fresh install's first boot writes `ServerSettings.ini`;** later boots only read it. | `Saving ServerSettings File` at 00:26:46.862 in run 1 only; runs 2–4 log only `Loading ServerSettings File` |
| 3 | **The server's write keeps keys it doesn't use.** 33 `DedicatedServerLauncher*` keys (the DSL's own settings) are still in `ServerSettings.ini` after the exit write. | current file: 253 keys in `[ServerSettings]`, 33 of them `DedicatedServerLauncher*` |
| 4 | **Format:** UE5 config. First line `;METADATA=(Diff=true, UseCommands=true)`, ASCII/UTF-8 with no BOM, CRLF line endings. `ServerSettings.ini` = one `[ServerSettings]` section; `Engine.ini` = `[Core.System]` (84 keys) + `[OnlineSubsystem]` (4); `Game.ini` = `[RconPlugin]` (5). The old Mosaic install has the same header. | file bytes |
| 5 | **Funcom's launcher absorbs the server's writes.** It watches the files and reloads each one 2–5 s after the server writes it (`Reloaded engine.ini / serversettings.ini / game.ini file`). It also stores its own settings inside `ServerSettings.ini`. | DSL log reloads at 00:27:57, 00:52:18, 01:30:59, each 2–5 s after an exit |
| 6 | **Killed servers never write config.** The old Mosaic install's inis were last written by Mosaic itself at its own starts (19:33:34 and 21:04:34 UTC on 2026-10-17), never by the server. | mtimes; all five runs ended with no exit sequence |

## Inferred, not verified

- **`Game.ini` is also written early in each shutdown.** The DSL reloaded only `game.ini`
  4–10 s after each stop request (00:26:57.25, 00:46:57.99, 01:26:49.24). Since the DSL reloads
  on change, the file changed shortly before each.
- **Four DSL keys** (`…AutoRestartWarningMessage1..3`, `…ServerRestartedMessage`) were reported
  "(removed)" right after the first-boot write, but they're present now. Who re-added them is
  unresolved.

## Controlled tests (approved by the user, 2026-10-17)

Backup of the original files: `C:\Mosaic\Mosaic-Backups\dsl-config-test-2026-10-17\original\`.

**T2 + T3. Edits on disk while running vs an in-game change: ANSWERED.**
- **01:55:23 UTC**, server running (boot 01:51:14): I set `ServerMessageOfTheDay=MosaicProbe T2`
  (was empty) and appended the unknown key `MosaicProbeWhileRunning=T2`. Exactly two lines
  changed. The DSL reloaded the file at 01:55:24.9.
- **The user changed the crafting multiplier in-game, 1 → 5.** At **01:58:46.34 the server
  immediately rewrote `ServerSettings.ini`** (and `Engine.ini`, with identical content). It
  didn't wait for exit. Compared with the original, that write:
  - **discarded both of my while-running edits:** the MOTD is empty again and the probe key is
    gone
  - **persisted the in-game change:** `ItemConvertionMultiplier` 1 → 5
  - **added a known-but-missing key:** `ElderThingSpawnRate=0.99999994`
  - **re-serialized floats with noise:** `ThrallDamageToPlayersMultiplier` and
    `ThrallDamageToNPCsMultiplier` went `0.5` → `0.50000006`

Conclusions:
1. **The server writes back its in-memory settings** (loaded at boot, plus in-game changes).
   It writes on every in-game settings change and again at exit.
2. **Anything edited on disk after boot is lost at the next server write,** whether it's a
   known key or an unknown one.
3. **In-game changes hit the disk at once,** so a file watcher sees them live (the DSL does
   exactly this).
4. **Values must be compared as float32,** never as text. Otherwise `0.5`/`0.50000006` and
   `1`/`0.99999994` produce phantom diffs and false conflicts.

**The exit that followed** (stop requested 01:59:10.654; process exited; config captured
02:03:18.545 in `…\after-exit-T2\`):
- All four files were rewritten at 02:03:18.140–.150.
- `ServerSettings.ini` content = the mid-run write. The in-game change, the float noise and
  the added key are all still there. **My while-running edits stayed gone; they were not
  brought back.**
- `Engine.ini`, `Game.ini` and `Input.ini` were rewritten with content identical to the
  original.

**T1. Unknown key added while stopped:** markers added at ~02:05 UTC with the server stopped
(the previous exit was clean, `Log file closed` present):
- `MosaicProbeWhileStopped=T1` as the last key of `[ServerSettings]` in `ServerSettings.ini`
  (Conan's settings writer)
- the same key as the last key of `[Core.System]` in `Engine.ini` (UE's config writer)

**Result:** boot at 02:18:23 UTC (PID 25588), clean exit (`Log file closed`), config captured
02:32:33.620 in `…\after-exit-T1\`.
- **Both markers survived, in the same positions** (`ServerSettings.ini` line 257,
  `Engine.ini` line 87).
- **Nothing else changed** in any of the four files. The float-noise values from T2 were
  written back as-is.
- **So both writers** (Conan's settings writer and UE's config writer) **keep keys they don't
  recognise, provided the keys were on disk when the server booted.** Contrast with T2: an
  unknown key added after boot was discarded.

**Restored:** all four game inis copied back from `…\original\`; byte-identical, verified.
`DedicatedServerLauncher.ini` was never touched.

## The rule these tests establish

**While the server runs, it owns its config files.** It writes back its in-memory settings
(the files as loaded at boot, plus in-game changes) on every in-game change and again at
clean exit.
- **Survives:** anything on disk at boot (known or unknown keys, in position), and every
  in-game change.
- **Lost:** anything written to the files after boot, by anyone else.
- **Side effects of the server's write:**
  - missing known keys are added at their defaults
  - some floats are re-serialized with float32 noise
- **After a kill:** in-game changes are still on disk, because they're written immediately.
  The only thing missing is the exit rewrite, which repeats the same in-memory state.
