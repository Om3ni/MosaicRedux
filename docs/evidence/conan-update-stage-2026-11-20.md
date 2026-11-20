# Step A4.2c's live proof: a start's update stage on the DSL install (2026-11-20)

Approved by the user at the time ("Go ahead"). The DSL test install (build 26672347, Enhanced,
ports 7787/27025, six Workshop lines and one Local line), its Overwatch keeping records in a
scratch `LOCALAPPDATA`, its own SteamCMD (Valve-signed) in that data folder. Times are the
journal's, UTC.

## 1. A start with nothing new: check, validate, verify, spawn

| Time | What happened |
|---|---|
| 03:05:24 | The Overwatch's own check at its start: up to date (26672347), six Workshop items answered. |
| 03:05:38 | `start` through the CLI: preflight clear, `start_requested`, stage `checking`, a check. |
| 03:05:41 | Check done (3.1 s): nothing found, so **no before-update slot**. Stage `updating`, SteamCMD created suspended, recorded, resumed (`steamcmd_started`, 6 Workshop items, no server update). State **Updating**. |
| 03:05:50 | SteamCMD gone (8.4 s); stage `verifying`; `update_verified` (the manifests: the server build and each item's content id). Then the spawn, as before. |
| 03:06:21 | Running. The whole start took 44 s, of which the update stage added about 12 s (3 s check, 8 s validate). |

## 2. The Overwatch ended the moment SteamCMD started

The server was stopped cleanly first (72 s, `stopped_by_mosaic`). Then a start, and the
Overwatch and its window were ended at the journal's `steamcmd_started` (03:08:06).

- **SteamCMD survived the Overwatch** (still running a second later): it's spawned detached
  (`conan-recovery.md` §4.6, test 8).
- The window was reopened, which started a new Overwatch. By its first look (03:08:18) that
  SteamCMD had already exited; the new Overwatch verified the update from the manifests and
  ended the start **interrupted**, never spawned: "the Overwatch was lost during the start's
  update; the update verified, and Start is offered" (D6). State Stopped, Start allowed.
- **Not seen:** a new Overwatch finding the recorded SteamCMD *still running*. A validate of six
  current items takes 8 s; a real download would show it.
- **Found and fixed:** the new Overwatch's own check at its start would have run a second
  SteamCMD while a start's SteamCMD might still be running. A check now waits for a start's
  update on record (`steamcmd_busy`).
