# The frozen app's quit killed a Mosaic-managed server (2026-11-19)

Observed on the DSL test install (ports 7787/27025) while the Conan window, its Overwatch and the
frozen PZ app (old repo, tag `pz-frozen`) were all open. Method: the Overwatch's journal, the
server's log, the frozen app's source (read only).

1. **The Overwatch's stop began normally.** 02:08:54Z `stop_requested` (`WM_CLOSE` posted to the
   control window); 02:08:55Z `stop_acknowledged` (control window gone).
2. **The server's log stops 3 s later** (last line 02:08:57Z, mid-teardown), with no
   `Log file closed`.
3. **The process exited at 02:09:25Z with exit code 1,** 31 s after the stop; clean stops of this
   server have taken 68 s to 5 min 23 s (`conan-automation.md` §3). `game_0.db-wal` was left. The
   Overwatch classified it `stopped_unverified`, reason `exit_code_nonzero`, no snapshot; the
   check of the world on a copy passed, which proves nothing about game state (`CLAUDE.md` §4).
4. **The user's account:** the frozen app was open, and closing it shut the server down.
5. **The frozen app's quit** (`src-tauri/src/commands.rs`, `quit_app`): with "Stop server & quit"
   it runs `graceful_stop`, which for Conan is RCON `SaveWorld` (RCON was off here) and
   `taskkill /F` by image name (`CLAUDE.md` §9). That kills every Conan server on the PC, whoever
   manages it. Exit code 1 fits a forced termination.

Conclusion: the frozen app's Stop/quit is a live hazard to any Conan server on this PC, not only
its own, until its `conan_exiles` entry is removed at cutover (`CLAUDE.md` §9). Which of the
quit prompt's buttons was pressed isn't recorded; *verify* with the user if it matters.
