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
