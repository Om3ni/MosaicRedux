# Build plan (LOCKED 2026-10-18)

Turns the seven LOCKED design docs into an order of work. ❓ marks a decision for you.
🖐 marks a step that starts, stops or changes a real server or install. Each one needs your
approval at the time (`CLAUDE.md` §12). Read-only process queries against a running server
(identity, CPU/IO counters, window and port ownership) start, stop and change nothing, so
they're stated in advance but don't need approval.

## How the work runs

- **Lifecycle first.** The save fix is why this repo exists, so the first real milestone is a
  verified stop on a real server. Everything else builds on a lifecycle that's already proven.
- **One phase at a time, with a gate between phases.** A phase opens by reading the plan and
  its LOCKED doc. It closes green (`tools\gate.bat`) with a completion report (`AGENTS.md`).
  You approve the next phase.
- **Each slice is one concern** and states its proof before it starts.
- **Placement follows `CLAUDE.md` §5.** Manager code starts in `games/conan/manager`. `core/`
  receives only what has two consumers from day one: the pipe client, used by both the Conan
  shell and the Hub. `ui/` serves the Conan app and the Hub, so it's real from Phase 5.

## Toolchain (checked 2026-10-18)

Rust 1.96 stable (MSVC) with clippy · Node 24.16 / npm 11.13 · Visual Studio 2026 C++ tools ·
WebView2 155 · Python 3.12. **Gates call Python as `py -3`:** in this environment, `python`
on the PATH resolves to a copy bundled with another tool.

---

## Phase 0 — skeleton and gates (no game behaviour)

| Slice | Work | Proof |
|---|---|---|
| 0.1 | Cargo and npm workspaces; `.gitignore`; `.gitattributes` (line endings); workspace lints (clippy `unwrap_used`/`expect_used`); `README.md` with the commands | `cargo build` and `npm install` work on the empty skeleton |
| 0.2 | `tools\gate.bat` + `tools\Gates\`: `check-layers` (new), `check-helpers` (ported from RotD, with Rust and TypeScript parsers), `check-bindings` (live from 2.2), plus clippy / test / svelte-check | each gate has a fixture proving it catches a planted violation: a game name in `core/`, a colour in `ui/`, a copied function. `gate.bat` is green. |
| 0.3 | Move the evidence tools into `tools/Evidence/` (pays `TODO.md` item 1) | the tools run from the repo |

## Phase 1 — process facts, read-only

| Slice | Work | Proof |
|---|---|---|
| 1.1 | Server identity: processes found by path under an install; PID + creation time; the stub→Shipping relation | — |
| 1.2 | Facts: CPU and I/O counters, control-window presence, game/query port ownership, the install mutex | — |
| 1.3 | One-shot `mosaic-conan status --install <path>` | against a running server, read-only: PID, creation time, ports and window match what Windows reports |

## Phase 2 — the manager as a daemon

| Slice | Work | Proof |
|---|---|---|
| 2.1 | `mosaic-conan serve`: install mutex; named pipe (local, current user only); handshake; snapshot + revision; typed errors. The pipe client goes in `core/`. | a second `serve` on the same install is refused |
| 2.2 | Protocol types + generated TypeScript; `check-bindings` goes live | changing a Rust type without regenerating fails the gate |
| 2.3 | State model + reconcile: Unknown → Running / Foreign / Stopped; recorded identity in the manager's data folder; **Adopt**, the explicit decision lifecycle §7 requires before a Foreign server is touched | — |
| 2.4 | CLI subcommands become pipe clients (`status`, `adopt`) | starting, killing and restarting the manager under a running server never touches it: Foreign, then Running after Adopt (regression cases 5 and 10) |

## Bench setup: your world, round-tripped (before Phase 3) 🖐

**Decided (Q1):** the old Mosaic install (`C:\Mosaic\ConanExilesDedicatedServer`) is the test
bench. Its world is wiped and replaced by the world from Funcom's test install, so every
Mosaic test runs on a real, played world. The old world is already preserved in
`C:\Mosaic\Mosaic-Backups\conan-evidence-2026-10-17\`.

Checked 2026-10-18: both installs run server build `25792439`, so the world moves without a
version gap.

**Outbound leg** (you, or me with your approval at the time; Phases 0–2 need no server):
1. **Stop the Funcom server cleanly** through Funcom's launcher. Afterwards its
   `game_0.db-wal`/`-shm` must be gone, and `integrity_check` = ok on a copy.
2. **Record a baseline** of that world: integrity, row counts (`actor_position`, `buildings`,
   `properties` …), hash. Written to `docs/evidence/`.
3. **Wipe the bench world:** `game_0.db` **together with** its stale `-wal` and `-shm`.
   Remove the old rolling backups and upgrade snapshot too (all in the evidence copy). **Keep
   the bench's own `serveruid.txt`;** never copy the Funcom install's.
   - Why "together": a leftover `-wal` next to a different `game_0.db` can be replayed into
     it and corrupt the new world.
4. **Copy the Funcom world's `game_0.db`** into the bench.
5. **Give the bench the same mods, in the same order.** The world needs six mods, and the
   bench has an older copy of one:
   - copy the five Workshop folders (ModAdmin `3721090132`, TotCustom `3721096154`,
     RoleplayRedux `3778881456`, TotChat `3728208565`, TotAdmin `3729640272`) into the
     bench's own `steamapps\workshop\content\440900\`
   - write the bench's `modlist.txt`: your cook output first, then the five bench paths
   
   Booting a world without its mods risks the server dropping those mods' items and
   buildings. The bench never points into the Funcom install (`CLAUDE.md` §3).
6. **First boot: run the bench's `ConanSandboxServer.exe` directly.** Never use the frozen
   app (`CLAUDE.md` §9). Phase 2's manager sees it as Foreign; you Adopt it; Phase 3 stops
   it.

**Checks on the bench:** after every Mosaic stop, integrity is ok and the row counts match
the baseline, except for what you changed in-game. In game, your mod item keeps its logic.

**Return leg** (after Phase 4): copy the bench world back into the Funcom install (stopped,
with its `-wal`/`-shm` removed alongside), boot it under Funcom's launcher, and run the same
checks. That proves a world Mosaic has cycled still loads cleanly under the vendor's
launcher. **No snapshot of the Funcom world first** (user, 2026-10-18): it's a development
environment, not a world-building one, for now.

## Phase 3 — Stop, verified: the save fix 🖐

| Slice | Work | Proof |
|---|---|---|
| 3.1 | `WM_CLOSE` → acknowledged (the window is gone) → progress (CPU/IO; Stalled reported) → exited (handle) → verified (`Log file closed`, no `-wal`/`-shm`, `integrity_check` on a copy) or Stopped (unverified), with the reason | — |
| 3.2 | Force-kill only as an explicit request, available only when Stalled or there's no control window; always ends unverified | — |
| 🖐 | Stop the test server through the manager | full exit sequence, no `-wal`, integrity ok (regression cases 1 and 2) |

## Phase 4 — Start and Restart 🖐

| Slice | Work | Proof |
|---|---|---|
| 4.1 | Preflight: collisions (ports, a process in the folder), `-wal` integrity check, modlist resolves, memory vs last peak | — |
| 4.2 | Spawn as Funcom does (no `-log`), detached; suspended → affinity/priority → resume; identify the Shipping child; Ready by port ownership (cross-check `LogServerStats`, *verify*) | — |
| 4.3 | Restart = stop (verified) → start. Exit classification: Crashed / Stopped outside Mosaic (reported; recovery comes in Phase 10) | — |
| 🖐 | Start / stop / restart cycles; a second launch is refused; **your mod-item A/B under Mosaic restarts** (cook → restart → the item keeps its logic) | regression case 6 |

## Phase 5 — the Conan GUI, minimal

| Slice | Work | Proof |
|---|---|---|
| 5.1 | `ui/`: the theme contract, shared styling ported from the old `app.css` (no colour literals), the components needed now, `client.ts` / `run.ts` / `format.ts` | — |
| 5.2 | Conan app: the Tauri shell as relay (starts the manager if it's absent); the Conan theme with today's colours; status + Start / Stop / Restart / Adopt driven by `can` flags; the "Manager not reachable" / Unknown state; a real CSP | close and reopen the GUI mid-stop: the server is untouched and the state comes back true (regression case 3) |

### ➜ Milestone A: Mosaic replaces Funcom's launcher for your dev loop

The DSL install is adopted. Cook → Restart → test works, because its `modlist.txt` already
points at your cook output. One gap remains until Phase 9: Workshop mods aren't updated at
start (they're already downloaded).

## Phase 6 — Saves: the safety net, early on purpose 🖐

| Slice | Work | Proof |
|---|---|---|
| 6.1 | The slot engine (in `games/conan`): capture / list / delete / mount / wipe with manifests in `<install>\Mosaic-Backups` | — |
| 6.2 | Auto-snapshot after every verified stop (keep 20); before mount and wipe; the hook crash recovery will use | — |
| 6.3 | GUI: the Saves screen | 🖐 mount one of Conan's rolling backups and back again; wipe with snapshot-first (regression case 8) |

## Phase 7 — the Hub

| Slice | Work | Proof |
|---|---|---|
| 7.1 | `hub/`: frameless transparent window; SVG astrolabe line art + bitmap disc; ten slots. Manifests: Conan's (accent generated from its theme); PZ as launch-only for `C:\Mosaic\mosaic.exe`; eight greyed titles. | — |
| 7.2 | Observer connection → live status in the centre; Launch | plan §8 Hub items: launches the Conan GUI and the frozen PZ app, shows live status, and closing it affects nothing |

## Phase 8 — Config 🖐

| Slice | Work | Proof |
|---|---|---|
| 8.1 | The schema from the first-boot write; the reader/writer with the fidelity rules; float32 compares | round-trips the real inis byte-identical when nothing is edited |
| 8.2 | Queued edits with base; applied on a verified stop or before a start; three-way conflicts | — |
| 8.3 | GUI: fields for every key, search and filters, the read-only raw view | 🖐 queue an edit while running → applied after the stop; an in-game change to the same key → conflict shown (regression case 7) |

## Phase 9 — Mods and the dev loop 🖐

| Slice | Work | Proof |
|---|---|---|
| 9.1 | The `modlist.txt` model (Workshop / Local); queued edits | — |
| 9.2 | The manager's own SteamCMD (fetched into `C:\Mosaic\Conan\steamcmd\`); Workshop downloads while stopped, at Start and apply-build; the Updating state | — |
| 9.3 | Local mods: Copy / Direct; the build-identity panel; Dev Kit launch + cook guard; the client toggle | — |
| 9.4 | Deploy(t) as an external tool + `mosaic-conan apply-build` | 🖐 cook → push → apply-build → restart, end to end (plan §8) |

## Phase 10 — Automation

| Slice | Work | Proof |
|---|---|---|
| 10.1 | The restart engine: one countdown, join, Abort semantics, early shutdown (A2S, *verify*), RCON broadcast | — |
| 10.2 | Scheduled slots: local time and daylight saving, missed slots, minimum uptime | — |
| 10.3 | Update checks: Workshop (Web API vs `.acf`) and server build (`app_info_print`, *verify*); the `RequiresRestart.txt` watch | — |
| 10.4 | Crash recovery: classification, the unverified crash slot, the 5-strike lockout, clean-cycle reset | — |
| 10.5 | The journal + GUI history view | — |
| 10.6 | Discord: hooks, events, live log streams with filters, batching, `429` handling, secret scrubbing; the GUI settings menu | schedules fire and Discord posts with every window closed (regression cases 4 and 9) |

## Phase 11 — provisioning, installer, release, cutover

| Slice | Work | Proof |
|---|---|---|
| 11.1 | Provision a fresh install (own SteamCMD, `app_update 443030`) | — |
| 11.2 | The "Mosaic" installer (Hub + Conan); commit stamp; clean-tree release builds; upgrade flow; autostart (`Run` key) | install and upgrade under a running server, which stays untouched |
| 11.3 | 🖐 Release 2.0.0 to `Om3ni/Mosaic`; rewrite the public README | — |
| 11.4 | 🖐 Cutover: remove `conan_exiles` from the frozen app's config (dated backup) | the frozen PZ app still runs PZ; its game list no longer offers Conan |

---

## The questions this plan asked (all decided; see Decisions)

- **Q1, the test server:** the old Mosaic install as bench. Both installs use ports
  7777/27015, so only one runs at a time.
- **Q2, saves before the Hub and Config:** yes. The safety net arrives the moment you use
  Mosaic daily.
- **Q3, what "proven" means:** the checklist only. The optional soak period was declined.

## Decisions (user, 2026-10-18)

1. **Test bench:** the old Mosaic install, wiped and loaded with the Funcom install's world.
   It's a round trip with your real world.

2. **Return leg:** yes, without snapshotting the Funcom world first.
3. **Saves come right after Milestone A** (Phase 6), before the Hub and Config.
4. **"Proven" = the checklist only:** plan §8, every regression case in `CLAUDE.md` §11
   observed on a real server once, and your mod loop on Mosaic. No trial period.

## Agent recommendations and review notes (2026-10-25)

Requested planning annotations only. Original LOCKED slices, order and decisions
above remain unchanged. Proposed changes below are **not approved amendments**.
Sources: [review evidence](../evidence/plan-review-2026-10-25.md).
Sol = **GPT-6.1 Sol**; Astra = **GPT-6 Astra**; Luna = **GPT-6 Luna**.
Opus = **Claude Opus 5.5**; Sonnet = **Claude Sonnet 5.5**; Fable = **Claude Fable 5.1**.
Model rationale: [main plan](../../MOSAIC-PLAN.md#agent-recommendations--review-note-2026-10-25).

The lead owns the entire slice: design, implementation, negative paths, gates,
evidence and completion report. Luna work is an optional bounded handoff, not a
second policy owner. Assignments do not authorize delegation, implementation, live
actions or release. Resolve findings affecting a slice before implementing it.

**Updated 2026-10-25 to include Claude equally:** the cross-family assignments below
supersede the original OpenAI-only lead recommendations in the two tables that follow.
Their scope, Luna subtasks and proof responsibilities remain. A preferred lead is a
task-fit judgment, not a benchmark winner; its alternative can own the same work end
to end. Preserve context with a capable existing lead rather than switch for a table.
The chosen lead owns all responsibilities previously named for Sol or Astra in a row.

| Phase / step | Preferred lead | Other-family alternative |
|---|---|---|
| 0 Skeleton and gates | Sol | Opus |
| 1 Process facts | Sol | Opus |
| 2 Manager daemon | Opus | Astra |
| Bench outbound / return | Astra | Opus |
| 3 Stop | Astra | Opus |
| 4 Start / Restart | Astra | Opus |
| 5 Minimal GUI / Milestone A | Sol | Sonnet |
| 6 Saves | Opus | Astra |
| 7 Hub | Sonnet | Sol |
| 8 Config | Opus | Sol |
| 9 Mods | Sol | Opus |
| 10 Automation | Opus | Astra |
| 11 Installer / cutover | Opus | Astra |

| Slice | Preferred lead | Other-family alternative | Reason for the starting choice |
|---|---|---|---|
| 0.1 | Sol | Sonnet | Workspace/build wiring. |
| 0.2 | Sol | Opus | Parser and enforcement iteration. |
| 0.3 | Sol | Sonnet | Tool provenance and execution checks. |
| 1.1 | Sol | Opus | Focused Windows identity measurements. |
| 1.2 | Sol | Opus | OS facts and access-failure handling. |
| 1.3 | Sol | Sonnet | Small CLI over verified observations. |
| 2.1 | Astra | Opus | Pipe trust boundary and concurrent clients. |
| 2.2 | Sol | Sonnet | Deterministic generation and gate wiring. |
| 2.3 | Opus | Astra | Integrated identity/recovery state machine. |
| 2.4 | Sol | Opus | CLI wiring and targeted reattach verification. |
| 3.1 | Astra | Opus | Exact stop/exit evidence and save boundary. |
| 3.2 | Astra | Opus | Force authorization and exact process target. |
| 4.1 | Sol | Opus | Concrete preflight failures and fixtures. |
| 4.2 | Astra | Opus | Detached/suspended spawn and child identity. |
| 4.3 | Opus | Astra | Integrating restart with exit classification. |
| 5.1 | Sonnet | Sol | Shared presentation with bounded transport helpers. |
| 5.2 | Sol | Opus | Shell/manager relay and startup races. |
| 6.1 | Opus | Astra | Multi-step destructive operations and recovery. |
| 6.2 | Opus | Astra | Snapshot hooks integrated with lifecycle. |
| 6.3 | Sonnet | Sol | Settled save-screen presentation and command wiring. |
| 7.1 | Sonnet | Sol | Astrolabe presentation and manifest-driven shell. |
| 7.2 | Sol | Opus | Observer connection and truthful reconnect status. |
| 8.1 | Sol | Opus | Measurable parser/writer fidelity; resolve R2 first. |
| 8.2 | Opus | Astra | Durable edits and three-way conflict integration. |
| 8.3 | Sonnet | Sol | Fields/search/filters with settled manager rules. |
| 9.1 | Sol | Opus | Modlist parsing and conflict fixtures. |
| 9.2 | Sol | Opus | SteamCMD subprocess and failure verification. |
| 9.3 | Opus | Sol | Copy/Direct, client restore and cook-guard interactions. |
| 9.4 | Sol | Opus | External-tool arguments and apply-build wiring. |
| 10.1 | Opus | Astra | Restart joins, Abort and lifecycle integration. |
| 10.2 | Opus | Sol | Calendar edge cases and durable scheduling. |
| 10.3 | Sol | Opus | Metadata mechanisms and no-download proof. |
| 10.4 | Opus | Astra | Crash recovery, durable strikes and resets. |
| 10.5 | Sonnet | Sol | History presentation plus bounded journal integration. |
| 10.6 | Sol | Opus | HTTP failure paths, redaction and bounded streams. |
| 11.1 | Sol | Opus | Provisioning and filesystem failure checks. |
| 11.2 | Opus | Astra | Installer/manager recovery across process boundaries. |
| 11.3 | Sonnet | Sol | Operator-facing release material; artifact checks still required. |
| 11.4 | Astra | Opus | Exact-target cutover and frozen-PZ protection. |

**Fable's concrete assignments:** optional lead for R3's recovery-contract investigation
across 2.3, 3.1, 4.3, 6.1, 10.4 and 11.2, especially if Opus/Astra leave contradictions;
preferred independent reviewer of the final regression/evidence ledger before "proven".
Astra is the other-family alternative. Ask for counterexamples, missing evidence and
contradictions from source documents and redacted results, not approval of an author's
summary. Fable produces findings/options; the user decides amendments and acceptance.
Its extra cost/latency is not justified for routine edits or a compulsory pass per slice.

**Live proofs follow the chosen slice lead**, including the unnumbered checks below.
The bench can remain with Astra or Opus. Final evidence review can use Fable or Astra.
These recommendations launch no agents and authorize no live actions. Luna remains a
bounded helper under either family. Cross-family review is optional, not a new gate.

### Original phase rationale (lead choices superseded above)

| Phase / step | Lead | Why |
|---|---|---|
| 0 Skeleton and gates | Sol | Build wiring and enforcement with positive/negative fixtures. |
| 1 Process facts | Sol | Focused Windows work; identity and access failures need careful tests. |
| 2 Manager daemon | Astra | Security, identity and durable reconciliation are foundational. |
| Bench outbound / return | Astra | Exact paths, world preservation and mod parity; approval each occurrence. |
| 3 Stop | Astra | The save-loss boundary; false success is unacceptable. |
| 4 Start / Restart | Astra | Spawn races, detached lifetime and verified-stop ordering. |
| 5 Minimal GUI / Milestone A | Sol | Relay and presentation over an established manager contract. |
| 6 Saves | Astra | Snapshot-first and interruption recovery protect worlds. |
| 7 Hub | Sol | Manifest-driven presentation and trustworthy observer status. |
| 8 Config | Sol | Fidelity and three-way edits; Astra resolves comparison semantics. |
| 9 Mods | Sol | File/update orchestration; Astra checks destructive ordering. |
| 10 Automation | Astra | Multiple triggers, persistence and crash recovery interact. |
| 11 Installer / cutover | Astra | Running-server survival and frozen-app isolation. |

### Slice responsibilities and Luna notes (lead choices superseded above)

| Slice | Lead | Bounded Luna work / lead's critical responsibility |
|---|---|---|
| 0.1 | Sol | Luna: README and ignore-file inventory after layout settles. Sol owns workspace/lint wiring. |
| 0.2 | Sol | Luna: planted-violation fixtures from an approved matrix. Sol owns parsers and gate semantics. |
| 0.3 | Sol | Luna: inventory/copy known source tools and document invocation. Sol checks provenance, redaction and safe execution. Report missing scratchpad sources. |
| 1.1 | Sol | No Luna lead: path identity, creation time, PID reuse and stub/child association. |
| 1.2 | Sol | Luna: format redacted observations. Sol owns access failures and window/port/mutex meaning. |
| 1.3 | Sol | Luna: help/output layout once typed results exist; unknown facts never become invented defaults. |
| 2.1 | Astra | No Luna lead: pipe ACL, observer rejection, handshake, duplicate manager and bounded transport. |
| 2.2 | Sol | Luna: generated-output fixture checks. Sol owns type fidelity and deterministic generation. |
| 2.3 | Astra | No Luna lead: durable identity, adoption, readiness and interrupted-stop reconciliation (R3). |
| 2.4 | Sol | Luna: CLI usage examples. Lead proves recorded reattach separately from Foreign/Adopt. |
| 3.1 | Astra | No Luna lead: current-run exit evidence, process handle, WAL/SHM and copied-db verification. |
| 3.2 | Astra | No Luna lead: explicit authorization, exact process target and always-unverified result. |
| 4.1 | Sol | Luna: fixture inventory. Sol owns collisions, missing executable, unreadable files and refusals. |
| 4.2 | Astra | No Luna lead: suspended spawn failure, Shipping identity, affinity readback and detachment. |
| 4.3 | Astra | No Luna lead: refusal after unverified stop; external clean stop versus crash. |
| 5.1 | Sol | Good Luna task: static components/token extraction. Sol retains client/resync/error semantics. |
| 5.2 | Sol | Luna: settled status/error presentation. Sol owns shell relay, startup race, CSP and reconnect. |
| 6.1 | Astra | No Luna lead: safe slot paths, integrity, interrupted mount/wipe and cleanup failures. |
| 6.2 | Astra | Luna: retention fixtures from decided rules. Lead proves snapshot failure blocks destruction. |
| 6.3 | Sol | Good Luna task: slot list/metadata. Sol wires guarded commands and leads destructive live proof. |
| 7.1 | Sol | Good Luna task: static SVG rings, labels and disabled slots. Sol owns window/manifest plumbing. |
| 7.2 | Sol | Luna: Unknown/disconnected presentation. Sol owns observer connection and launch validation. |
| 8.1 | Sol | Luna: schema extraction from redacted fixtures after type rules settle. Resolve R2 first. |
| 8.2 | Astra | No Luna lead: durable queued bases, read failures, conflicts and stop/start ordering. |
| 8.3 | Sol | Good Luna task: fields/search/filters/raw view. Sol owns masking and conflict-command wiring. |
| 9.1 | Sol | Luna: fixtures from known mod lines. Sol owns path meaning, order and queued conflicts. |
| 9.2 | Sol | No Luna lead: SteamCMD isolation (R1), failed downloads, snapshot ordering and Updating truth. |
| 9.3 | Sol | Good Luna task: build identity display. Sol owns Copy/Direct, reversible client edits and Dev Kit guard (R7). |
| 9.4 | Sol | Luna: operator instructions after commands work. Sol owns arguments/apply-build; external script edits need approval. |
| 10.1 | Astra | No Luna lead: one countdown, join/Abort, RCON unavailable and unverified-stop refusal. |
| 10.2 | Sol | Luna: calendar fixtures from approved outcomes. Sol owns DST, sleep, duplicate slots and restart persistence. |
| 10.3 | Sol | Luna: redacted metadata fixtures. Sol verifies no-download checks; R4 needs an executor owner. |
| 10.4 | Astra | No Luna lead: crash evidence, snapshot failure, persistent strikes, lockout and reset. |
| 10.5 | Sol | Good Luna task: history view/filters. Sol owns bounded journal persistence and accurate records. |
| 10.6 | Sol | Luna: settings/event-label presentation. Sol owns scrubbing, bounded queues, rate limits and follow-not-replay. No actual posts without authorization. |
| 11.1 | Sol | Luna: setup instructions. Sol owns fresh-install failure cleanup and per-install SteamCMD. |
| 11.2 | Astra | Luna: installer wording. Astra owns upgrade/recovery under a running server and PZ isolation. |
| 11.3 | Sol | **Luna lead for prose only:** changelog/public README from proven capability. Sol validates artifacts; publishing needs user authorization. |
| 11.4 | Astra | No Luna lead: exact target, dated backup, narrow edit and PZ coexistence proof. |

**Unnumbered proofs:** Astra leads bench transfer/return and Phase 3/4 live stop/start/
restart proofs. Sol leads GUI, Hub, config and mod-loop live checks; Astra leads save
destruction, crash recovery and installer-under-running-server checks. Luna can collate
redacted results, never turn a planned test into a pass. Milestone A needs the explicit
handoff in R6. Final "proven" acceptance belongs to the user, with Astra assembling
the evidence ledger. Each real-server action still needs approval at the time.

### Review findings — decisions still needed

R numbers refer to the evidence file. These are deviations or missing contracts/proofs,
not permission to rewrite LOCKED designs. Recommendations are drafts.

1. **R1 — High: shared SteamCMD violates instance isolation (9.2, 11.1).**
   ❓ Recommend an install-keyed SteamCMD directory, with a dated layout amendment.
   It costs disk space but preserves the invariant. A shared serialized service saves
   space but changes ownership and the no-sharing rule; it is a larger architecture change.
2. **R2 — High: float32 comparison does not suppress observed noise (8.1, 8.2).**
   ❓ Recommend measuring a bounded comparison rule on known float settings and
   approving its tolerance. A one-representable-step comparison covers the observed
   pairs but is not yet a general rule; it can hide a deliberate small edit. Exact
   comparison preserves differences but creates false conflicts. Also decide how to
   handle defaults written as `1`: decimal-point inference classifies them as integers
   even for multipliers. Do not silently widen the locked type rule.
3. **R3 — High: interrupted-operation recovery is underspecified (2.3, 3.1, 4.3,
   6.1, 10.4, 11.2).** ❓ Recommend a narrow contract for durable stop/operation intent,
   current-run log identity and readiness reconciliation. Test manager loss during
   Starting, Stopping and destructive operations. Alternatively halt interrupted
   orchestration for human resumption: simpler, but changes unattended behavior.
   Neither option may infer Running from identity alone or accept an old exit marker.
4. **R4 — High: game-update execution has no assigned slice.** ❓ Recommend a slice
   alongside 10.3, led by Sol with Astra checking the save boundary: verified stop →
   successful snapshot → game update → verified result → start. Alternatively expand
   9.2 to own both Workshop and game updates: fewer slices, broader responsibility.
   Prove failed snapshot prevents update and failed update cannot report success.
   Fresh provisioning (11.1) does not prove updating an existing server.
5. **R5 — Medium: proof allocation is incomplete.** ❓ Recommend a ledger before
   implementation: all 12 regression cases get a slice, negative checks, live procedure
   and evidence link. Fill each `—` before its slice opens. Allocate RCON-off stop (3),
   recorded reattach/PID reuse (1–2), malformed/version/observer/ACL tests (2), lost pipe
   and GUI reopen (5), Hub reopen (7), two-instance isolation (9), unattended schedules
   and crash lockout (10), upgrade reattach (11). Alternative: collect proofs at final
   acceptance; that risks late discovery of foundational defects.
6. **R6 — Medium: bench-to-DSL handoff and fresh preflight are missing.**
   ❓ Recommend an explicit bench-versus-daily-use distinction and migration-doc
   amendment, fresh build/mod/path/backup checks before transfer, and release of bench
   ownership before DSL adoption at Milestone A. Staying on the bench avoids a handoff
   but changes the decided return/adoption flow. Preserve the user's no-snapshot
   return-leg exception; it is not approval to perform a transfer now.
7. **R7 — Medium: Dev Kit launch has two named owners (9.3).** ❓ Recommend manager-
   owned launch/tracking with the shell relaying the command, keeping the cook guard
   with its owner. Shell-owned launch is possible if the manager observes process
   facts, but needs a lifecycle amendment and explicit launch/guard race handling.
   Resolve before implementing; do not build both owners.

### Review verification and limits

The Python float32 check reproduced R2. Repository status, source documents and final
diff were checked; existing evidence was not rewritten. `tools\gate.bat`: **not run —
absent**, as expected before Phase 0. No runtime or real-server tests were run.
Historical evidence does not prove readiness-by-ports, A2S counts, Steam metadata
checks, affinity inheritance or the new manager. Existing *verify* markers remain.
All proposed behavioral amendments await the user.

## Amendment — accepted review decisions (user, 2026-10-25)

This amendment supersedes conflicting earlier planning notes; original text remains
as history. No implementation or live action is authorized by this documentation edit.

- **R1:** 9.2 and 11.1 use per-install SteamCMD under the manager's per-install data
  directory, as amended in `migration-release.md`. Never the old shared app path.
- **R2:** investigate and propose measured float semantics before 8.1/8.2. No tolerance
  is selected yet; the config amendment withdraws the incorrect equality assertion.
- **R3:** `conan-recovery.md` is the required operation-by-operation draft before 2.3
  and dependent mutations. Open policy/format decisions must be locked before coding.
  - **Updated 2026-10-25, later: LOCKED.** Decisions D1–D9 and D11 taken as recommended, D10
    declined. Its §6 proofs join the per-slice checks: 1–3 and 5 → 2.3; 4 and 6 → 2.3/4.2;
    7 → 6.1; 8 → 9.2; 9–10 → 10.1/10.4; 10a → 4.3/10.4; 11 → 11.2. Saves and automation carry
    dated amendments for D7 and D11. 2.3 may open.
- **R4:** check on manager startup and Conan GUI open, per the automation amendment.
  This does not eliminate the need for update execution. A separate executor slice
  alongside 10.3 remains proposed: snapshot failure blocks update, update failure
  blocks successful launch, and manager loss follows the recovery contract. Sol/Opus
  are suggested leads. Assign its final number/order when that scope is locked.
- **R5:** the proof allocation below is accepted planning work. A slice cannot close
  with an unexplained `—`; it reports passed, failed or not run with evidence.
- **R6:** the old-world outbound/return procedure, the return after Phase 4, and
  Milestone A's mandatory DSL adoption are superseded. User chooses install and world;
  no forced transfer. Milestone A proves the selected development world and mod loop.
  Existing worlds need not migrate, but newly created worlds must persist correctly.
  Exact paths and destructive setup still require per-occurrence authorization.
- **R7:** manager owns Dev Kit launch/tracking/cook guard; GUI relays. Requested
  diagnostics, cook controls, save selection and Funcom button are being designed in
  `conan-dev-workflow.md`. They do not silently expand the acceptance milestone.

### Regression evidence ledger

All rows are **not run**; no implementation exists yet. Each completion record must
link a dated redacted evidence entry with build, install identity, procedure and
observed result. Controlled tests support but do not replace the required live proof.

| CLAUDE §11 case | Owning slices | Required observation |
|---|---|---|
| 1 Save survives Stop/Restart, RCON off | 3.1, 4.3 | Current-run clean exit, no WAL/SHM, integrity on copy, mod-item state survives restart; repeat with RCON off. |
| 2 No clock kills | 3.1, 3.2 | Long silent shutdown is untouched; force path needs explicit approved trigger and reports unverified. |
| 3 Independent windows/truthful state | 5.2, 7.2 | Close/reopen GUI and Hub with server running and mid-stop; lost pipe shows Unknown and reconnect shows actual state. |
| 4 Headless automation | 10.1–10.6 | Schedules, checks, recovery and authorized Discord posts operate with all windows closed. |
| 5 Reattach, no duplicate | 1.1, 2.3–2.4, 11.2 | Manager restart/crash/upgrade under live server; recorded identity automatically reattaches, Foreign requires decision. |
| 6 Collision/duplicate launch | 4.1–4.2 | Existing process and independently occupied ports prevent spawn; original server remains untouched. |
| 7 File ownership/conflicts | 8.1–8.3, 9.1–9.4 | No running-server writes; queued edit versus in-game/hand edit shows the three-way conflict. |
| 8 Snapshot before destruction | 6.1–6.3, 9.2/9.4, proposed R4 executor | Mount/wipe/update refuse on failed snapshot; successful operation retains its recovery copy. |
| 9 Crash lockout | 4.3, 10.4 | Five consecutive recovery attempts then lockout; integrity failure locks out immediately; clean external stop never recovers. |
| 10 Protocol/observer boundary | 2.1–2.2, 7.2 | Malformed request, wrong version and observer commands are refused with typed errors against the real manager. |
| 11 Accurate failures | 3.1–4.3, 6.1, 8.1–8.2, 9.2/9.4, R4 executor | Failed save/update, lost RCON/pipe, invalid paths, read denial, occupied port and interrupted shutdown yield truthful results. |
| 12 Instance/game isolation | 2.1, 6.1, 9.2, 11.1–11.4 | Two Conan installs remain independent; PZ coexistence and cutover preserve the frozen app. |

### Per-slice checks supplementing the original Proof column

| Slices | Required focused checks before close |
|---|---|
| 0.1, 0.2, 0.3 | Empty builds; each documented gate has positive/negative fixtures and fails for its own reason; evidence tools have known source, correct invocation and safe failure. Missing tools are not run. |
| 1.1, 1.2, 1.3 | Missing/stale/reused PID, inaccessible process, path aliases, stub/child relation, window/port mismatch; compare real read-only facts to Windows. |
| 2.1, 2.2 | Same-install duplicate manager; current-user ACL/remote rejection; fragmented/oversized/malformed input, wrong version, observer commands, slow/lost client; stale generated bindings. |
| 2.3, 2.4 | Recorded reattach versus Foreign/Adopt; corrupt/missing record, permission failure, Starting/Stopping manager loss; replay/lost reply cannot duplicate effects. |
| 3.1, 3.2 | Missing executable/window, failed stop delivery, process exit, old log marker, rotated/unreadable log, WAL/SHM and failed integrity; force never reports verified. |
| 4.1, 4.2, 4.3 | Port/folder collision, failed/suspended spawn, Shipping never appears, affinity readback, readiness measurement, missing mod, interrupted restart and clean external exit. |
| 5.1, 5.2 | Theme/token gates, transport error/revision resync, failed manager spawn, version mismatch, CSP and close/reopen/lost-pipe behavior. |
| 6.1, 6.2, 6.3 | Unsafe/duplicate slot names, corrupt manifest/db, partial copy, disk full, snapshot failure, retention, interrupted mount/wipe, accurate guarded UI; approved live mount/wipe round trip within chosen test world. |
| 7.1, 7.2 | Missing/invalid manifest/executable, disabled titles, theme-generated accent, DPI/drag, denied observer command and Hub close/reopen under running server. |
| 8.1, 8.2, 8.3 | Byte-preserving round trip, unknown/duplicate keys, malformed/read-denied input, approved numeric comparisons, write failure, durable queue/conflict after in-game edit and masked raw view. |
| 9.1, 9.2, 9.3, 9.4 | Mod order/conflicts, missing source, isolated SteamCMD, failed download/copy, cook guard, source changing during copy/boot, client closed/restore rules, validated script args and end-to-end mod loop. |
| 10.1, 10.2, 10.3 | Joined/aborted triggers, absent RCON, A2S measurement, DST/sleep/missed slots, minimum uptime, startup/GUI checks, offline/malformed metadata, checks without download side effects. |
| 10.4, 10.5, 10.6 | Persistent strikes/reset, failed crash snapshot, clean exit, bounded/rotated journal, secret scrubbing, rate-limit/retry/queue bounds, log rotation and no historical replay. |
| 11.1, 11.2, 11.3, 11.4 | Provision failure, upgrade with server alive and active-operation handling, autostart, commit stamp/dirty-tree refusal, release artifact identity and backup/narrow PZ cutover. Publishing remains separately authorized. |

## Amendment — user decision, 2026-10-25 (slice 2.3 review)

A first version of the crash record (`conan-recovery.md` §4.10; amendment of the same date,
item 4) is built in 2.3. Proof 10a's two cases are proven there against the stand-in
(`games/conan/manager/tests/overwatch.rs`). 4.3 and 10.4 keep the rest of §4.10: the vitals
window and the active operation and countdown.

## Amendment — user decisions, 2026-11-08 (slice 4.2)

1. **Affinity and priority leave 4.2** for the slice in which a GUI first writes Mosaic's own
   settings (`conan-lifecycle.md`, amendment of the same date, item 2). 4.2 delivers the
   suspended start they'll apply in.
2. **Tests in which a manager starts a server run outside cargo's job.** Cargo runs every test
   inside a Windows job that forbids leaving it, and a manager refuses to start a server inside
   one (`manager_in_job`). Those tests are `#[ignore]`d under `cargo test`, and
   `tools\Gates\cargo-test.bat` then runs every ignored test directly
   (`tools\Gates\outside-cargo.py`). In this repository `#[ignore]` means "runs outside cargo's
   job", never "skip". A planted fixture proves an ignored test that fails still fails the
   gate.
3. **The live boot of 4.2 is on the Funcom DSL test install** (the user's choice), with
   non-default ports: it settles the *verify* on `-Port=`/`-QueryPort=`.

## Amendment — user decision, 2026-11-08, later (slice 4.3 opening)

The rest of `conan-recovery.md` §4.10 that the 2.3 amendment left to "4.3 and 10.4" is divided:
**4.3** adds the active operation to the crash record; **10.1** the countdown, which it brings;
**10.4** the trailing vitals window (`vitals.jsonl`), which crash recovery reads.

## Amendment — user approval, 2026-11-17: live proof recorded in the regression ledger

The regression evidence ledger above says every row is not run. Live proof now exists for parts
of four cases, each on a real install with the user's approval at the time. Controlled
(stand-in) proof of the rest of each row is in the tests and isn't counted here.

| CLAUDE §11 case | Live proof so far | Still to observe live |
|---|---|---|
| 1 Save survives Stop/Restart, RCON off | Stop: clean exit, no `-wal`/`-shm`, integrity ok on a copy, RCON off (`conan-live-stop-2026-10-26.md`). Restart, twice: each a verified stop, then a start, RCON off (`conan-restart-2026-11-17.md`). | The mod item keeping its logic across Mosaic restarts: deferred by the user until a GUI exists (2026-11-17). |
| 2 No clock kills | 3 min 41 s of log silence waited through (`conan-live-stop-2026-10-26.md`); teardowns of up to 3 min 35 s (`conan-restart-2026-11-17.md`). | A force on a real server, explicitly requested, ending unverified. |
| 5 Reattach, no duplicate | A Foreign server adopted by its PID and creation time (`conan-live-stop-2026-10-26.md`); a manager killed under a running server it started, the next reattaching by the record (`conan-start-2026-11-08.md`). | A manager upgrade under a running server (11.2). |
| 6 Collision/duplicate launch | A second Start refused while the server runs (`already_running`); a port held by another process refused (`port_in_use`), nothing spawned (`conan-restart-2026-11-17.md`). | A start refused by a process from the install that Mosaic doesn't manage. |

Every other case remains **not run**.

## Amendment — user approval, 2026-11-17, later: live proof of case 3, mid-stop

Slice 5.2's live proof, approved by the user for the run, adds a row to the table above.

| CLAUDE §11 case | Live proof so far | Still to observe live |
|---|---|---|
| 3 Independent windows/truthful state | The Conan window closed while the server was stopping, then reopened: the manager and the server untouched, and the window showing Stopping, then Stopped and verified, at once (`conan-window-2026-11-17.md`). | The window closed and reopened with the server Running; a lost manager shown as Unknown under a real server, then the true state; the Hub's half (7.2). |

## Amendment — user approval, 2026-11-18: Milestone A is the dev loop

Source: `conan-dev-workflow.md`, update of 2026-11-17 (decisions 1–35). Approved by the user on
2026-11-18, with the points marked Decided. The text above stays as history. ❓ marks a point
still open, with a recommendation.

1. **Milestone A is redefined.** It was "Cook → Restart → test works" after slice 5.2. The user
   tested that against the real loop on 2026-11-17 and it falls far short. Milestone A is now
   reached when the eleven steps below are built and proven. This supersedes Decision 3 of
   2026-10-18 ("Saves come right after Milestone A": saves are now inside it) and the
   2026-10-25 R7 note that the dev-workflow controls "do not silently expand the acceptance
   milestone": the user has expanded it, explicitly. `MOSAIC-PLAN.md` §8's "proven" is
   unchanged.

2. **The order.** Existing slice numbers are kept, so the ledger and the per-slice checks above
   still point at them; a step with no slice number is new work.

   | Step | Work | Slices it carries | Decisions | Needed before it opens |
   |---|---|---|---|---|
   | A1 | The Overwatch rename | new | 29 | the naming proposal, and the contracts it touches (mutex, pipe, data folder) |
   | A2 | Saves: the slot engine and the snapshot after every verified stop | 6.1, 6.2 | 24 | — |
   | A3 | The emergency kill and its restore offer | amends 3.2; the restore list is the first piece of 6.3's screen | 27 | 🖐 a kill of a Running server on the test install |
   | A4 | The mod list in the window; Workshop downloads at start; the update check and apply at every start and restart | 9.1, 9.2, Copy/Direct from 9.3, and the update executor R4 asked for | 3, 11, 12, 13, 23, 26, 28, 31 | Steam's image host; `modinfo.json` through the `.pak`'s index; `app_info_print` (*verify*) |
   | A5 | The server console and the server panel | new | 5, 22 | where each reading comes from (players, FPS): *verify* |
   | A6 | The RCON console, the RCON toggle and password | new (the RCON client 10.1 would have brought) | 4, 21, 30 | whether Conan's RCON accepts two clients at once |
   | A7 | Settings: the fields, the editable raw view, max players | 8.1–8.3 as amended | 8, 16, 32 | R2's float rule; which max-players setting the server honours |
   | A8 | Setting up a server: a fresh install, and copying a setup | 11.1, moved; the copy is new | 8, 33 | 🖐 SteamCMD against a new folder |
   | A9 | Schedules, whole | 10.1, 10.2, 10.3 | 9, 34 | A2S player count (*verify*) |
   | A10 | The Dev Kit launch, the cook guard, the build-identity panel | the rest of 9.3 | 7, 15 | — |
   | A11 | The deploy tab: cook and push inside Mosaic | 9.4, replaced | 10, 14, 25, 35 | the DSL client test (decision 35); a recovery-contract amendment for the cook and the push |

   **After Milestone A:** the Hub (7), the rest of automation (10.4–10.6), the rest of the Saves
   screen (6.3), multihome and the map setting (decisions 17, 19), the client launch
   (decision 6), then the installer, release and cutover (11.2–11.4).

3. **Slice text this changes:**
   - **3.2** gains the emergency kill (`conan-lifecycle.md`, amendment of the same date).
   - **8.3**'s "read-only raw view" becomes an editable one (`conan-config.md` and
     `gui-plumbing.md`, amendments of the same date).
   - **9.2** also carries the update check and apply at every start and restart
     (`conan-automation.md`, amendment of the same date). Its SteamCMD path is the per-install
     one of the 2026-10-25 amendment (R1), not the `C:\Mosaic\Conan\steamcmd\` in the table.
   - **9.3** is split: Copy/Direct go to A4; the Dev Kit launch, the cook guard and the
     build-identity panel to A10; the client toggle waits for the client test's result (A11).
   - **9.4** ("Deploy(t) as an external tool") is replaced by deployment inside Mosaic
     (`conan-lifecycle.md`, amendment of the same date).
   - **11.1** moves to A8.

4. **What Milestone A doesn't hold, said plainly:**
   - **Crash recovery (10.4), Discord (10.6) and the Hub** come after it. Until 10.4 a crash is
     classified and shown, never restarted.
   - **The restart engine arrives at A9.** Between A4 and A9, a change found while the server
     runs (a `modlist.txt` edited outside Mosaic, an update found by a manual check) is shown
     as pending and applied at the next stop; there's no countdown yet.

5. **CPU affinity and priority aren't placed.** The 2026-11-08 amendment moved them to "the
   slice in which a GUI first writes Mosaic's own settings", and the draft's order doesn't name
   them. **Decided (user, 2026-11-18): after Milestone A, with multihome and the map.** The dev loop doesn't
   need them, and their *verify* (the stub may reset the mask) needs its own live run. The
   alternative was A7.

6. **The regression ledger's owning slices** gain: case 2, A3 (an emergency kill is explicit and
   ends unverified); case 7, A4 and A7 (pending mod edits; raw edits); case 8, A2, A3 (the
   restore snapshots the killed world first) and A4 (the update at a start). No case's wording
   changes. Case 3's remaining live proofs (the window closed and reopened with the server
   Running; a lost manager shown as Unknown) are taken at the first live run a step needs.

## Amendment — user decisions, 2026-11-18, later: the manager is the Overwatch (step A1)

What this doc calls "the manager" is the Overwatch. Its Conan program is `DLO.exe` (it was
`mosaic-conan.exe`), its crate `conan-dlo`, and the module `overwatch.rs` is `watchkeeper.rs`.
The wire's `manager_*` names are `overwatch_*`, at protocol version 2. The mutex and pipe names,
the data folder and every record on disk are unchanged. The text above keeps the old names as
history. Details: `conan-lifecycle.md`, amendment of the same date.

## Amendment — user decision, 2026-12-21: step A11 is cut

The user's PC upgrade lets him cook and upload from the Dev Kit itself, so Mosaic needs no deploy
tab: "We can cut Deploy out." (user, 2026-12-21). **Milestone A now ends at A10** (the Dev Kit
launch, the cook guard, the build-identity panel). The step table of 2026-11-18 above stays as
history.

What follows from the cut:
- **A11 and slice 9.4 are not built.** Decisions 10, 14 and 25 (`conan-dev-workflow.md`) lose
  the step that carried them; the external-tool path 9.4 once named is not restored either.
- **What waited only for A11 lapses:** the `conan-recovery.md` amendment for Mosaic's cook and
  push, and the choice of Steam library for the upload helper (`conan-lifecycle.md`, amendment
  of 2026-11-18, item 7).
- **The client toggle and the DSL client test (decision 35)** were sequenced behind A11 (item 3
  of the 2026-11-18 amendment). **Decided (user, 2026-12-21): both are dropped**, not parked:
  "Honestly, we dont even need that anymore."
- **The user's stated end goal** (2026-12-21, not yet scoped): the launcher's core functionality,
  reachable securely and natively from a phone as a PWA. That is remote access, which `CLAUDE.md`
  §8 says comes with authentication; it needs its own design before any slice.
- **A10's cook guard stays.** A cook started in the Dev Kit still writes the mod files a server
  may be using, so the guard is a process fact about the Dev Kit, whoever starts the cook.

## Amendment — user decisions, 2026-12-24: step A8 is the Setup box

The user, shown the old launcher's Home "Setup & paths" box and its Saves tab: "Wipe World, and
set new world up, would close A8 cleanly". Asked to keep the fresh install for the bare-metal box
too: "Yes. And the official conan launcher is on the bare metal. So, we also need a way to mount a
world from path" (2026-12-24). The step table of 2026-11-18 above stays as history.

**A8 is now a "Setup & paths" box at the bottom of Home** (`ui-spec.md` already places Setup there):
1. The install's paths, each with its tick, and its branch.
2. **Wipe world…**, with a confirm. The world goes into a slot first (`conan-saves.md` §5), so it is
   never deleted. Then the new world is set up from what A7 already edits (map, name, Essentials).
3. **Mount a world from a path:** a world file anywhere on the machine, such as the one Funcom's
   launcher runs on the bare-metal box, put in place through the mount that exists
   (`conan-saves.md` §4): the current world is snapshotted first.
4. **Set up a new server…:** a fresh install into an empty folder with Mosaic's own SteamCMD
   (slice 11.1).

**Moved after Milestone A:** copying one install's setup into another (decision 33's second half),
and the Saves screen (6.3), which gains the user's idea of Restore living there.

**An existing install needs none of this:** a folder Funcom's launcher already set up is added with
"Add an install…" as today, its world in place.

**Decided (user, 2026-12-24: "All recommended."): every point below as recommended.** This
amendment is **LOCKED**.

**The points, as recommended and decided:**
1. **Who runs the fresh install's download.** Recommended: the window adds the empty folder as an
   install, which starts its Overwatch, and the Overwatch runs the download as its first operation.
   SteamCMD stays in the Overwatch and survives the window closing (`CLAUDE.md` §3).
2. **The folder.** Recommended: it must be empty or not exist yet; anything else is refused, so a
   fresh install never lands on top of files.
3. **The branch.** Recommended: chosen in the same dialog, Enhanced by default, since the user's
   client is Enhanced.
4. **A failed or interrupted download.** Recommended: the folder is left as it is and reported,
   and Retry resumes it (SteamCMD resumes). Mosaic never deletes it.
5. **Mount from a path, what is picked.** Recommended: a `.db` file. It is copied with any `-wal`
   and `-shm` beside it into staging, folded and checked on the copy as a capture is
   (`conan-saves.md` §3). The source is never written to, and `serveruid.txt` never comes along.
6. **A source a server is using.** Recommended: refused when a running Conan server's install holds
   the file, which the census already sees. Its build is shown as unknown, which a confirm accepts,
   like a build mismatch (`conan-saves.md` §4.2).
7. **A modded world on an install without those mods.** What Conan does to modded items then is
   *verify*. Recommended: a warning in the confirm, nothing more; the source and the snapshot both
   survive whatever the first start does.

**Later the same day, the user approved how point 1 is built** ("Yes", asked whether to add a "Not
installed" state). An Overwatch serves a folder without the stub only when it was laid for a new
server (`slipway.rs`): `DLO serve --lay enhanced|legacy` checks the folder is empty or new, puts
the branch in the standing orders and marks the lay in the quarters; a restarted Overwatch serves
the marked folder, and nothing else without a stub. While the stub is missing the state is
**Not installed** (protocol `not_installed`): Start, settings, mount, wipe and Update are refused
with `not_installed`, and only `provision` is allowed. `provision` is the update operation with the
branch's latest build as its plan and no snapshot (there is no world); it is verified by Steam's
manifest as an update is. The mark goes when that first download verifies (journal `server_installed`), not when the stub
appears: SteamCMD writes the stub before the download is whole.

## Amendment — user decision, 2026-12-26: step A10 is cut

Asked whether A10 is still needed: the cook guard has nothing left to block since A11 took Mosaic's
Cook button away, a cook in the Dev Kit doesn't reach a running server (mods are extracted at boot,
`CLAUDE.md` §9), and the Dev Kit launch existed for a memory fight with the server. The user: the
memory fight "isn't" real on the upgraded PC; "I think it's safe to cut it." (2026-12-26).
**A10 is not built:** the Dev Kit launch and its reopen watcher, the cook guard, and the
build-identity panel (the rest of slice 9.3; `conan-dev-workflow.md` decisions 7 and 15,
`conan-mods.md` §5). **Milestone A ends at A9.** The step table above stays as history.
