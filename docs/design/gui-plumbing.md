# GUI plumbing — manager ↔ GUI, `ui/`, theme (LOCKED 2026-10-18)

Grounded in `docs/evidence/pz-gui-plumbing.md` and `docs/audit-2026-10-17.md`. Applies to
every game's GUI and to the Hub. Builds on architecture C (plan §1), the look (§6), the Hub
(§7), discipline rules 4 and 6 (§5), and the locked lifecycle (§6–7) and config (§4–5) docs.
❓ marks a decision for you.

## 0. The principle

**The GUI is a window onto the manager. It computes nothing about the server.** Every state,
countdown, guard and validation result comes from the manager. The GUI renders it and sends
requests. A second window, the Hub, the CLI and a future MCP adapter all see exactly the same
thing, because there is only one source.

## 1. Transport

- **❓ Q1. Recommended: a Windows named pipe** per manager, e.g.
  `\\.\pipe\mosaic-conan-<install hash>`.
  - **Local only:** remote clients are rejected, and the pipe's access list grants only the
    current user (*verify* the access list at implementation).
  - **No port** to collide with the game's ports, and **nothing a web page can reach.** A
    localhost HTTP endpoint that can stop or wipe a server is reachable by any local process,
    and by malicious web pages through DNS rebinding, unless it adds tokens and Origin
    checks.
  - **Remote control later** (the remote-head work) **adds** a WebSocket adapter, with auth,
    carrying the **same protocol**. Nothing above the transport changes.
  - **Alternative:** localhost WebSocket now. The same Svelte app could then run in a browser
    sooner, but it needs a token file, Origin/Host checks and a port.
- **Who connects:**

| Client | Role | Can send commands |
|---|---|---|
| The game's GUI (its Tauri shell relays for the webview) | operator | yes |
| `mosaic-conan` CLI (e.g. `apply-build` from Deploy(t), lifecycle §8) | operator | yes |
| The Hub | **observer:** status only (plan §7: never supervises) | no; the manager rejects commands on an observer connection |
| An MCP adapter (later, lifecycle §10) | operator, same rules as a human | yes, destructive actions need confirmation |

- **One binary, two roles:** `mosaic-conan serve` is the manager; every other subcommand
  (`status`, `stop`, `apply-build` …) is a client of the running manager. The CLI never acts on
  files behind the manager's back.

## 2. Protocol

Newline-delimited JSON over the pipe. It's readable in a debugger and trivial for the CLI and
an MCP adapter.

1. **Handshake** (lifecycle §7.4): `hello {client, role, protocol_version}` →
   `welcome {manager_version, protocol_version, snapshot}`. On a mismatch, the GUI says so and
   offers to restart the manager.
2. **Requests:** `{id, method, params}` → `{id, ok}` or `{id, err}`.
   - **Long operations return at once** with an `op_id`: stop (up to minutes, lifecycle §4),
     start, update, capture, mount. Progress and completion arrive as events. A request never
     blocks for minutes.
3. **Events** (pushed to every subscribed client):

| Event | Carries |
|---|---|
| `snapshot` | the **whole** status, with a revision number, sent on **every** change. It's small, and a full copy can't drift the way patches can. A gap in revisions triggers a resync. |
| `op_progress` / `op_done` | a long operation's progress (CPU/IO activity while stopping, SteamCMD %), then its result or typed error |
| `log_lines` | lines from a log the client subscribed to, with their offset. The **same tailer** feeds Discord's live streams (automation §5.3): one tailer per log, many readers. |
| `journal` | each automation decision as it happens (automation §6) |
| `notice` | something the user should hear about that isn't an operation result, e.g. "the server changed 3 settings in-game since you queued yours" |

- **The snapshot carries what the GUI used to compute:**
  - `state` (the lifecycle states), `since`, and the reason when it's Crashed/Stalled/unverified
  - `countdown`: `restart_at` (wall clock) + its reasons. The GUI renders `m:ss` from it, a
    display clock (rule 8 allows that).
  - `pending`: queued config and mod edits, and found updates
  - **`can`: one entry per action** (start, stop, restart, mount, wipe, apply config, cook …),
    each **allowed** or **denied with a reason code**. The GUI greys controls and shows the
    reason, and never re-derives a guard. The manager still enforces every request (rule 4).
    That replaces the ~10 copied "stop the server first" checks (audit #3).
- **Errors are typed** (rule 6): `{code, params, message}`. The GUI **branches only on
  `code`**. `message` is the manager's English wording, shown as-is, so the text lives in one
  place instead of in a second table in TypeScript.

## 3. Types: generated from Rust

- **❓ Q3.** The protocol's request, response, event and error types live in the manager's
  protocol module. **TypeScript is generated from them**; nothing is hand-copied. A gate
  fails when the generated files are stale.
  - This replaces the earlier "tauri-specta" idea: the GUI talks to the **manager**, not to
    Tauri commands. Its Tauri shell exposes just `call` and one event relay.
  - The generator crate (ts-rs or specta) goes on topic 7's dependency list for approval.

## 4. The Tauri shell: a relay, nothing more

Per game app, `src-tauri` does only this:
- **Connect** to the manager's pipe. If no manager is running, start it detached (lifecycle §6)
  and wait until its pipe appears (a process fact, not a timer).
- **Relay** `call` requests and events between the webview and the pipe.
- **Local-machine conveniences:** the window, native folder and file pickers, "open in
  Explorer", launching the game client and the Dev Kit. The manager validates every path it
  receives.

No business logic lives here. The `check-layers` gate already forbids Tauri outside GUI
shells (rule 9).

- **Disconnected:** if the pipe closes, the GUI shows **"Manager not reachable"** and the
  state as **Unknown**, never a stale Running. It reconnects when the pipe reappears.
- **Closing the GUI is never a decision.** The old app's "stop the server?" prompt goes away:
  closing a window affects nothing (lifecycle §6).

## 5. `ui/`: the shared look and helpers (one home each)

| File | Owns | Replaces |
|---|---|---|
| `theme/contract.css.ts` | the **theme contract** (§6) | 10 ad-hoc CSS variables + hard-coded colours |
| `theme/base.css.ts` | panels, buttons, inputs, pills, toasts in the shared look | per-component `<style>` copies |
| `client.ts` | transport-agnostic `ManagerClient`: `call`, `subscribe`, connection state, resync on a revision gap | `api.ts` + the 2.5 s poll |
| `run.ts` | `run(fn, {ok})`: await a call, show its typed error, toast success | ~35 copied try/catch→toast sites (audit #21) |
| `syncedDraft.ts` | an edit draft that follows its source while clean, and flags "changed underneath you" when dirty | 4 copied re-syncs (audit #22). Feeds the config conflict view. |
| `format.ts` | durations, `m:ss`, `HH:MM` parse/format, plural, bytes, `humanizeKey` ("ItemConvertionMultiplier" → "Item Convertion Multiplier") | 4 HH:MM parsers, ~8 plural copies (audit #11–12) |
| `ringBuffer.ts` | bounded log buffers | 2 copies (audit #23) |
| `components/` | Panel, Button, Field (bool/int/float/text), StatusPill, Countdown, Toasts, Confirm, LogView, ConflictPicker (three values: base / yours / file's), PendingBar | — |

Game-specific code stays in the game's app (e.g. the Conan map name). The `check-layers` gate
keeps game names out of `ui/` (rule 9).

## 6. The look: shared styling outside, colouring inside (decided)

**Every game's GUI shares one look: the current Mosaic look,** the old app's `src/app.css`.
That covers dark panels, rounded cards, the status pill, buttons, fields, switches, the
console, toasts and the setup overlay. The Sigil Remote reference is dropped.

- **The shared styling lives in `ui/`,** outside the apps. It's the old `app.css` structure,
  ported to vanilla-extract.
  - It holds **no colour of its own**. Every colour is a theme-contract token.
  - The old file mixes colour into its structure rules, e.g. `rgba(255,122,69,.16)` for the
    accent glow and `#ffd0b8` for text on it. Each of those becomes a named token
    (`accentGlow`, `onAccentGlow` …), so `ui/` never contains a colour.
  - **A gate enforces it:** `check-layers` fails on any colour literal under `ui/` (rule 9).
- **The theme contract** (`ui/theme/contract.css.ts`, `createThemeContract`) is the list of
  tokens the shared styling reads:
  - **surfaces:** `bg`, `bg2`, `bg3`, `bgHover`, `border`, `borderSoft`, `consoleBg`
  - **text:** `text`, `textDim`, `textFaint`, `consoleText`
  - **accent:** `accent`, `accent2`, `accentDim`, `accentGlow`, `onAccent` (text on a
    primary button), `onAccentGlow` (text on an accent tint)
  - **states:** `ok`, `warn`, `danger`, `info` (the old green, amber, red, blue), each with
    its glow and its on-glow text
  - **type:** `sans`, `mono`; **shape:** `radius`, `radiusSm`; **effects:** shadows, the
    header's accent-tinted gradient
- **The colouring lives in each app.** `games/conan/app/src/theme.css.ts` fills the contract
  with `createTheme`. It's **the one home for Conan's colours**:
  - **Conan = today's values, unchanged:** `bg #0e1014`, `bg2 #14171d`, `bg3 #1b1f27`,
    `border #272d38`, `text #e7e9ee`, `textDim #9aa3b2`, `textFaint #626b7a`, accent
    `#ff7a45` / `#e8602a` / `#c2511f`, ok `#3fb950`, warn `#e3b341`, danger `#f0563f`, info
    `#4a9eff`, radius 12 / 9 px, and the same font stacks. The tint values the old file
    hard-codes move here too.
  - **PZ** fills the same contract with steel + dark purples/blues when its app is built.
- **The Hub stays as planned** (plan §7): the gold astrolabe art (`hub-astrolabe.png`) in its
  own frameless window. It uses its own gold palette from `hub/`, plus `ui/` only for the few
  controls it has.
  - **Its nodes light up in each game's accent.** That colour reaches the Hub through the
    game's manifest, **generated from the app's theme at build time**, never typed in a
    second time (rule 2: a second copy is a bug).
- **Dark only.** There's no light theme.

## 7. The settings screen (config doc applied)

The config doc (locked) already fixes the rules: the files are the truth, the manager
validates, queued edits carry a base, a conflict always asks, the schema is names + defaults +
file order + inferred types, and keys are shown readably split. What this topic adds:
- **Grouped by file, then section, in file order.** A search box. A filter for "changed from
  default" and one for "pending".
- **Every key in the files gets a field,** not just schema keys. Keys outside the schema (e.g.
  a mod's own section) are shown as text fields and marked "not in schema".
- **❓ Q4. The raw files.** Recommended: **a read-only raw view** of each file, with edits made
  through the fields. The writer then changes only the edited lines (config §3 fidelity).
  - **Alternative:** an editable raw editor, where the whole file becomes one queued edit with
    a whole-file conflict check. That's less safe and gives coarser conflicts.

## 8. Build order

**❓ Q2. Recommended, a change from the earlier "in-process first": the manager is its own
process from day one.**
- **The CLI needs it.** `mosaic-conan apply-build` (locked, lifecycle §8) must reach a running
  manager. In-process, there's nothing to reach while the GUI is closed.
- **The urgency is gone.** The A/B showed Funcom's launcher already saves correctly for your
  dev loop, so the save fix isn't blocking you meanwhile.
- **The cost moved into this topic.** With the protocol defined here, a separate process costs
  the pipe server plus the shell relay. In-process would mean building the same API twice.
- **Alternative:** in-process first, split before "proven".

## Decisions (user, 2026-10-18)

1. **Transport:** a named pipe per manager (local, current user only). Remote later adds a
   WebSocket adapter carrying the same protocol.
2. **Build order:** the manager is its own process from day one.
3. **Types:** TypeScript generated from the manager's protocol types (crate approved with
   topic 7's dependency list). Replaces tauri-specta.
4. **Settings screen:** fields for every key in the files; the raw files are a read-only
   view.
5. **The rest as drafted:** snapshot + revision, `can` flags with reasons, typed errors, the
   shell as a relay, the Hub as observer, one home per `ui/` helper.
6. **The look:** the current Mosaic look is shared by every game's GUI, with its styling in
   `ui/` and its colouring in each app. Conan keeps today's colours. The Hub stays the
   astrolabe. Sigil Remote is dropped.

## Amendment — user decision, 2026-10-25

R7 is resolved: **the Conan manager launches and tracks the Dev Kit** and owns the
cook guard. In §4, the shell's Dev Kit launch convenience means relaying that request;
it does not spawn the editor independently. The manager validates the configured
path and reports observed process state. This supersedes the conflicting ownership
wording, without changing game-client launch ownership.

Additional development controls requested on this date are drafted in
`conan-dev-workflow.md`; unapproved details there are not implementation authority.

## Amendment — user decision, 2026-10-25 (pipe trust and bounds)

From the slice 2.1 review, decided before any command method is exposed (2.2):

1. **The trust boundary is the Windows user, and the role is declared.** The pipe admits
   only the current user's processes (`docs/evidence/manager-pipe-security.md` §4–5). Any
   such process can already close the server or edit its world directly, so a credential
   would add a step and no boundary, and verifying the client's image would rest on the
   image name alone (`CLAUDE.md` §2). The `role` in `hello` is therefore taken at its word.
   **Observer remains a restraint the manager enforces,** not a security claim: it exists so
   a Hub defect can never command, and the manager refuses commands on an observer
   connection regardless of what the Hub does. Authentication arrives with the remote
   adapter (§1), nowhere earlier.
2. **A handshake deadline.** A connection holds one of the manager's client slots from the
   moment it connects. One that hasn't completed `hello` within `HANDSHAKE_DEADLINE` (5 s,
   `switchboard.rs`) is refused with `handshake_timed_out` and closed, so silent connections
   can't keep real clients out as `manager_busy`. This is the one clock in the manager. It
   bounds a transport resource (`CLAUDE.md` §7, "bounded") and decides nothing about the
   server, so `CLAUDE.md` §2 is untouched.
3. **The core client's event queue is bounded and coalesces snapshots.** Events that arrive
   while a call awaits its response are kept for `next_event`. A `snapshot` replaces any
   snapshot already waiting, since each carries the whole status and a revision gap already
   means "resync" (§2). Every other kind is kept in order up to `MAX_PENDING_EVENTS` (256);
   beyond it the call fails with `event_backlog`, never a silent drop. The caller is at fault
   and must reconnect for a fresh snapshot.

## Amendment — user decision, 2026-10-25 (typed payloads)

From the slice 2.2 review. Each decision was put to the user with its alternatives, and the
recommended option was chosen. It amends §3 ("Types: generated from Rust"): the protocol's
types are split between the game-neutral envelope in `core/` and each game's manager, as §5
requires, instead of living only in "the manager's protocol module".

1. **Generic envelope plus a method table.** `mosaic_core::conduit::ManagerMessage<S, E>`
   carries the game's snapshot `S` and events `E` (`{"event": …, "data": …}`). Each manager
   declares its methods once in a `Methods` table of `Method<Params, Result>` entries, and
   its router answers every request through its entry (`Method::answer`), so the router and
   the generated TypeScript can't disagree. The wire format is unchanged. Payloads the
   envelope can't know are `unknown` in TypeScript (`Outcome.ok`, `Request.params`). The GUI
   transport (5.2) is the one place a response is given its method's result type; a
   `JSON.parse` result has no type anywhere, and the manager validates every request (§2).
   Omitted or null params mean `{}` to a method that takes none.
2. **Generated TypeScript lives with its owner:** `core/bindings/` for the envelope and
   `games/<game>/bindings/` for a game's types. `check-layers` then covers imports into them
   like any other source, and `check-bindings` fails an export that lands anywhere else.
   TypeScript names never shadow a language or browser global (`ConduitError`,
   `ManagerEvent`).
3. **The core client absorbs the transient "all pipe instances busy".** `client::open_pipe`
   retries it at most `PIPE_BUSY_ATTEMPTS` (100) times, 10 ms apart, as Tokio's named-pipe
   documentation prescribes, then reports `pipe_busy`. Like `HANDSHAKE_DEADLINE`, it bounds a
   transport resource and decides nothing about a server (`CLAUDE.md` §2 untouched). Every
   consumer gets it once instead of writing its own retry.
4. **Engineer's decisions under the user's "don't defer" (same review), each with one sound
   answer:** a message the manager can't frame (over `MAX_MESSAGE_BYTES`, or not encodable)
   is refused to its client as `internal` before the connection closes, never dropped as if
   the client had left. A refusal a manager sends before a client's hello arrives is still
   read and reported, not turned into `transport`
   (`docs/evidence/manager-pipe-security.md` §9).

## Amendment — user decision, 2026-10-25 (exit classes)

The snapshot's `state` carries the lifecycle states as amended the same day
(`conan-lifecycle.md`, "how a run ended is not a state"): Crashed and Stopped outside Mosaic
are exit classes in `last_exit`, not states. `reason` accompanies Unknown, Stalled and the
unverified classes. **A GUI shows `last_exit` beside Stopped whenever it's present**, and
never presents Stopped alone when the last run crashed.

## Amendment — user decisions, 2026-11-17 (Phase 5 opening)

Recommended by the engineer and approved by the user before slices 5.1 and 5.2.

1. **The installs a GUI knows are the managers' own records.** There is no second list: the
   shell reads each install's data folder (`%LOCALAPPDATA%\Mosaic\conan\<id>\install.json`,
   `conan-recovery.md` D1) through the manager crate. "Add install" is a folder picker, then the
   shell starts that folder's manager, which validates the folder itself (`Install::open`). The
   window shows one install at a time, with a switcher; every install's manager runs whatever the
   window shows. The rejected alternative, a list in the GUI's own settings, would be a second
   record of what the data folders say.
2. **`serve` reports its start as one JSON line on stdout:** that it's serving, and on which pipe,
   or that it refused, with its typed error. The shell reads that one line and closes its end, so
   the manager never depends on the window again; its other output goes nowhere, and its memoir
   in the data folder is the record. The shell never holds a pipe it doesn't read: a full one
   would stall the manager's writes. A shell running elevated still starts the manager
   unelevated (`conan-lifecycle.md`, amendment of 2026-10-25, elevation). This changes `serve`'s
   output, which was a line of text.
3. **What the window offers in 5.2:** Start, Stop, Restart, Adopt, and Force behind a confirm that
   names the process, offered only when `can.force_stop` allows it. Discard ledger, Adopt-ledger
   and `op_status` stay on the CLI for now. Stopped always shows `last_exit` beside it (amendment
   of 2026-10-25, exit classes).
4. **A version mismatch is shown, and the window sends nothing.** §2's offer to restart the
   manager waits for a way to ask a manager to exit, which slice 11.2's upgrade flow brings.

The shell's modules are named `courier` (the relay between the window and the pipe), `summons`
(starting the install's manager when none answers) and `roster` (the known installs).

5. **`@types/node` joins the approved dependencies** (user, 2026-11-17; `migration-release.md`
   §5 lists the rest): development only, types only, so `svelte-check` checks `ui/`'s tests,
   which run on Node's built-in test runner with no test library.

## Amendment — 2026-11-17, later: slice 5.2 build choices, for the user's review

Within the decisions of the same date. Each had one sound answer, or follows from a rule above.

1. **What the shell relays is defined once, in `core/`.** `mosaic_core::conduit::relay` holds
   `Delivery` (welcome, event, lost) and `Parcel` (a delivery with its install's id), generated to
   `core/bindings/`. The shell writes them and `ui/src/client.ts` reads the generated type, so the
   two can't disagree; the Hub's shell will relay the same. The roster's types are generated from
   the Conan shell into `games/conan/bindings/`, for which the shell crate has a library target
   (`check-bindings` exports from libraries).
2. **A cancel-safe wait for events: `Client::arrival`** (core). The courier races the window's
   requests against the manager's events; `next_event` can't be abandoned mid-message without
   losing bytes, so the race is run on `arrival`, which consumes nothing, and `next_event` is
   called once it resolves.
3. **The courier.** One install is watched at a time; choosing another ends the first watch, and
   leaves its manager and server as they are. A lost manager is said at once (the window shows
   Unknown, "Manager not reachable", never its last state) and looked for again every second: a
   reconnection cadence, never a decision about the server (`CLAUDE.md` §2). A manager that isn't
   running is started once when a watch begins and once after each loss, never in a loop; after a
   refused start the window's "Try again" asks again. While the manager can't be reached, requests
   are answered with the loss, never queued.
4. **The summons.** The manager is started detached, in its own process group and out of the
   window's job. A window inside a job that forbids leaving it (cargo, `tauri dev`) refuses
   (`window_in_job`) and never starts one inside it. A window run as administrator starts it as
   the desktop's user through `CreateProcessWithTokenW` (`mosaic_conan::os::unelevated`), with a
   hidden console of its own. *Verify:* that the start report's pipe reaches the manager on that
   path, with one run of the window as administrator. (Updated 2026-11-17: verified, the manager
   unelevated, as the same user, and serving; `conan-window-2026-11-17.md` §6.) A
   `manager_already_running` refusal counts
   as served. The shell's own codes: `manager_missing`, `window_in_job`, `manager_spawn_failed`,
   `manager_unreported`, `unknown_install`, `picker_closed`, `not_watching`, `courier_busy`.
5. **The window.** Force's dialog names the process it would end, fixed when it opens, and the
   request names that process, so the manager refuses it if another runs by then
   (`force_target_changed`). An operation this window asked for has its outcome said when it ends:
   a failure in the manager's words; a stop's end with its exit class, in that class's tone, never
   "finished" alone; an outcome the window can't read, as such, never as success. A denied
   control's tooltip is its reason code in words ("not running").
6. **Identifier and policy.** `com.cedevkit.mosaic.conan` (`migration-release.md`). The
   content-security policy admits only the window's own files and Tauri's IPC, `style-src 'self'`
   included: vanilla-extract writes the look and the theme as CSS files, so no inline style is
   needed.
7. **A window's own rules are tested like `ui/`'s** (user, 2026-11-17). What can be decided
   without a page lives in plain TypeScript beside it (Conan's `presentation.ts`, and
   `tidings.ts`, how an operation's end is said), tested in `games/<game>/app/tests/` on Node's
   built-in runner. The `ui-test` gate runs `ui/tests` and each game's tests folder, and fails
   when one runs no test, or a test file sits outside them.

## Amendment — user approval, 2026-11-18: companion to the Milestone A amendments

Source: `conan-dev-workflow.md`, update of 2026-11-17. Each item follows from an amendment of
this date in another doc, and was approved with it.

1. **Decision 4 and §7's Q4:** the raw files become an editable view (decision 32). How a raw
   save is queued is in `conan-config.md`.
2. **§1's table:** the CLI is no longer called from Deploy(t); `apply-build` stays as a
   verb (user, 2026-11-18; `conan-lifecycle.md`, item 4).
3. **§4:** the manager may start the window when the Dev Kit closes (decision 15;
   `conan-lifecycle.md`, item 6, as decided by the user on 2026-11-18). The shell remains a relay and nothing else.
4. **Everything the window gains in Milestone A** (`build-plan.md`) follows §0: the manager
   computes, the window shows. Each new command is operator-only.

## Amendment — user decisions, 2026-11-18, later: the manager is the Overwatch (step A1)

What this doc calls "the manager" is the Overwatch. Its Conan program is `DLO.exe` (it was
`mosaic-conan.exe`), its crate `conan-dlo`, and the module `overwatch.rs` is `watchkeeper.rs`.
The wire's `manager_*` names are `overwatch_*`, at protocol version 2. The mutex and pipe names,
the data folder and every record on disk are unchanged. The text above keeps the old names as
history. Details: `conan-lifecycle.md`, amendment of the same date.

## Amendment — user decision, 2026-12-26: the remote adapter is the Gangway

§1's "remote control later adds a WebSocket adapter, with auth, carrying the same protocol" is built as
its own program, the **Gangway** (`remote-access.md`, LOCKED 2026-12-26). It joins §1's table of clients:

| Client | Role | Can send commands |
|---|---|---|
| The Gangway (relays for signed-in browsers) | operator | yes, each checked first against the signed-in account's permissions |

It connects to the pipe as the current Windows user, as the window's shell does, so the pipe and its
trust (amendment of 2026-10-25) are unchanged. Sign-in, sub-users and permissions are the Gangway's.
