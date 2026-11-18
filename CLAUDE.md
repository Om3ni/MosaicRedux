# Mosaic — engineering rules

Mosaic is a personal, multi-game dedicated-server manager that can also launch game clients.
It is not a Steam replacement. Each game ships a headless **Overwatch** (its manager process;
Conan's is `DLO.exe`, Dev Launch Overwatch) and its own **GUI**; the **Hub** launches GUIs and
shows live status (`MOSAIC-PLAN.md` §1).

**Who owns what:**
- **This file:** the non-negotiable invariants and the lessons that are expensive to learn
  twice. Its rules apply to every agent; the filename is historical.
- **`AGENTS.md`:** how every agent works here. Claude loads it with this file:
  @AGENTS.md
- **`MOSAIC-PLAN.md` + `docs/design/`:** the architecture. A doc marked **LOCKED** is decided.
- **`docs/evidence/`:** observed facts, with method and date.
- **`README.md`** (written with the first build): commands and the release procedure.
- **`TODO.md`:** the one list of known debt.

Do not copy Project Zomboid mod-engine restrictions (Kahlua, `pcall` policy) into this
application. They belong to Requiem of the Dead.

---

## Working is not good

Working means it was hacked into shape. **Good is the mark of success.** Plan contracts and
ownership before implementing. A feature that appears to work but has hidden failure paths,
unsafe defaults, duplicated policy or unverified lifecycle behaviour is not finished.

**We fix debt. We do not accumulate it.**
- **Debt you create is forbidden outright:** a second copy of a helper, a silent fallback
  standing in for a decision, a TODO holding a place where a contract belongs, a baseline
  raised to admit a hack.
- **Debt you encounter goes in `TODO.md`** before the slice closes: one line, what and where,
  and which slice found it. Not a code comment, not chat. Never fixed opportunistically
  inside an unrelated slice.
- **Paid debt is struck through** (`~~like this~~`), never deleted. The crossed-off line is
  the record that it was real and is gone.
- **Raising a ratchet** is legitimate only to admit debt the tooling has just learned to
  *see*, never debt you just wrote. The reason goes in the baseline file, and the debt goes
  in `TODO.md`.

## The unattended server is the target

**A feature is finished when it works against a real dedicated server with every window
closed, operated by you at 2 am.** A server that only behaves while someone watches the GUI
is not managed. Three questions catch most of it:

- **What happens with every window closed?** If the answer needs a GUI, it's in the wrong
  process. Overwatches own every behaviour; GUIs only show it.
- **What does 2 am-you do with this control?** Guard the state, not the widget: a greyed
  button is not a guarantee. Destructive actions take a snapshot first.
- **Is the status true?** Unknown is not Stopped. Disconnected is not Stopped. A stale
  Running is a lie. No success is shown before it's confirmed.

The worked example is why this repo exists. The old Mosaic's Conan Stop sent RCON `SaveWorld`
and then `taskkill /F` immediately; with RCON off it didn't even send the save. Every line
"worked", and the user's in-development mod item lost all its logic across restarts. Funcom's
launcher closes the same server with `WM_CLOSE` and waits; under it, the same item survived
(`docs/evidence/conan-official-launcher-shutdown.md`).

---

## 1. Never guess game or server behaviour

- **Evidence first.** Before relying on a server behaviour (a log line, a file write, an exit
  sequence, a command-line switch, an RCON verb, a save acknowledgement), find it in
  `docs/evidence/` or observe it and add it there. Don't invent switches, paths, verbs or
  endpoints.
- **Mark what isn't verified** as *verify* in the design doc and in the code comment, and
  don't build on it silently.
- **Cite evidence in code** as `docs/evidence/<file>.md §N` where the behaviour isn't obvious.
- **Third-party binaries are read, never run.** Funcom's launcher was understood from its
  strings, imports and decoded call sites. Downloads are untrusted data.
- **Evidence is history.** A correction is a dated "Updated" note under the original finding,
  never a silent rewrite. One wrong claim ("`Log file closed` never appears") was made and
  corrected that way.

## 2. Process truth, not clocks — LOCKED (user, 2026-10-17)

Every lifecycle decision comes from an observable process fact, never from elapsed time:
- **Identity:** PID + executable path under the instance folder + creation time. That
  survives PID reuse. Never the image name.
- **Exited:** the process handle signals. An event, not a timer.
- **Progress:** CPU time and I/O counters advancing.
- **Ready:** the server process owns its game and query ports (*verify* at implementation).
- **Stop target:** the `Conan Exiles Control Window` owned by that process.
- **Collisions:** before launch, no other process owns the instance's ports or runs from its
  folder.

Time only sets how often we look, what the UI displays, and the policy clocks a user sets
(restart slots, warnings, check intervals, minimum uptime). It never triggers a transition,
an escalation or a kill. "Stalled" is a reported state, not a trigger. **Force-kill is always
an explicit decision:** the user's, or a per-instance policy the user approved ("stalled +
not answering", never "N minutes"). It always ends as Stopped (unverified).

Why: clean Conan shutdowns took 68 s to 5 min 23 s, with up to 4 min 51 s of total log
silence at one busy core and zero disk I/O. Funcom's own Zombie Check, which watches log
activity, flagged a healthy shutdown as "not answering" for 2 min 58 s
(`docs/evidence/conan-automation.md` §3). Any time-based rule would have killed a save in
progress.

## 3. Three lifecycles

- **GUIs and the Hub, Overwatches, and servers live independently.** Closing or crashing a GUI
  or the Hub never stops an Overwatch or a server. An Overwatch's exit or crash never stops a
  server: servers are spawned detached, with no kill-on-close job.
- **An Overwatch restart or upgrade reattaches** by identity (§2). A server it can't verify is
  **Foreign**: reported, never touched without a decision. **Never launch a second server
  because adoption was uncertain.**
- **One Overwatch per install,** enforced by a named mutex keyed on the install path.
- **Instances never share** process identity, folders, locks, ports, logs, SteamCMD or
  schedules. Restarting, updating or failing one never alters another.

## 4. Saves and the files the server owns

- **A save is verified only by a clean exit:** `Log file closed` in the log, the process gone,
  no `game_0.db-wal`/`-shm` left, and `PRAGMA integrity_check` = ok on a copy. **An integrity
  check alone proves nothing about game state:** the force-killed world passes it.
- **Saving never depends on an optional transport.** With RCON off the server still saves
  (`WM_CLOSE`), or the limitation is reported. Never a silent loss.
- **While the server runs, it owns its files:** the inis, `modlist.txt`, the mod files and the
  world. They change only while it's Stopped. Edits made while it runs are queued with their
  base; a conflict always asks (`docs/design/conan-config.md`).
- **Snapshot before anything destructive** (mount, wipe, update). If the snapshot fails, the
  operation doesn't start.
- **Restores and destructive syncs** name the exact source and destination, preflight, keep a
  recovery path, and need approval. Never act on a guessed path.
- **Reads never fail open.** A failed read is an error, never an empty file. The old repo
  once treated one as empty and rewrote 139 keys down to 1.

## 5. Where code lives

- **Two or more consumers → `core/` (Rust) or `ui/` (Svelte).** That includes SteamCMD and
  anything else touching several files or games.
- **One consumer → it stays in its game,** written with no dependencies so that promotion is
  a file move. The save-slot engine and Discord start in `games/conan` for this reason.
- **Core is not a catch-all.** Leaf features never go in it; code placed there can never be
  switched off independently.
- **Core and `ui/` never name a game.** Game knowledge arrives as data or callbacks. No
  strategy enum with one variant per game, ever again.
- **No game imports another game.** `core/` and `ui/` never import a game, nothing requires
  the Hub to be running, and nothing points back upward.
- **Share mechanisms, not assumptions.** Two operations with the same label are not the same
  contract. Promote only for a real second consumer with an identical contract.
- **`ui/` contains no colour.** Each app's theme fills the contract (`gui-plumbing.md` §6).

## 6. Discipline

1. **Dependency direction.** Within a game: app → Overwatch API. Inside an Overwatch:
   CLI/API → service → domain → core. Nothing points upward.
2. **One owner per concern.** A second copy of a behaviour is a bug. "Is it safe to touch the
   world?" has one answer (`lifecycle::require_stopped`); so does "where is RCON?"
   (`rcon::Target::resolve`).
3. **Thin edges.** CLI and API handlers validate, delegate and return. Rules live in the
   domain; state and guards in the service.
4. **The GUI computes nothing about the server.** State, countdowns, guards and validation
   come from the Overwatch. A GUI greys a control only by reading the Overwatch's `can` flag, and
   never re-derives the rule.
5. **Domain logic is pure where possible.** File and process work happen at the edges, so the
   rules are testable without a server.
6. **Typed errors.** Errors carry `{code, params, message}`. Clients branch only on `code`;
   no client ever matches English text.
7. **One file, one responsibility.** Split when a file holds independent behaviours or
   lifecycles. Small private helpers stay beside what they serve. **No broad "utils" files:**
   name the concept the file owns.
8. **No process-wide mutable singleton** that could conflate instances.
9. **Search for the same behaviour, not the same name,** before writing a helper.
   `check-helpers` ignores names, so a rename doesn't hide a copy.

## 7. Errors and observability

- **Prefer a loud failure to a silent one.** A thrown error is immediate and attributable; a
  swallowed one computes garbage for weeks and is found at 2 am.
- **Catch only at a real external boundary** where the caller can recover or report usefully:
  the OS, the disk, the network, a subprocess, the game's own files. Or to isolate one member
  of an independent batch (one Discord hook, one mod line) so it doesn't cost its peers.
- **Never:** catch-and-continue, invented defaults, a fallback state hiding a programming
  error, fabricated success, unknown shown as stopped.
- **Rust:** `?` with typed errors. No `unwrap`/`expect` outside tests unless it states the
  invariant that makes it impossible (`// invariant: …`). Clippy's `unwrap_used` and
  `expect_used` are denied to enforce it.
- **TypeScript:** no `try/catch` outside `ui/run.ts` and the client transport. No `any`, no
  unsafe casts, no disabled checks. Types are not runtime validation: the Overwatch validates
  every request.
- **Every decision is observable.** Automation decisions go in the journal with their reason;
  long operations have an `op_id` and a result. Logs answer *whether it ran, what it decided
  and why it refused*, not "entered function". Retries, queues, logs and background work are
  bounded.

## 8. Security and secrets

- **Secrets are masked by default:** `ServerPassword`, `AdminPassword`, `RconPassword`, webhook
  URLs, tokens. Never printed, logged or committed. They're scrubbed from everything sent to
  Discord.
- **The Overwatch's pipe is local and current-user only.** The Hub connects as an observer and
  can't send commands. Every request is validated at the Overwatch. Remote access, when it
  comes, adds authentication.
- **The webview gets no shell and no filesystem.** The Tauri shell is a relay. External tools
  (Deploy(t)) run with validated arguments, never an arbitrary command line. Every GUI sets a
  real content-security policy.
- **Discord streams known logs only,** never an arbitrary file path.
- **Never commit** saves, player data (names, Steam IDs, IPs), server logs, captures or
  credentials. `.gitignore` is a floor, not a guarantee: check filenames by hand.

## 9. Facts already paid for

Conan server (evidence in `docs/evidence/`):
- **Stop = `WM_CLOSE`** to the `Conan Exiles Control Window` owned by
  `ConanSandboxServer-Win64-Shipping.exe`. The window usually vanishes within a second; a
  server Mosaic started kept it for 65 s after `Engine exit requested`. RCON is only for
  warnings. **Never pass `-log`:** both exes are GUI programs, and the vendor never adds a
  console.
- **The save lands within seconds, but counts only at clean exit.** The teardown after it is
  long, mostly silent, and CPU-bound (§2).
- **The server refuses a second launch in its install,** even while the first is tearing down
  ("Server already running, please close previous instance.", exit code 1). A restart waits
  for the old process to exit.
- **A clean exit can come from outside any launcher** (`RequestExit(0)` + `Log file closed`).
  That's "Stopped outside Mosaic", never a crash.
- **The server rewrites its inis** on every in-game admin change and at exit, discards disk
  edits made after boot, keeps unknown keys that were present at boot, adds missing known
  keys, and writes float32 noise (`0.5` → `0.50000006`). Format:
  `;METADATA=(Diff=true, UseCommands=true)`, CRLF, no BOM.
- **Mods are extracted at boot** to `Saved\ExtractedMods\`, so changing a `.pak` mid-run
  doesn't reach the running server. `modlist.txt` holds absolute paths.
- **A dedicated server always opens `game_0.db`.** Conan's own rolling backups
  (`game_0_backup_N.db`, N=1 newest) are taken at boot and every 5 minutes. `serveruid.txt` is
  the server's identity: never copy it between instances.

Windows, Tauri, tooling:
- **WebView2 flashes white with `backdrop-filter`.** Use a near-opaque fill instead.
- **"os error 4551" on a fresh build is Smart App Control** blocking an unsigned exe, not a
  bug in the code. SAC is off on this machine.
- **Rebuilding or restarting a process that owns a SteamCMD child kills the download.**
  Don't rebuild the Overwatch mid-download.
- **Cargo runs everything in a kill-on-close job that forbids breakaway.** An Overwatch started
  by `cargo run` or `cargo test` refuses to start a server (`overwatch_in_job`); the old app's
  fallback to a plain spawn would have tied the server to that job. Tests in which an Overwatch
  starts a server are `#[ignore]`d and run outside cargo by `cargo-test.bat`.
- **A Vite root spelled `c:\…` silently drops every vanilla-extract style.** Vite names modules
  by their real paths (`C:/…`); from a lower-case working folder, which VS Code's terminal hands
  over, the plugin compiles the class names and emits no CSS, with no warning. Each app's
  `vite.config.ts` takes its root from `realpathSync.native`, and a page build without a
  stylesheet fails (`docs/evidence/conan-window-2026-11-17.md` §4.5).

The frozen PZ app (old repo, tag `pz-frozen`):
- **Its Conan Stop is `taskkill /F` by image name.** It kills every Conan server on the PC.
  Never switch it to Conan; at cutover its `conan_exiles` entry is removed (after a dated
  backup).
- **It lists, and can delete, every slot in `C:\Mosaic\Mosaic-Backups`,** whatever the game.
  Conan slots never go there.

## 10. Gates

```
tools\gate.bat           every gate below, cost-ordered, one exit code
```

The individual gates live in `tools\Gates\`, and are what you run while iterating:

```
check-layers.bat     game names in core/ ui/ hub/; upward and game-to-game imports;
                     Tauri outside a GUI shell; colour literals in ui/.
                     Zero tolerance, no baseline: the repo starts clean.
check-helpers.bat    duplicate function bodies across Rust and TypeScript, names
                     ignored; ratchet (ported from RotD)
check-bindings.bat   regenerates TypeScript from the protocol types and fails on
                     any difference
clippy.bat           cargo clippy -D warnings, with unwrap_used/expect_used denied
                     outside tests (clippy.toml)
cargo-test.bat       cargo test, every workspace member; then every #[ignore]d test,
                     run directly outside cargo's job (outside-cargo.py)
svelte-check.bat     strict TypeScript across the Svelte apps and ui/
ui-test.bat          the tests of ui/ and of each game's window, on Node's built-in runner;
                     fails when a test folder runs none, or a test sits outside them
tests\               planted-violation fixtures: every gate must fail for its own reason
```

- **They're built in the first slice.** Until a gate exists, it's reported as *not run*,
  never as passing. A gate that doesn't exist yet exits 77, and `gate.bat` lists it as
  NOT RUN.
- **Ratchets only go down** (Working is not good).
- **None of these is a runtime test.** A lifecycle, save, mod or update change also needs a
  real-server smoke test, with approval to start or stop the server.

## 11. Regression cases that must always hold

1. Stop and Restart never lose a save. Proven by the clean-exit checks (§4), including with
   RCON off.
2. No clock ever kills: a shutdown with minutes of log silence completes untouched.
3. Closing and reopening a GUI or the Hub leaves Overwatches and servers untouched, and the GUI
   comes back showing the true state. A lost Overwatch shows **Unknown**, never Stopped or a
   stale Running.
4. An Overwatch runs its schedules, checks, crash recovery and Discord with every window closed.
5. An Overwatch restart, crash or upgrade reattaches; an unverifiable server is Foreign; nothing
   is launched twice.
6. A second launch into a running install, and a port collision, are caught before launch.
7. Files the server owns are never written while it runs. Queued edits apply at stop, and
   conflicts ask.
8. Mount, wipe and update always snapshot first, and don't start if the snapshot fails.
9. Crash recovery locks out after 5 consecutive crashes, and at once on a failed integrity
   check. A clean external stop is never restarted.
10. Malformed requests and unsupported protocol versions get typed errors. An observer
    connection can't command.
11. A failed update, failed save, lost RCON, invalid path, port collision or interrupted
    shutdown each produce an accurate, observable outcome.
12. Instances run side by side without affecting each other. Until cutover, the frozen PZ app
    keeps working beside the Conan Overwatch.

A green test suite is not proof of any of these on a real server.

## 12. Hard don'ts

- **Never start, stop, update or restart a real dedicated server, or run SteamCMD against a
  real install, as an incidental test.** Approval every time.
- **Never change the frozen PZ app:** its code (old repo, tag `pz-frozen`), the files in
  `C:\Mosaic\`'s root, `C:\Mosaic\steamcmd.exe` and its folders, the PZ install, `pzdata`,
  `C:\Mosaic\Mosaic-Backups`, `%APPDATA%\com.cedevkit.mosaic`. The one approved exception is
  the cutover edit (§9).
- **Never write Mosaic's own keys into a game's files.**
- **Never run a downloaded or third-party binary** to learn what it does.
- **Never junction or symlink a mod tree.** Local mods are copied, or pointed at directly.

## 13. Repository boundaries

- `C:\VSCodeProjects\Mosaic` is the only authoritative tree. Its remote is the private
  `Om3ni/MosaicRedux`. Source never goes to the public `Om3ni/Mosaic`.
- `C:\VSCodeProjects\conan-server-launcher` is the old repo, frozen at `pz-frozen`. It's
  read-only reference (see `docs/audit-2026-10-17.md`).
- `C:\VSCodeProjects\Mosaic-release` is the public `Om3ni/Mosaic` repo: release README and
  artifacts only. Publishing needs approval.
- `C:\Mosaic\` is the install root, shared with the frozen app (§12).
- `C:\Unreal Projects\TheDeadwood\Scripts\Deploy(t).py` is an external tool. It isn't edited
  without approval.
- `docs/evidence/` is append-only history. A **LOCKED** design doc changes only by a dated
  amendment that the user approved.

## 14. Release discipline

- **One installer, "Mosaic":** the Hub and every built game app. **One suite version,**
  starting at 2.0.0. A version bump is an explicit release step, never part of an ordinary
  change.
- **Every build stamps its git commit.** A release build refuses a working tree with
  uncommitted changes, so no two binaries ever share a version.
- **An upgrade never touches a running server:** the installer asks the Overwatch to exit,
  replaces the files, and restarts it to reattach.
- **The changelog is written for the people running servers:** what changed in use, what was
  fixed, and whether anyone must change a setting or habit. File names, refactors and test
  details stay out of it; engineering notes live in the repo.
- Releases go to `Om3ni/Mosaic` only when the user asks.

## 15. Review priorities

In order:
1. Data loss and unintended termination.
2. Cross-instance or cross-game contamination.
3. False status and hidden failure.
4. Security and secrets.
5. Broken contracts and ownership boundaries, duplicated semantics, accidental core growth.
6. Missing tests, misleading comments, documentation drift.
7. Maintainability and UI polish.

Don't spend review attention on cosmetic preferences unless they obstruct correctness. A
review that finds nothing actionable says so plainly, and names what remains unverified on a
real server.
