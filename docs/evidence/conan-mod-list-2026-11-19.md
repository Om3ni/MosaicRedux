# Step A4.1's live proof: the mod list edited while the server runs (2026-11-19)

Approved by the user at the time ("You've approval to run what you need on the DSL"). The DSL
test install (`...\Downloads\DedicatedServerLauncher\ConanExilesDedicatedServer`, build 26672347,
ports 7787/27025), its Overwatch keeping records in a scratch `LOCALAPPDATA`. Driven through the
Overwatch's command line (`DLO.exe status`, `start`, `set-mod-list`, `restart`, `stop`); times are
the journal's, UTC.

| # | What was done or seen | Evidence |
|---|---|---|
| 1 | Stopped, seven lines (one Local cook, six Workshop), every file readable; `applies: now`. The file's SHA-1, `140cd0a3…`, was the snapshot's `base`. | `status`; `Get-FileHash` |
| 2 | Started: Running at 10:50:18 (28 s). | `start_done` |
| 3 | The last two lines swapped and sent while Running: **queued** (`written: false`), `mod_list_queued` 10:50:34, the snapshot's `pending` showing the new order, **the file's hash unchanged**. | `set-mod-list`; journal; `Get-FileHash` |
| 4 | The Overwatch was ended and started again under the running server: it **reattached** (Running, origin `spawned`), the queued edit was still there (the docket is on disk), and every line read **mounted**. | `status` after the restart |
| 5 | Restart: `stop_requested` 10:52:02, `run_exited` `stopped_by_mosaic`, exit code 0, 10:55:25 (3 min 23 s); the after-stop snapshot; `restart_stopped`; **then `mod_list_written`** (the replaced file kept in the data folder); then `preflight` clear and the start at 10:55:26; Running 10:55:52. The old run's log holds `Log file closed`. | journal; the rotated log |
| 6 | The new boot mounted the mods in the new order (`TotAdmin` before `TotChat`). | `mounted successfully from` lines |
| 7 | The original list queued back while Running, then a verified stop (86 s): the file is **byte-identical** to the original (SHA-1 `140cd0a3…`), so the writer's format (CRLF, no BOM, final newline) matches what the file held. | `set-mod-list`; `stop`; `Get-FileHash` |

Found on the way: build 26672347 no longer writes the mount line the Overwatch read, so it saw no
mounts until the reader was fixed (`conan-mods.md`, update of 2026-11-19). The fix was in place
from step 4 on.

Not covered here: a conflict (a hand edit while an edit waits) and a discard, which the
end-to-end tests cover against a stand-in server (`tests/outfitting.rs`); the window's Mods
screen itself, which the user is to try.

## Updated 2026-11-20: a Workshop mod added by its link, downloaded while stopped

Approved by the user ("any random mod off steam will work"). The DSL install, stopped. The mod:
"Pickup+", Workshop item 864199675 (1,367,081 bytes, app 440900), chosen for its size.

| Time (UTC) | What happened |
|---|---|
| 22:46:54 | `add-workshop-mod --link https://steamcommunity.com/sharedfiles/filedetails/?id=864199675`: Steam confirmed it (found, app 440900); its folder wasn't in the install, so the install's own SteamCMD was started detached, on record first (`workshop_mod_downloading`). State **Updating**. |
| 22:46:59 | SteamCMD gone (5 s); the item's manifest showed the content Steam named; its one `.pak`, `steamapps\workshop\content\440900\864199675\Pickup+.pak`, was appended as line 8 (`mod_list_written`, the old file kept, then `workshop_mod_added`). State Stopped. |
| 22:47:07 | The original list set back from its saved copy: byte-identical (SHA-1 `140cd0a3…`). The downloaded item stays in the install's Workshop folder. |

Seen: the new line's picture isn't known until the next update check reads Steam's answer for it;
the name shown meanwhile is its file's stem.
