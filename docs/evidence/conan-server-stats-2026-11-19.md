# Conan: what the server reports about itself while it runs (2026-11-19)

For step A5, the Server and Metrics panels (`docs/design/ui-spec.md`, amendment of 2026-11-19,
item 3; `conan-dev-workflow.md` decision 22). **Method:** the server logs already on disk, read
only: the Funcom DSL test install's (`…\ConanExilesDedicatedServer\ConanSandbox\Saved\Logs`, ten
runs of 2026-11-17/18) and the old bench's (`C:\Mosaic\ConanExilesDedicatedServer\…\Logs`, four
runs of 2026-10-17, with a player connected). Nothing was started or queried. Player names,
Steam ids and addresses seen in them are not copied here (`CLAUDE.md` §8).

## 1. Found

| # | Finding | Evidence |
|---|---|---|
| 1 | **A startup report, once per boot, when the game is in progress:** `LogServerStats: Startup report. StartupTime=25 Name=Vivarium-Dev Map=ConanSandbox QueryPort=27025 Type=2 Region=1 MaxPlayers=40`. It names the server, the map and the max players **the server itself is using**, whatever the files say. | every DSL run that reached the game: 23:31:19.988, 22:04:57.090, 14:44:26.342 … |
| 2 | **A status report every 60 s of uptime**, the first at `Uptime=60`: `LogServerStats: Status report. Uptime=60 Mem=703344640:34258337792:9012133888:9955934208 CPU=1.858264:29.732222 Players=0 FPS=29.40:85.38:5497.85 NPC_AILOD=… B_AILOD=… P_AILOD=…`. A run shorter than a minute writes none. | DSL run of 2026-11-18 01:24 (12 lines, 60 s apart); bench runs of 2026-10-17 (up to `Uptime=960`, one with `Players=1`) |
| 3 | **`Players=` counts who is connected** at that report: 0 with nobody on, 1 in the bench run where a client was connected. | bench, 2026-10-17 19:29–19:32 |
| 4 | **A player's name appears once, at join:** `LogNet: Join succeeded: <name>`, after `Login request: userId: STEAM:<id>`. Leaving is logged only as the connection closing (`UChannel::CleanUp … Closing connection … IpConnection_<n>`), by connection, not by name. | bench, 2026-10-17 19:30:36 and 19:32:58 |
| 5 | **`MaxPlayers=40` with no max-players key in any of the install's inis** and no `-MaxPlayers` on Mosaic's command line (`conan-lifecycle.md`, amendment of 2026-11-08, item 1): 40 is the server's own default here. | DSL `Saved\Config\WindowsServer\*.ini` |
| 6 | **The server's name is `Engine.ini` `[OnlineSubsystem] ServerName`**, and the startup report repeats it. | DSL `Engine.ini` line 87 |
| 7 | **Mods:** each `.pak` the server mounts is logged, `LogModManager: Mounting mod pak file: <path>`, then `FDreamworldModsModule::MountMod: <path> - validate/extract took …`. | DSL run of 2026-11-18 23:30:55 |

## 2. Read from the numbers, not yet proven (*verify* on a live run)

- **`Mem=a:b:c:d`:** `b` = 34,258,337,792 is this machine's physical memory (32 GiB). `a` falls as
  `c` rises over a run (703 → 529 MB while 9.01 → 9.18 GB): `a` reads as available physical
  memory, `c` as the server's own use (working set or commit), `d` (constant) as its peak or its
  limit. Compare with the Overwatch's own reading of the process at the same moment.
- **`CPU=x:y`:** `y / x` = 16.0 in every line, this machine's logical processors: `x` reads as the
  server's share of the whole machine, `y` as its share of one core.
- **`FPS=min:avg:max`** over the minute, by the order of the three; the first report's max (5,497)
  is the boot's idle frames.
- **Join and leave by name:** the log gives the name only at join. A list of who is online now needs
  another source: Steam's server query on the query port (A2S, which also gives each player's
  name and time connected), or RCON's player list once RCON is built (A6). Which of them Conan
  answers, and how, is *verify*.
- **A failed mount:** no run here had a mod fail, so its log line hasn't been seen (*verify*).

## 3. Not found

- Max players, map and name as **settings** to change: only the reported values were found. Where
  the server reads max players from is still `conan-dev-workflow.md` decision 16's *verify*.

## 4. Updated 2026-11-19, later: checked on a live run

The user approved one run of the test install for this (2026-11-19, 01:25 UTC): started through
the Overwatch (server 26004, created 01:25:57.03), queried, left for two status reports,
stopped (verified, 01:32:20). At each report the process was read through Windows
(`Get-Process`, `Win32_OperatingSystem`), independently of the server and the Overwatch.

| Report field | Uptime=60 | Windows at the same moment | Reading |
|---|---|---|---|
| `Mem` a | 7,814,090,752 | free physical memory 7,624,584 KB (7.81 GB) | **available physical memory, machine-wide** |
| `Mem` b | 34,258,337,792 | total visible memory 33,455,408 KB | **total physical memory** |
| `Mem` c | 10,845,802,496 | `WorkingSet64` 10,846,105,600 | **the server's working set** |
| `Mem` d | 10,851,323,904 | `PeakWorkingSet64` 10,851,323,904 (equal) | **its peak working set** |
| `CPU` y | 23.10 (at Uptime=120) | CPU time 98.52 → 113.83 s over the minute: 25.5 % of one core | **% of one core, over the minute** |
| `CPU` x | 1.44 | y ÷ 16 logical processors | **% of the whole machine** |

Both reports agreed the same way (Uptime=120: c 10,908,110,848 vs 10,908,692,480; d equal again).
§2's readings of `Mem` and `CPU` are confirmed; `FPS` as min:avg:max stays the reading of its
order (30.21 : 33.34 : 35.68 at a 30-tick server).

**Steam's server query is answered** on the query port, from the same machine: A2S_INFO gives the
name (`Vivarium-Dev`), the map (`ConanSandbox`), players 0 and max players 40, matching the
startup report; `app_id` 0 and an empty folder. A2S_PLAYER answers with its player list (empty:
nobody was connected). **Names in that list are still *verify*:** no player joined during the run.
Method: `tools/Evidence/a2s-query.py`.

## 5. Updated 2026-11-19, later: a run started by Funcom's launcher, adopted

The user started the DSL test install from Funcom's Dedicated Server Launcher after updating it
(install build 26672347), and the Overwatch adopted it (journal: `foreign` 02:11:59Z, `adopted`
02:12:14Z, `running` 02:12:24Z). Read with `Win32_Process.CommandLine` and `Get-NetUDPEndpoint`.

- **The launcher's command line:** `ConanSandboxServer-Win64-Shipping.exe ConanSandbox
  /Game/Maps/ConanSandbox/ConanSandbox -MaxPlayers=40`. **The map is passed as the first
  argument after `ConanSandbox`,** and max players as `-MaxPlayers=`. No `-Port`/`-QueryPort`.
- **Its ports:** UDP 7777, 7778, 27015 (and 14001): the defaults, not the install's Mosaic
  settings (7787/27025). An adopted run's ports can differ from the install's settings.
- **Seen from the user's game client** (user's account): the server listed after a few minutes,
  logging in worked, and previously placed items were present.
- **The server query** answered on 27015 (A2S_INFO max players 40; A2S_PLAYER 0 players, after
  the user had left). Player names are still *verify*: a query with someone connected.
- Other map paths (a modded map) aren't observed: *verify* when step A7 opens.

## 6. Updated 2026-11-19, later: where the join password lives

Read with `grep` on the two installs' `Saved\Config\WindowsServer` inis, values masked, and the
frozen app's field table (`src-tauri/src/games/conan.rs`, read only).

- **The main install (`C:\Mosaic\ConanExilesDedicatedServer`):** `Engine.ini` `[OnlineSubsystem]`
  holds `ServerName=` and a non-empty `ServerPassword=`; `ServerSettings.ini` `[ServerSettings]`
  holds an **empty** `ServerPassword=`.
- **The DSL test install:** `Engine.ini` `[OnlineSubsystem]` holds `ServerName=` and no
  `ServerPassword`; `ServerSettings.ini` has none either (an open server).
- **The frozen app** reads and writes the join password as `Engine.ini` `ServerPassword`, and the
  admin password as `ServerSettings.ini` `AdminPassword`; the user joined its servers with that
  password.
- So the join password is `Engine.ini`'s. Step A5 first read `ServerSettings.ini`'s empty key,
  which would have shown the main server as open: corrected the same night (`charter.rs`). Which
  one the server honours when both hold a value is *verify*.
