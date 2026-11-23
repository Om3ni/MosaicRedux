# Conan: RCON on the DSL test install (2026-11-22)

Step A6's evidence run (`docs/design/conan-rcon.md` §2), approved by the user at the time
(2026-11-22, 03:40 UTC: "install approved"). Times are UTC. The DSL test install, ports 7787/27025,
`target\debug\DLO.exe` from `15d867b`, the scratch `LOCALAPPDATA` of every live proof. Server
build 26672347 (Enhanced). The probe is my own Python, talking to `127.0.0.1:25575`; nothing it
sent ends, restarts or changes the server.

## 1. Setup

- `Game.ini` copied first (SHA-1 `1d619d7a…`), then two lines changed while Stopped, CRLF kept:
  `[RconPlugin]` `RconEnabled=True` and `RconPassword=` a throwaway value, kept only in a scratch
  file and deleted after. The section also holds `RconPort=25575`, `RconMaxKarma=60`,
  `RconMessageMethod=0`.
- **A first start at 03:41 failed, unrelated to RCON:** the server exited with code 1 four seconds
  into boot, its log saying `LogModManager: Error: You are running incompatible mods with this
  version of the game` for `DungeonMasterToolsEnhanced.pak` ("Mod is too old and needs to be
  updated for this game version"), then `RequestExitWithStatus(1, 1)`. **One incompatible mod
  stops the whole boot.** It never reached the world (`unclean_world` null). Mosaic reported only
  "exited before it was ready (exit_code_nonzero)" (`TODO.md`, same date). The user had the mod
  taken out ("It was a test plug anyway"), through `set-mod-list` while Stopped (the old file kept
  in the quarters' `modlists`).

## 2. What happened

| Time | Source | Event |
|---|---|---|
| 05:17:01.7 | CLI | `start` asked |
| 05:17:19.838 | server log | `LogRcon: Display: Rcon listen socket starting up using listen port 25575 ...`, then `Rcon is ready for client connections on 0.0.0.0:25575!` |
| 05:17:20.7 | Windows | TCP 25575 listening, owned by the server (PID 5420), on `0.0.0.0` |
| 05:17:43.6 | Overwatch | ready (game and query ports owned): **RCON listened about 24 s before the server was ready** |
| 05:17:57–05:20:50 | probe | the runs below |
| 05:21:25.5 | CLI | `stop` asked |
| 05:25:00.8 | Overwatch | `stopped_by_mosaic`, exit code 0, after-stop snapshot taken |

## 3. Findings

1. **It's Valve's Source RCON over TCP:** a packet is size, id, type, body and two NULs; the
   authentication request is type 3, a command type 2, and every answer type 2.
2. **The port opens during boot, before the server is ready,** and listens on **every interface**
   (`0.0.0.0`): anyone who can reach the machine can try a password. The firewall, not Conan, keeps
   it local.
3. **A right password** is answered `Authenticated.` with id 0, in about 0.4 s. **A wrong one** is
   answered `Authentication failed.` with id -1, and the server closes the connection.
4. **Four wrong passwords in about 45 s didn't lock the address out** (one, then three in a row):
   the right password was accepted at once after them. What `RconMaxKarma=60` counts isn't known;
   it wasn't reached. *Verify* before relying on more than this.
5. **A connection is held across commands:** one connection carried `ListPlayers`, `help` and
   `broadcast`; another stayed open through 120 s idle and answered the next command. The server
   closes it only when the client does (`LogRcon: Warning: Closing connection …`). This corrects
   the frozen app's note that Conan "answers then closes the connection".
6. **Two clients at once are accepted,** each authenticated and answered on its own.
7. **An answer's id is the id of the request before it on that connection,** never its own: after
   authenticating with id 1, the command sent as 2 was answered with id 1, the next (3) with 2; on a
   connection authenticated with 7, the first command came back as 7. **Answers can't be matched
   by id:** one command at a time per connection, each answer taken as the last command's.
8. **Each answer seen was one packet,** the largest 1,676 bytes (`help`), in 0.4 to 0.5 s.
9. **The server logs every command verbatim,** with the client's address (`LogRcon: Warning:
   Received Rcon: broadcast Mosaic RCON test, nobody listening, from PeerAddr: 127.0.0.1:64424`). It
   doesn't log the password.
10. **Answers seen:** `ListPlayers` with nobody on, its header line only:
    `Idx | Char name | Player name | User ID | Platform ID | Platform Name`. `broadcast <text>`:
    `Message has been broadcast.` (nobody was on to see it).
11. **`help` lists 27 commands,** two of them added by a mod (`totscript`, `totpop`, Tot!Admin):
    mods do add RCON commands (decision 4). As answered, usage lines verbatim:

| Command | Usage |
|---|---|
| `WhitelistPlayer` | Usage: whitelistplayer <userid\|platformid> |
| `validateallbuildings` | Usage: validateallbuildings |
| `UnWhitelistPlayer` | Usage: unwhitelistplayer <userid\|platformid> |
| `UnbanPlayer` | Usage: unbanplayer <userid\|platformid> |
| `totscript` | Call a Tot!Admin script. Script must have a command configured, and are called just like in the chat, without the slash. e.i: totscript command arg arg arg... |
| `totpop` | Send a pop notification into the current channel of the player and on the hud |
| `sql` | Usage: sql <query>. |
| `Shutdown` | Usage: shutdown |
| `SetServerSetting` | Usage: SetServerSetting <Setting Name> <Setting Value> |
| `restart` | Usage: restart |
| `netprofile` | Usage: netprofile (enable\|disable) |
| `memreportsilentevent` | Usage: memreportsilentevent (key) |
| `memreport` | Usage: memreport |
| `ListPlayers` | Usage: listplayers |
| `listbans` | Usage: listbans |
| `KickPlayer` | Usage: kickplayer (index\|name\|userid\|platformid\|player) <identification> <message> |
| `Help` | Usage: help "Optional command name filter". lists all available rcon commands. |
| `GetServerSetting` | Usage: GetServerSetting <Setting Name> |
| `GetLandOwner` | Usage: getlandowner <x> <y> |
| `exec` | Usage: exec (args) |
| `dumpticks` | Usage: dumpticks |
| `con` | Usage: con <id> <command> <args>. Where <id> is a valid online player ID or name#number, and <command> being a regular console command |
| `buildingquery` | Usage: buildingquery (list\|destroy) <owner id> <filters> |
| `BuildingDestroy` | Usage: buildingdestroy <building ids> |
| `BuildingContribution` | Usage: buildingcontribution <building id> |
| `broadcast` | Usage: broadcast <message> |
| `BanPlayer` | Usage: banplayer (index\|name\|userid\|platformid\|player) <identification> <message> |

12. **Among them, what could end the server or change the world while it runs:** `Shutdown`,
    `restart`, `sql <query>` (on the world's database), `SetServerSetting`, `exec`, `con` (a
    console command as a player), `BuildingDestroy`, `buildingquery … destroy`. None was sent.
    There's no `DoRestart` or `saveworld` in this list (the frozen app's cheat sheet named both).

## 4. Checked independently of the Overwatch

- **The stop was clean:** `stopped_by_mosaic` with exit code 0 after 3 min 35 s, and only
  `game_0.db` in `Saved\` (no `-wal` or `-shm`).
- **`Game.ini` after the run differed from the copy only in the two lines changed** (the server
  rewrote nothing else), and **was put back from the copy:** SHA-1 `1d619d7a…`, the same as before.
  The throwaway password's file was deleted.
- The mod list stays without `DungeonMasterToolsEnhanced`, as the user asked.

## 5. Not observed here

- What `RconMaxKarma` does, and when.
- A reply long enough to need several packets; an answer with players on.
- What `Shutdown`, `restart`, `sql`, `exec` and `con` do: never sent.
- Whether RCON stays up through a long uptime, and what a client sees when the server stops.

## Update 2026-11-22, later: Mosaic's own client against the server

The live check after A6 was built, approved by the user at the time ("Run the live", 07:20 UTC).
Same install, scratch `LOCALAPPDATA` and build of the uncommitted A6 work. Times UTC.

- **`set-rcon --enabled true`** (through the Overwatch, a throwaway password from a file) changed
  exactly the two lines of `[RconPlugin]` and nothing else; `Game.ini`'s copy SHA-1 `1d619d7a…`
  before. The snapshot said `enabled`, `password_set`, standing `waiting`, and never the password.
- **Start 07:21:04, ready 07:21:49.** The server's RCON listened at 07:21:23.8; the Overwatch
  connected once it was Running (07:21:55.2) and said `ready`; the status strip listed RCON `ok`.
- **Sent through the Overwatch:** `ListPlayers` (answered with the header line, nobody on) and a
  broadcast (`Message has been broadcast.`); the server logged both, verbatim, from one held
  connection. `shutdown` was refused `rcon_ends_server` and `sql select 1` unconfirmed
  `rcon_confirm_live_world`; neither reached the server (no `Received Rcon` line for them). The
  history held the two lines sent, with their answers.
- **The switch while running** was refused (`already_running`); `Game.ini` wasn't touched.
- **Stop 07:22:16, verified 07:24:19:** `stopped_by_mosaic`, exit code 0, after-stop snapshot; only
  `game_0.db` in `Saved\`. `Game.ini` put back from the copy, SHA-1 `1d619d7a…` again.
- **The password appears nowhere** in the journal or the memoir (searched for it, 0 matches), and
  its file was deleted.
- *Not observed:* a broadcast with characters outside ASCII (the window's warnings carry an em
  dash; this check sent a hyphen): how Conan shows UTF-8 in a broadcast is *verify*.

## Update 2026-11-23: the cheat sheet read from `help`, and the Logs screen's reads

Approved by the user ("Go ahead with what you need to do", 20:55 UTC). Same install and scratch
`LOCALAPPDATA`; RCON on with the user's own password, as they had set it. Start 20:57:01, ready
20:57:38; stop 20:58:01, `stopped_by_mosaic`, exit 0, at 20:59:28.

- **Once RCON connected, the Overwatch's one `help` gave a sheet of 25 commands:** the 27 of
  finding 11 less `Shutdown` and `restart`, in `help`'s order, with `sql`, `SetServerSetting`,
  `exec`, `con` and `BuildingDestroy` marked as acting on the live world.
- **`read-log --source server`** (the Logs screen's reads, from the CLI) gave the running server's
  `ConanSandbox.log` from about 160 KB before its end (729 lines, 163,051 characters, in pieces),
  marked live; after the stop, the same file, marked not being written.
- **`read-log --source steamcmd`** gave the install's SteamCMD's `logs\console_log.txt` (its last lines
  the start's update stage, `Unloading Steam API...`, `OK`), not being written.
- The four inis were byte-identical to their copies after the run; only `game_0.db` in `Saved\`.
