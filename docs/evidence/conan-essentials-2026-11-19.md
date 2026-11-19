# Conan: where Home's Essentials and Network & RCON fields live (2026-11-19)

Read only, no server started. Sources:

- the inis of the main install (`C:\Mosaic\ConanExilesDedicatedServer`) and of the DSL test
  install (`...\Downloads\DedicatedServerLauncher\ConanExilesDedicatedServer`), in
  `ConanSandbox\Saved\Config\WindowsServer`, with secret values masked;
- strings read from Funcom's launcher (`DedicatedServerLauncher11000.exe`) and the server
  binary (`ConanSandboxServer-Win64-Shipping.exe`, install build 26672347), never run;
- the frozen app's field table (`src-tauri/src/games/conan.rs`, tag `pz-frozen`, read only);
- the launcher's command line for a run, `conan-server-stats-2026-11-19.md` §5.

## 1. Found

| # | Field (the frozen app's Home) | Where | Evidence |
|---|---|---|---|
| 1 | Server name | `Engine.ini` `[OnlineSubsystem]` `ServerName` | both installs hold it; the launcher logs `LoadIniStuffFileCheck: [OnlineSubsystem] ServerName` and writes it from `IDC_SERVER_NAME` |
| 2 | Join password | `Engine.ini` `[OnlineSubsystem]` `ServerPassword` | the main install holds a value there; the launcher reads and writes it there (`[OnlineSubsystem] ServerPassword -> m_ServerPassword`). `ServerSettings.ini` also carries an empty `ServerPassword=` on the main install (`conan-server-stats-2026-11-19.md` §6) |
| 3 | Admin password | `ServerSettings.ini` `[ServerSettings]` `AdminPassword` | both installs; the launcher reads and writes it there |
| 4 | Region | `ServerSettings.ini` `[ServerSettings]` `serverRegion` (lower-case `s`), an integer | both installs hold `1`; the launcher's list: `0 - Europe`, `1 - North America`, `2 - Asia`, `3 - Australia`, `4 - South America`, `5 - Japan` (no `6 -` string); the server binary names `serverRegion`; the startup report prints `Region=%d` |
| 5 | PvP | `ServerSettings.ini` `[ServerSettings]` `PVPEnabled`, `True`/`False`, beside per-day `PVPEnabledMonday`…`Sunday` | both installs; the server binary has `GetPVPEnabled` and the per-day getters |
| 6 | Max players | the launch argument `-MaxPlayers=` | the launcher passes ` -MaxPlayers=` (the run of 2026-11-19 had `-MaxPlayers=40`); neither install's inis hold a `MaxPlayers` key; the server binary holds `MaxPlayers=` and `net.MaxPlayersOverride` |
| 7 | Map | the first argument after `ConanSandbox`, a map path | the launcher's `StartupMap` in its own `DedicatedServerLauncher.ini` `[GameSettings]`: `Exiled Lands|/Game/Maps/ConanSandbox/ConanSandbox,Isle of Siptah|/Game/DLC_EXT/DLC_Siptah/Maps/DLC_Isle_of_Siptah`, with the help text that both are "hard-coded" and others can be added (`Ex: Siptah|/Game/DLC_EXT/...`) |
| 8 | Game and query ports | the launch arguments `-Port=` and `-QueryPort=` | the frozen app and Mosaic pass them; Funcom's launcher passed neither in the run of 2026-11-19 (the server used 7777/27015) |
| 9 | Multihome / bind IP | the launch argument ` -MULTIHOME=` (and ` -MULTIHOMEHTTP=`); the launcher keeps its own `DedicatedServerLauncherMultihomeEnabled` and `DedicatedServerLauncherMultihomeIP` in `Engine.ini` `[OnlineSubsystem]` | launcher strings; the DSL install's `Engine.ini`. The server binary has no `MultiHome` string in either spelling searched |
| 10 | RCON switch, port, password | `Game.ini` `[RconPlugin]` `RconEnabled` (`True`/`False`), `RconPort` (25575 on both), `RconPassword` (empty on both) | both installs; the DSL install also holds `RconMaxKarma=60`, `RconMessageMethod=0` |

## 2. Not settled (*verify*)

1. **Which join password the server honours** when `Engine.ini` and `ServerSettings.ini` both
   hold a value. Only `Engine.ini`'s has been seen in use.
2. **Whether an ini key sets max players.** None was found in either install; the argument
   works (the startup report printed `MaxPlayers=40`). A `[/Script/Engine.GameSession]
   MaxPlayers` key is a common Unreal pattern but is **not** observed here: don't build on it.
3. **Siptah as a separate map.** The launcher still lists the Siptah path; the user's account is
   that Siptah now loads onto the main map (`conan-saves.md`, updated 2026-11-19). What the
   server does with the Siptah path today isn't observed.
4. **A modded map's path** (how a mod names its map for the first argument): not observed.
5. **Region 6 and above:** the launcher lists 0–5 only.
6. **`MULTIHOME` on the server itself:** the launcher passes it, the server binary shows no
   such string in the searches made; whether it's read by a case or prefix the search missed
   is unknown.
