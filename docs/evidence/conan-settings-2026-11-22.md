# Conan: Home's settings written and queued on the DSL test install (2026-11-22)

Step A7.1's live proof (`docs/design/conan-config.md`, A7 opening of 2026-11-22, item 7), approved by
the user at the time ("Yes", 16:48 UTC). The DSL test install, ports 7787/27025, the uncommitted A7.1
build, the scratch `LOCALAPPDATA` of every live proof. Times UTC. Server build 26672347.

## 1. Before the run

- **The user had already used the new Home form** a minute earlier (16:47:23–16:48:13): the journal
  records `setting_written` for `rcon_password` and `rcon_enabled` ("asked for while stopped") and
  `launch_settings_written` with max players 2. So the files backed up hold the user's own RCON switch
  and password, and their max players.
- Backed up: `Game.ini`, `ServerSettings.ini`, `Engine.ini`, `Input.ini` and the quarters'
  `settings.json` (SHA-1 `d5c6a05e…`, `8b90ec0c…`, `c82cbe65…`, `6fe6a394…`, `29297505…`).
- While Stopped, by hand: `ServerSettings.ini`'s `PlayerXPRateMultiplier=1` set to `0.5`, the one line
  changed. Through the Overwatch: RCON on with a throwaway password (`set-rcon`), and max players 40
  (`set-launch`).

## 2. What happened

| Time | Source | Event |
|---|---|---|
| 16:51:50 | CLI | `start` |
| 16:52:08.7 | server | `Rcon is ready for client connections on 0.0.0.0:25575!` |
| 16:52:31 | server | `LogInit: Command Line: -Port=7787 -QueryPort=27025 -MaxPlayers=40`; the startup report: `Region=1 MaxPlayers=40` |
| 16:52:44.7 | Overwatch | `set-setting region 0` and `server_name "Vivarium-Dev (Mosaic test)"`: both `setting_queued`; the files untouched |
| 16:52:45.3 | RCON | `SetServerSetting serverRegion 2` (confirmed, a live-world line), answered `Setting serverRegion to 2` |
| 16:52:47 | file | `ServerSettings.ini` still `serverRegion=1`, its last write 16:51:17 (before the start) |
| 16:52:58 | CLI | `stop` |
| 16:54:40.63 | server | `Log file closed`; `Game.ini` and `Input.ini` written at the same instant |
| 16:54:41.67 | Overwatch | `run_exited`, `stopped_by_mosaic`, exit code 0 |
| 16:54:41.96 | Overwatch | `setting_written` region, then server_name, "queued, at the stop" |

## 3. Findings

1. **`-MaxPlayers=` is honoured,** passed only because the setting was set: the startup report says
   `MaxPlayers=40` (`conan-essentials-2026-11-19.md` §2 item 2 answered for the argument).
2. **Edits made while running wait, and land at the stop.** Neither file changed while the server ran;
   both edits were written 0.3 s after the exit was classified, each changing its one line. Nothing else
   differed from the copies but the lines asked for.
3. **RCON's `SetServerSetting` doesn't write the file,** at the time or at the exit: `serverRegion`
   stayed `1` through the run, and the queued `0` found its base and was written, no conflict. So it
   isn't the in-game admin panel's path, which writes at once (`conan-config-writes.md` T2), and it
   can't stand in for an in-game change. **The conflict path is proven only by the stand-in test**
   (`tests/settings.rs`), not on a real server. What `SetServerSetting` changes, and for how long, is
   *verify*.
4. **`0.5` typed into the file while Stopped was still `0.5` after the clean exit.** The exit wrote
   `Game.ini` and `Input.ini` at `Log file closed`; whether it also wrote `ServerSettings.ini` can't be
   told from this run, since the Overwatch wrote that file a second later (changing only the
   `serverRegion` line). Either way, `0.5` didn't become `0.50000006` here. **R2's class B is still
   only inferred** from values the in-game panel wrote (T2), never seen made from a value on disk.
5. **The window's own save works on the real install:** the user's 16:47 save wrote the RCON password,
   then the switch, and Mosaic's settings, each journaled by name, never by value.

## 4. Afterwards

- The stop was clean (`stopped_by_mosaic`, exit 0, only `game_0.db` in `Saved\`).
- All four inis and `settings.json` put back from the copies: SHA-1s as in §1, so the user's own RCON
  switch, password and max players are back as they set them. Nothing left queued.
- The throwaway password appears nowhere in the journal or the memoir, and its file was deleted.

## Update 2026-12-01: the in-game admin panel on the real server

Run by the user, who started and stopped the server and made the in-game changes (2026-12-01, from
03:55 UTC). The DSL test install, ports 7787/27025, the Overwatch of `944b420` (this time under the
user's own `LOCALAPPDATA`, since the user opened the window). Times UTC. The five inis were copied
first and `ServerSettings.ini` put back from its copy afterwards; all five SHA-1s match the copies.

- **The panel has no Region,** so a real conflict can't be made with the settings Home queues today:
  of them, only PvP is in the panel, and a two-valued setting can't disagree with a queued edit. The
  queued Region edit was dropped (`setting_edit_dropped`).
- **The panel writes at once, while the server runs:** after the user set PvP on and Player XP Rate
  Multiplier to 0.5, `ServerSettings.ini` held `PVPEnabled=True` and `PlayerXPRateMultiplier=0.5`
  (04:09:59), the only lines changed; `Engine.ini` was rewritten at the same instant with the same
  content (confirms `conan-config-writes.md` T2).
- **A queued edit the server already made is settled as such:** `pvp` was queued `True` at 04:08:07
  (base `False`); the stop (WM_CLOSE 04:10:29, `stopped_by_mosaic`, exit 0, 04:13:01.98, only
  `game_0.db` in `Saved\`) was followed by `setting_already_there` for `pvp` at 04:13:02.25, and
  nothing written.
- **The exit rewrote all four of the server's inis** at 04:13:01 (`DedicatedServerLauncher.ini`
  untouched), each with the same content as before the exit; **`0.5` stayed `0.5`** in the panel's
  write and through the exit. R2's class B (`0.5` → `0.50000006`) is still not seen; `0.5` is exact
  in float32, so a value that isn't (such as `0.3`) is the one to try. *Verify.*
- *Still not observed:* a conflict on the real server (it needs a setting both the panel and Mosaic
  can change with more than two values: A7.2 brings the panel's numbers).
