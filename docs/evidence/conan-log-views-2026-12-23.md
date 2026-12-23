# Conan: the server log's join, leave, chat, mod and error lines, and ToT Chat's own file (2026-12-23)

Observed on the Funcom DSL test install (Enhanced client and server, engine 5.8.2, live's 70 mods,
ToT Chat loaded), with the user joining from the same PC. The server was started by Funcom's
launcher, which doesn't change what the server writes to its own log. Read-only: the server log
`ConanSandbox\Saved\Logs\ConanSandbox.log` and ToT's cache file, read with a throwaway parser.
Names, Steam IDs and IPs are masked below as `<name>`, `<steam id>`, `<ip>`.

Why: Funcom's launcher shows the server log split into Errors, Players, Chat and Mods tabs (the
user's screenshots, 2026-12-23). Mosaic's Logs screen is getting the same views, and their filters
are taken from these lines, not guessed.

## 1. Join and leave

A join, 11:04:18–11:04:23 UTC:

```
LogNet: NotifyAcceptingConnection accepted from: <ip>:<port>
LogNet: Login request: userId: STEAM:<steam id> platform: Fls
LogNet: Join requested
Login: Display: [FunCombat_PlayerController_C_…] User [<hex id>] logged in.
LogNet: Join succeeded: <name>#<number>
```

A leave, 11:12:41 UTC:

```
LogNet: UNetConnection::Close: [UNetConnection] RemoteAddr: <ip>:<port>, …
LogNet: Player disconnected: <name>#<number>
```

`Join succeeded:` and `Player disconnected:` carry the player's platform name (`<name>#<number>`),
not the character's name. Each line starts with the server's own `[YYYY.MM.DD-HH.MM.SS:mmm][frame]`
stamp, in UTC.

## 2. Vanilla chat

Three messages typed in the game's own chat window, local and global, 11:11:07–11:11:22 UTC:

```
ChatWindow: Character <character name> (uid <n>, player <steam id>) said: <text>
```

**The line doesn't say which channel** (local or global): both look the same. Funcom's launcher's
Chat tab showed none of the three, though they are in the log.

## 3. ToT Chat is not in the server log

Messages typed in ToT Chat's window ("Not catching anything", the user) left no line in the server
log: from 11:05 to 11:10 the log has only `LogNet`, `LogServerStats` and `ConanSandbox` lines.

ToT keeps its chat in its own save file, written as messages arrive (written 06:12:41 local, the
second of the user's leave):

```
ConanSandbox\Saved\SaveGames\TotChatV2\Cache\<32 hex>\Channel_0_<channel>.sav
```

The install had two such folders: `2099CA56…` (last written 2026-10-29, saved by engine branch
`++exiles+release`) and `D101BC41…` (written today, `++exilesenhanced+legacy_fls`). One file in
each; `<channel>` matched the `Channel` field of every message in it (203 and 52).
*Verify:* what names the folder (a world, a server, a ToT install) and what the `0` in the file name is.

## 4. ToT's file format

An Unreal save file (`GVAS`), the engine 5 layout:

- Header: `GVAS`, save-game version 3, package versions 524 / 1018, engine 5.8.2 and its branch,
  custom-version format 3 with 99 entries (20 bytes each), the save class
  `/Game/Mods/TotChat/Types/Tot_Save_ChatCache.Tot_Save_ChatCache_C`, then **one zero byte**.
- Properties in the engine 5.4+ tag form: name, a **type-name tree** (name, count of parameters,
  the parameters), an `int32` size, a flags byte (`0x08` on the `Guid` struct), then the value.
  The list ends with the name `None`; 4 zero bytes follow it.
- One property, `Cache`: an array of `Tot_S_ChatMessageCache` structs, **oldest first**, each:

| Field (name prefix) | Type | Seen |
|---|---|---|
| `Guid_2_…` | Guid struct | 16 bytes |
| `Sender_7_…` | Int64 | 0 for the server's own notices; the character's `uid` (the same number as the `ChatWindow` line's) for a player |
| `Channel_8_…` | Int64 | the file's channel |
| `Recipient_9_…` | Int64 | 0 |
| `Headers_22_…` | `Tot_S_ChatHeader`: `Keys_4_…` (Name array), `Values_7_…` (String array) | a notice: `PrintLevel`, `PopNotification`; a player's message: `Mentions`, `RoleKey`, `RoleName`, `RoleColor`, `SenderName` (the character's name) |
| `Content_18_…` | String | the text: a message, or a notice such as `<name> joined the server` / `<name> left the server` |
| `Edited_21_…` | String | empty in every message seen |

**No time is stored with a message.** The order is the only time ToT's file gives. The two files
held 28 and 144 messages. *Verify:* whether ToT trims the cache, and at what length.

## 5. Mods and errors

Mounting, in the same log (one run, 7,768 lines):
- `LogPakFile: Display: Mounted Pak file '…'` and `Mounted IoStore container "…"`: 70 each, one per mod.
- `LogModManager:` (754 lines, plus 575 `Warning`s: mostly `Mod '<title>' (<folder>) imports missing package …`)
  and `LogModController:` (1,153, plus 23 `Error`s). Funcom's Mods tab shows these lines.

Errors: 556 lines carry the `Error:` verbosity after their category (`LogStreaming`, `SpawnTable`,
`NPC`, `ItemInventory`, `LogModController`, …); no `Fatal:` line. The 678 `LoadErrors:` lines are a
category, not a verbosity. Funcom's Errors tab was empty on the same run, so its filter is something
else (unknown).

## 6. The client keeps its own ToT cache too (checked 11:20 UTC)

The user asked whether ToT's chat is kept per client, not by the server. Both keep one:
- **The server** (the dedicated install's `Saved`, written by `ConanSandboxServer`): `Channel_0_52.sav`
  only, in folder `D101BC41…`.
- **The game client** (`D:\Steam\steamapps\common\Conan Exiles\ConanSandbox\Saved\SaveGames\TotChatV2\Cache`):
  files named `Channel_<n>_<channel>.sav` with `<n>` the player's character uid (176, the
  `ChatWindow` line's uid), several channels per folder: for the same folder `D101BC41…`, channels
  52, 53 and 221, all written 06:12:41 local, at the leave. Other folders hold other servers' caches.

So the `0` in the server's file name is most likely "the server" where the client writes its own uid,
and the server held only channel 52 while the client held 52, 53 and 221. *Verify:* which channel is
global, local or private, and whether the server ever writes a channel other than the public one.
