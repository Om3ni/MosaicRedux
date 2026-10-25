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
