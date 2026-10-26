# Evidence: the manager's mutex and pipe, as Windows enforces them (2026-10-25)

Slice 2.1. `gui-plumbing.md` §1 marked the pipe's access list *verify at implementation*.
These are observations on this machine (Windows 11 Home 10.0.26200, a non-elevated
administrator-group user, the Server service running). They come from the tests in
`games/conan/manager/tests/serve.rs` and from read-only probes. No game server was involved.

## Findings

1. **A non-elevated user can create a `Global\` mutex.** Creating
   `Global\Mosaic-probe-<pid>` succeeded, and a second open found the existing one
   (`[System.Threading.Mutex]` probe). So the one-manager claim works across logon sessions
   without elevation.
2. **The claim is released when the manager is killed.** After `TerminateProcess` on a
   running `serve`, a new `serve` for the same install succeeded, and `status` stopped
   reporting the mutex (`a_killed_manager_releases_its_claim`, plus a manual run).
3. **A second manager is refused, even through a junction to the same folder:**
   `error[manager_already_running]`, exit 1. The mutex is keyed on the final path.
4. **The pipe's access list, read back from Windows, is `D:P(A;;FA;;;<user SID>)`:**
   protected (inherits nothing), one entry, full access for the current user and no one
   else. It was requested as `GA` (generic all); Windows reports the file-specific
   equivalent, `FA`.
5. **Remote clients can't reach the manager's pipe, for two independent reasons:**

   | Pipe name | Local `\\.\pipe\…` | `\\localhost\pipe\…` | `\\?\UNC\localhost\pipe\…` |
   |---|---|---|---|
   | plain, remote clients accepted | opens | opens | opens |
   | plain, `PIPE_REJECT_REMOTE_CLIENTS` | opens | refused, error 5 (access denied) | refused |
   | manager-style (`…-C:/path`), remote accepted | opens | error 161 (invalid path) | error 2 (not found) |

   - **The name:** a manager's pipe name contains the drive's `:` and `/`, and can't be
     addressed over the file share in either form.
   - **The flag:** the switchboard creates every instance with `PIPE_REJECT_REMOTE_CLIENTS`,
     which refuses a remote client even when the name is reachable.
   - Each was checked against a control that proves the path works.
6. **Tokio's named-pipe server rejects remote clients by default.** A control pipe needed
   `reject_remote_clients(false)` to be reachable over the share at all.
7. **Without a spare listening instance, a client can see "all pipe instances are busy"
   (error 231)** while the switchboard hands one instance to a new connection and creates
   the next. It was seen in 2 of the first ~8 test runs. With a second instance always
   listening, 30 consecutive runs were clean.
   - **Updated 2026-10-25 (2.2 review):** the spare doesn't cover a burst. In
     `silent_connections_lose_their_slots_at_the_handshake_deadline`, sixteen raw opens in a
     row (each retrying 231) followed at once by `Client::connect` saw the client get
     `pipe_busy` (231) instead of `manager_busy` in 7 of 15 runs, and 6 of 15 with the test's
     original hand-built runtime. Method: `cargo test -p mosaic-conan --test serve
     silent_connections`, run 15 times in each form on this machine. The 17th open arrives
     before the switchboard has replaced both instances. Single opens were not re-measured.
   - **Updated 2026-10-25, later (2.2 review):** with the core client retrying 231
     (`client::open_pipe`, at most 100 tries 10 ms apart), the same test passed 119 of 120
     runs (60 alone, 60 within the whole `serve` suite), with no `pipe_busy`. The one
     failure was a different race, finding 9.
8. **A pipe name another process already holds is refused, not shared.** With a pipe of the
   manager's name created first by another process, `serve` exits 1 with
   `error[pipe_unavailable]`, because its first instance demands
   `FILE_FLAG_FIRST_PIPE_INSTANCE` (`a_manager_refuses_a_pipe_name_another_process_already_holds`).
9. **A server that writes a message and closes leaves the message readable, but the client's
   writes then fail with error 232** ("the pipe is being closed"), once the close has taken
   effect (2026-10-25, 2.2 review). A manager at its client limit does exactly this: it
   writes `manager_busy` and closes. A client that sends its hello afterwards sees the write
   fail first, and the old client reported `transport` there (1 of 120 runs of
   `silent_connections_lose_their_slots_at_the_handshake_deadline`). Method: an in-process
   server pipe writes a refusal and is dropped. A client write made right away succeeded in
   20 of 20 tries; after a 50 ms pause it failed with 232 in 20 of 20, and the refusal was
   read in all 40. The tests in `core/src/conduit/client.rs`
   (`a_closed_server_s_last_message_is_still_readable_after_writes_fail`,
   `a_refusal_sent_before_the_hello_arrives_is_reported_not_a_transport_error`) hold it, and
   the second fails with `transport` against the old client.

## Not yet observed

- A manager running **elevated** with a non-elevated client, or the reverse. The pipe has no
  explicit integrity label, so Windows' default mandatory policy applies; untested.
  - **Updated 2026-10-25:** no longer needed for the manager. It now refuses to run elevated
    before it creates its pipe (`conan-lifecycle.md`, amendment of 2026-10-25, elevation),
    so an elevated manager's pipe never exists. How Windows labels a pipe an elevated
    process creates stays unobserved. Observed here instead: this machine's shell runs at
    Medium integrity (`whoami /groups` lists `S-1-16-8192`), and the manager's elevation
    check (`os::security::is_elevated`) agrees with `whoami` in
    `elevation_agrees_with_windows_own_report`.
  - **Observed 2026-10-25, later (user approved one UAC prompt):** `serve` started from an
    elevated PowerShell (`whoami` there: `S-1-16-12288`, High) against a throwaway install
    in the session scratchpad (an empty stub file; no game server) exited 1 with
    `error[manager_elevated]` on stderr and nothing on stdout, so it never announced a pipe.
    Right after, an unelevated `serve` on the same install started and announced its pipe,
    so the refused run had left no claim behind. Script: the session scratchpad's
    `elevated\run-elevated-serve.ps1`, run with `Start-Process -Verb RunAs`.
- Stopping `serve` with **Ctrl+C or by closing its console** (the clean exit paths). Only a
  kill was tested; a kill is the harsher case for the claim.
  - **Observed 2026-10-25:** both exit cleanly. `serve` was hosted in a pseudo console
    (`CreatePseudoConsole`), so the events were Windows' real ones and no window opened.
    Typing `\x03` into it gave `CTRL_C_EVENT`; `ClosePseudoConsole` gave
    `CTRL_CLOSE_EVENT`. Each time `serve` exited 0, its claim was gone (`mutex::exists`
    false), and its pipe was gone (`manager_not_running`). After Ctrl+C it also logged
    `stopping on Ctrl+C` and `released`; after a close its console no longer exists to show
    output. 15 of 15 runs of `tests/serve_exit.rs` passed. With the manager's close listener
    removed, the close test failed with exit code `0xC000013A` (Windows ended it), so the
    test catches a manager that doesn't handle the close.
  - **Two hosting facts found on the way:** a pseudo-console child takes its parent's
    standard handles when they're redirected (as under `cargo test`) unless
    `STARTF_USESTDHANDLES` is set with empty handles, and it inherits its parent's "ignore
    Ctrl+C" flag, which this test environment had set; until the test cleared it
    (`SetConsoleCtrlHandler(NULL, FALSE)`), the typed Ctrl+C never reached the manager.
    Neither changes the manager.
