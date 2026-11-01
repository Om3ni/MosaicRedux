# Evidence: slice 2.4 CLI over the manager pipe (2026-10-26)

The CLI is the `mosaic-conan.exe` binary in this worktree. In the stand-in test, the manager and server in
`games/conan/manager/tests/cli.rs` are separate processes; the server is the repository's
stand-in, installed in a scratch folder. Its manager records are under a scratch
`LOCALAPPDATA`, not the user's data folder. No real Conan server was touched in that run.

## Observed with the stand-in

`cargo test -p mosaic-conan --test cli` passed. The test ran the actual CLI for each
command and parsed its stdout, then checked:

1. `status` with a running server and no manager exits 1 with `manager_not_running` and
   no snapshot. It does not infer Stopped or Running on its own.
2. After `serve` reconciles, `status` reports Foreign with the stand-in server's PID,
   creation time and `can.adopt.allowed = true`.
3. `adopt` with that PID but a different creation time exits 1 with
   `adopt_target_changed`; the manager remains Foreign.
4. `adopt` with the exact two values printed in the snapshot returns the manager's
   adopted identity. The next manager snapshot becomes Running.
5. Killing the manager makes `status` report `manager_not_running`. Restarting `serve`
   under the same still-running server produces Running with the same PID and
   `origin = adopted`, without another Adopt or a server relaunch.

`tools\gate.bat` passed: layer, helper and binding checks; their planted fixtures;
Clippy; all Rust tests; Svelte check; and toolchain fixtures. `git diff --check` found
no whitespace errors. The first gate run failed because the new integration-test file
lacked the repository's `#![cfg(test)]` marker; adding it made the complete gate pass.

## Still to verify

At the initial gate, a live-server smoke test of this **CLI path** had not run. Slice 2.3's live test
(`conan-reckoning-smoke-2026-10-25.md`) used a PowerShell pipe client and already
observed Foreign → Adopt → Running → manager reattach with the user's server. The new
CLI needs the same check against that server, with fresh approval for any manager
start, kill or restart under it (`CLAUDE.md` §3–4, §10).

## Updated 2026-10-26: live CLI smoke test

The user approved this occurrence. One Conan server from the Funcom DSL install was
running (Shipping PID 31360), and no Mosaic manager was running. The test used the
worktree's `target\debug\mosaic-conan.exe`, a fresh scratch `LOCALAPPDATA`, and only
started and killed Mosaic manager processes. It did not start, stop, signal or change
the Conan server or its files.

The first attempt reached Foreign. Its PowerShell harness then used `ConvertFrom-Json`
without `-DateKind String`; PowerShell changed the snapshot's creation-time string
when it converted it back to text. CLI Adopt returned `adopt_target_changed`, as the
manager must. The harness stopped its manager. This was a test-harness error, not an
adoption or server failure.

With the timestamp preserved exactly (`ConvertFrom-Json -DateKind String`), the same
approved smoke test passed:

| Step | Observed |
|---|---|
| First manager started | CLI `status`: Foreign, server PID 31360, Adopt allowed |
| CLI `adopt` with snapshot PID + exact creation string | reply matched both; CLI `status` became Running, origin `adopted` |
| First manager killed | the same server process and creation time remained |
| Second manager started on the same scratch records | CLI `status`: Running, same PID and creation time, origin `adopted`, without another Adopt |
| Cleanup | second manager stopped; server PID 31360 still running; no Mosaic manager left |

The scratch manager records and redirected manager logs remain under the test's
temporary folder; the user's normal `%LOCALAPPDATA%\Mosaic` records were not used.

## Updated 2026-10-26, later: that server's end

The server this smoke test left running (Shipping PID 31360) later ended **uncleanly**, by
something other than Mosaic: its `ConanSandbox.log` stops at a status report at 05:47:54 UTC
with no `Log file closed`, and `game_0.db-wal`/`-shm` were left beside the world. The cause is
not known. Found before the live stop test (`conan-live-stop-2026-10-26.md`).
