# Conan: a scuttle of a running server, and a restore (2026-11-18)

Step A3's live proof, approved by the user for this run (2026-11-18, 23:26 UTC). The Funcom DSL
test install, scuttled while Running, then restored from its last verified slot
(`docs/design/conan-lifecycle.md`, amendments of 2026-11-18, the emergency kill and Scuttle).
Times are UTC.

## 1. Setup

As `conan-hold-2026-11-18.md` §1: `target\debug\DLO.exe` from `cdd77e5` plus the uncommitted step
A3 work, started outside cargo with the same scratch `LOCALAPPDATA`, ports 7787/27025, RCON off.
Before the start: nothing running, the world 761,856 bytes, SHA-1 `2e016024…`, `integrity_check`
ok on a copy (145 / 90 / 314 rows), the same bytes as the slot `after-stop 2026-11-18T22-06-15Z`.

## 2. What happened

| Time | Source | Event |
|---|---|---|
| 23:30:54.47 | Overwatch | server 9024 created; ready on 7787/27025 |
| 23:31:00.70 | server | its boot backup, `game_0_backup_1.db` |
| 23:31:30 | CLI | a first `scuttle` refused, `force_target_changed`: the request's creation time had been reformatted by the shell that passed it (PowerShell's `ConvertFrom-Json` turns ISO strings into dates). Nothing was touched; the server ran on. The Overwatch's refusal is the guard working. |
| 23:31:58.98 | Overwatch | `scuttle_requested`: TerminateProcess accepted for 9024 |
| 23:32:00.06 | Overwatch | `run_exited`: Stopped (unverified), reason `scuttled`, exit code 1, not recoverable, no crash record, no after-stop snapshot |
| 23:32:00.10 | Overwatch | `conan_backups_archived`: the new boot backup |
| 23:32:22.63 | CLI | `mount --slot "after-stop 2026-11-18T22-06-15Z" --accept-damaged-world` |
| 23:32:22.80 | Overwatch | `mount_done`; `restore_offer_closed`, `{"restored": "slot after-stop 2026-11-18T22-06-15Z"}` |

The scuttle took 1.3 s from the request to the exit's classification. The snapshot showed
`last_exit.restore_offer` "open" and `can.dismiss_restore` allowed until the mount, then
`{"restored": …}` and `no_restore_offer`.

## 3. Checked independently of the Overwatch

- **The scuttle ended the server and saved nothing more:** no process ran from the install after
  it. The world was left as a kill leaves it: `game_0.db` 745,472 bytes with a 745,752-byte
  `-wal` and a `-shm` beside it. A copy of the world with its `-wal` passed `integrity_check`
  with the same row counts; as `CLAUDE.md` §4 says, that proves the file sound, not the game state.
- **The restore put the slot's world in place:** afterwards `game_0.db` is 761,856 bytes, SHA-1
  `2e016024…`, the same as the slot and as the world before the run; no `-wal` or `-shm` beside it.
- **The scuttled world is kept:** moved into `before-mount 2026-11-18T23-32-22Z`, its `-wal`
  folded into one `game_0.db`, its check sound.
- **The restore list** (`slots`) held eight of Conan's backups, the eight archived copies, and
  the two after-stop slots, each with its time.

## 4. Found, and fixed in the slice

- **For about a second between the scuttle and the exit, the state read Unknown
  (`stop_delivery_unconfirmed`).** A force records no `WM_CLOSE` post, so a look made while the
  dying process still existed took the stop for an undelivered one. With the process's control
  window still standing at that look, the same rule would have withdrawn the stop record, and
  the exit would then have been classed Crashed, losing `scuttled` and the restore offer. The
  run here was past its window, so only the label was wrong. This was so for Force before Scuttle
  existed; Scuttle makes it likely, since it ends servers that have a window. **Fixed:** a stop
  whose force or scuttle Windows accepted is Stopping until the run exits, window or none, and is
  never withdrawn (`reckoning.rs`, `living`; test
  `a_confirmed_force_or_scuttle_is_stopping_until_the_run_exits_and_is_never_withdrawn`). Not yet
  observed live with the fix.

## 5. Not observed here

- The window's Scuttle control, confirm and restore panel against this server: the commands went
  through the CLI. The window was built and type-checked; its list is tested on Node.
- A scuttle during a stop already saving: stand-in proof only (`tests/scuttle.rs`).
- Whether Conan applies the scuttled world's `-wal` in full at a next boot (that world was
  replaced, so it was never booted).
