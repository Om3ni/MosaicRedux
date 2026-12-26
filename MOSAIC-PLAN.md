# Mosaic — monorepo plan

Living design record. Decisions are added section by section as they're made, and a
section marked **LOCKED** is not relitigated. Started 2026-10-17.

**Precedence:** the rules now live in `CLAUDE.md` (invariants, facts, gates) and `AGENTS.md`
(working agreement), written 2026-10-18 in the shape of the user's drafts with the
decisions recorded here. This file and `docs/design/` own the architecture. Within this
file, a later decision overrides an earlier one.

## Why this repo exists

The first Mosaic (`C:\VSCodeProjects\conan-server-launcher`) ran two unrelated games,
servers and workflows from one shell, and tied their machinery together. That served
neither game well. PZ got the development and Conan was left behind: Conan's stop
force-kills the server without letting it save, and its helpers are copied across the
codebase. See `docs/audit-2026-10-17.md`.

The fix: each game owns its whole vertical, a shared core is held to a firm placement
rule, gates enforce that rule, and the Hub launches games without hosting them. The model
is Requiem of the Dead and RFTDCore.

## 1. Architecture — LOCKED (2026-10-17): option C

**Each game ships its own manager and its own GUI. The Hub is a launcher with live status.**

- **Manager.**
  - A headless Rust program that owns its game's server lifecycle, supervision, saves,
    mods, updates, config and schedules.
  - It runs with no window open and exposes a CLI plus a local API.
  - Deploy(t) and other scripts can drive it.
- **GUI app.**
  - Tauri + Svelte. A client of its own game's manager, presentation only.
  - It ships together with its manager, so the contract between them is private to the
    game, not a public multi-game API.
- **Hub.**
  - Launches game GUIs and shows live status by asking each manager a tiny status query.
  - It never hosts a game's screens, never supervises a server, and never names a game in
    code. Game knowledge reaches it only through a **manifest** each game ships: name, exe,
    palette, status address. The eight greyed titles are manifests with no exe.
- **Why not B** (headless managers + one GUI Hub): it puts both games' screens back into one
  app and one release. That's the one-shell mistake again, one layer up.
- **Why not A** (separate GUI apps, no managers): closing the window stops the guarding, and
  there is nothing headless for scripts or remote control to talk to.
- **Made non-optional by C:**
  - The GUI and manager perform a version handshake.
  - A manager restart or upgrade reattaches to a running server without touching it.
  - The Hub, managers and servers have three independent lifecycles: closing the Hub or a
    GUI never stops a manager or a server.
- **Simultaneous operation** of Conan and PZ is a first-class requirement.

## 2. Repo and stack — LOCKED (2026-10-17)

- **One repo:** `C:\VSCodeProjects\Mosaic`, with Cargo and npm workspaces. **Fresh
  history**: the old repo keeps everything that came before.
- **Managers:** Rust.
- **GUIs and the Hub:** Tauri + Svelte + TypeScript (strict) + **vanilla-extract**, which
  owns styling and tokens. No parallel CSS system.

```
Mosaic/
  CLAUDE.md  AGENTS.md  README.md   rules (shape from the user's drafts)
  Cargo.toml  package.json          workspaces
  core/          shared Rust crates: fs · ini · text · time · process · steamcmd ·
                 workshop · appinfo · rcon · lifecycle engine · events · discord ·
                 manager-protocol plumbing (each only once a second consumer exists;
                 the backup/slot engine starts in games/conan and is promoted when PZ
                 arrives, per §4)
  ui/            shared Svelte + vanilla-extract: the look, theme contract,
                 components, format helpers
  hub/           the launcher: astrolabe, reads game manifests, live status
  games/
    conan/
      manager/   Rust: domain → service → CLI/API
      app/       Tauri + Svelte GUI, a client of the manager
      manifest   name · exe · palette · status address
    zomboid/     (later — see §3)
  tools/
    gate.bat     every gate, one exit code
    Gates/       check-helpers · check-layers · cargo test/clippy · svelte-check
    Deploy Tools/   (later phase)
  docs/          plans, audit, reference/
```

## 3. Scope and order — LOCKED (2026-10-17)

- **First: Conan and the Hub, both proven.**
- **PZ:** the frozen app stays in `conan-server-launcher` at tag `pz-frozen`. That tag is
  the exact source of the `C:\Mosaic\mosaic.exe` running since 2026-08-03. Until a PZ
  manager exists, the Hub shows it as a launch-only manifest entry. **PZ manager work
  starts only after Conan is proven.**
- **Later phases:**
  - Universal Deploy(t).py: cook and upload for every game, walking each game's mod
    folders. Source: `C:\Unreal Projects\TheDeadwood\Scripts\Deploy(t).py`.
  - Remote providers (GPORTAL, Indifferent Broccoli).
  - The other eight games.
  - *Possible, not scoped:* checking Mosaic from a phone (the user, 2026-11-23: "would not be a
    terrible feature to plan"). It's the remote access `CLAUDE.md` §8 names, so authentication
    comes first; today the Overwatch's pipe is local and current-user only.

### Amendment — user decision, 2026-12-26: website access comes before the Hub

Reaching Mosaic from a browser and a phone is no longer "possible, not scoped". It is designed in
`docs/design/remote-access.md` (LOCKED 2026-12-26) and is **built after Milestone A and before the Hub**
(the user: "Build this before the hub as the hub is for launching multiple games adn this is ops for the
launcher"). The rest of this section stands.

## 4. Shared code placement — LOCKED (2026-10-17)

RotD §5, carried over. **The rule's text now lives in `CLAUDE.md` §5** (moved 2026-10-18 so
it has one home).

## 5. Discipline rules — moved to `CLAUDE.md` (2026-10-18)

- The discipline rules (former 1–7): `CLAUDE.md` §6–7.
- **Process truth, not clocks** (former rule 8, LOCKED 2026-10-17): `CLAUDE.md` §2.
- The gates (former rule 9): `CLAUDE.md` §10. That adds clippy's `unwrap_used`/`expect_used`
  to enforce the error policy.

## 6. Look — LOCKED (2026-10-17)

- **One look shared by every game's GUI: the current Mosaic look** (the old app's
  `src/app.css`: dark panels, rounded cards, pill status, the same buttons, fields, console
  and toasts). *(Revised 2026-10-18: the Sigil Remote reference is dropped. The file
  `docs/reference/app-look-sigil-remote.png` is no longer a reference.)*
- **The shared styling lives outside the apps,** in `ui/`, with no colour of its own: it only
  reads the theme contract's tokens.
- **The colouring lives inside each app** (`games/<game>/app/`), because that's what differs:
  - Conan: **today's colouring, unchanged:** dark slate with the ember-orange accent (the old
    `app.css` values)
  - PZ: **steel + dark purples/blues** (when its app is built)
- **The Hub is unchanged:** the gold astrolabe from `docs/reference/hub-astrolabe.png` (§7).
- Details: `docs/design/gui-plumbing.md` §6.

## 7. Hub launcher — LOCKED (2026-10-17)

- **The astrolabe,** per `docs/reference/hub-astrolabe.png`. The PNG has a real
  transparent background.
- **A floating, frameless, transparent window.** Drag it by the ring; a small close mark.
- **Ten even slots.** Conan at 12, PZ at 6.
  - Clockwise between them: Craftopia, Dinkum, Enshrouded, Grounded.
  - Then from 6 back up to 12: Palia, Palworld, Subnautica 2, V Rising.
  - Unbuilt games are greyed, unclickable titles.
- **How it's built:** the line art (rings, crosshair, ticks, nodes) is SVG, so each node
  can light up in its game's colour and stay sharp at any DPI. Only the textured centre
  disc is a bitmap. The centre shows the selected game, its live status and its Launch
  button.
- Earlier ring mockup in Mosaic's old palette (superseded by the astrolabe art):
  https://claude.ai/artifact/At4aF9T8sNjXRMZxnXLYfW

## 8. What "proven" means — LOCKED (user, 2026-10-18)

**Proven = all three, with no waiting period:**
1. Every item below.
2. Every regression case in `CLAUDE.md` §11, observed on a real server at least once.
3. Your mod loop running on Mosaic, not Funcom's launcher.

Then come the 2.0.0 release and the cutover. The order of work is
`docs/design/build-plan.md` (LOCKED).

- **Conan:**
  - Stop and Restart never lose a save, every time. Proven by a complete exit sequence
    (`Engine exit requested` → teardown → `LogExit: Exiting.` → `Log file closed`), the
    process gone, and `PRAGMA integrity_check` = ok. Observed under Funcom's launcher
    2026-10-17: the full exit took 68 s, including ~59 s with no log output. An exit
    without the final lines was cut short (as on 2026-09-28: killed 3.5 s in).
  - With RCON disabled, saving still works or is reported as unavailable. Never a silent
    loss.
  - The manager keeps supervising and running schedules with every window closed.
  - A manager restart reattaches to a running server without touching it.
  - The cook → push → pull → restart loop works end to end.
  - Conan reaches parity with what PZ has (audit §3).
- **Hub:**
  - Launches the Conan GUI and the frozen PZ app.
  - Shows Conan's live status from its manager.
  - Closing it affects nothing.

## 9. Design topics still to decide (in order)

1. **Conan manager lifecycle — LOCKED: `docs/design/conan-lifecycle.md`** (2026-10-17). It also covers launching the Dev Kit, Deploy(t) integration, CPU affinity,
   and the LLM-dock position.
   - Who starts the manager and how it survives GUI close.
   - The version handshake and reattach.
   - Server start, stop, save and restart. The save-loss bug lives here:
     - Stop sends RCON `SaveWorld`, then an immediate `taskkill /F`.
     - With `RconEnabled=False`, it never even sends `SaveWorld`.
     - **Vendor evidence** (`docs/evidence/conan-official-launcher-shutdown.md`): Funcom's
       own launcher stops the server by posting `WM_CLOSE` to its window. No RCON is
       involved, and there's no kill. RCON is only for warnings. It force-kills only in an
       opt-in "Zombie Check" for a server that has stopped answering. That gives a graceful
       stop that doesn't depend on RCON, which is what the "RCON off must still save"
       requirement needs.
     - **Observed end to end** under the vendor launcher (2026-10-17):
       - the target window is `Conan Exiles Control Window`
       - a clean exit took 68 s and **included ~59 s of total log silence**
       - the resulting save passed `integrity_check`

       Design consequence (§5 rule 8): completion, progress and stalls are judged from the
       process (the exit signal, CPU/IO counters). Never from log silence or elapsed time.
     - Still to measure: the save duration on a large, populated world.
2. **Conan config — LOCKED: `docs/design/conan-config.md`** (2026-10-17). Evidence:
   `docs/evidence/conan-config-writes.md`. While the server runs, it owns its files. It
   writes back its in-memory settings on every in-game change and at exit, and discards
   anything written after boot.
3. **Conan saves — LOCKED: `docs/design/conan-saves.md`** (2026-10-18). Ports the PZ app's
   slot pattern (capture / mount / wipe / list / delete; slots are the worlds). Evidence:
   `docs/evidence/conan-saves.md`. Key finding: an integrity check doesn't prove the game
   state is complete (the killed world passes it), so verification needs a clean exit.
4. **Conan mods and the dev loop — LOCKED: `docs/design/conan-mods.md`** (2026-10-18). Evidence: `docs/evidence/conan-mods.md`. The server extracts mods into
   `Saved\ExtractedMods\` at boot, so the 16:12 swap didn't reach the running server and the
   A/B isolates the kill. The user's loop with the official launcher already loads the cook
   output directly.
5. **Automation in the manager — LOCKED: `docs/design/conan-automation.md`** (2026-10-18).
   Evidence: `docs/evidence/conan-automation.md`. Amends lifecycle §2 ("Failed" → Crashed /
   Stopped outside Mosaic). Discord = per-hook settings menu (events + live log streams),
   superseding the July "no per-event toggles" rule. Key findings:
   the PZ app's automation lives in the window (a 1-s frontend tick); Funcom's Zombie Check
   flagged a healthy graceful shutdown as "not answering" (log-silence based); a clean exit
   can come from outside any launcher; Conan writes a ready-made admin audit log.
6. **GUI plumbing — LOCKED: `docs/design/gui-plumbing.md`** (2026-10-18). Look revised:
   the current Mosaic look shared via `ui/`, colours in each app, Conan unchanged, Sigil
   Remote dropped (§6).
   Evidence: `docs/evidence/pz-gui-plumbing.md`. The GUI computes nothing about the server:
   a named pipe, newline-delimited JSON, a full snapshot with revision on every change, `can`
   flags with reason codes, typed errors, TS generated from Rust, the Tauri shell as a pure
   relay, `ui/` helpers with one home each, a vanilla-extract theme contract filled from each
   manifest. Also answers the two open questions below (recommendations updated there).
7. **Migration and release — LOCKED: `docs/design/migration-release.md`** (2026-10-18).
   Adopt the DSL test install first; apps in `C:\Mosaic\{Hub,Conan}`, the manager's own
   SteamCMD; one "Mosaic" installer at 2.0.0; dependencies approved.
   Evidence: `docs/evidence/migration-release.md`. Findings: the old Conan
   slice holds nothing to import but the install path (migration = adoption);
   `C:\Mosaic\Mosaic-Backups` is the frozen PZ app's slot store, listed with no game filter;
   the installed `mosaic.exe` was built from the `pz-frozen` tree but shares the label 1.1.0
   with a different published binary; the frozen app's Conan Stop kills every Conan server
   on the PC by image name.

**Decided 2026-10-18 (were open):**
- **Build order:** the Conan manager is a separate process from day one. The locked CLI
  needs a running manager to reach, and the DSL covers the dev loop meanwhile
  (`gui-plumbing.md` §8).
- **TypeScript bindings are generated from Rust,** from the manager's protocol types, not
  via tauri-specta. The GUI talks to the manager, not to Tauri commands
  (`gui-plumbing.md` §3).

## References

- `docs/audit-2026-10-17.md`: duplicated helpers, layer violations, Conan gaps vs PZ, and
  a candidate inventory for core.
- Evidence of the Conan save loss (saves and logs):
  `C:\Mosaic\Mosaic-Backups\conan-evidence-2026-10-17\`
- RotD working rules: `C:\VSCodeProjects\RequiemoftheDead\CLAUDE.md` §5, §7, §9–12;
  the helper gate: `tools\Gates\check-helpers.py`.
- Shape of the rule files: the user's CLAUDE.md / AGENTS.md drafts (2026-10-17). Write the
  real files in that shape, without restating rules across both.

## Agent recommendations — review note (2026-10-25)

Requested staffing notes, not changes to LOCKED architecture or permission to open a
phase. The user remains the architect. No agents were launched for this review.

**Updated 2026-10-25: Claude and Codex are equal candidates.** Sol = **GPT-6.1 Sol**;
Astra = **GPT-6 Astra**; Luna = **GPT-6 Luna**; Opus = **Claude Opus 5.5**;
Sonnet = **Claude Sonnet 5.5**; Fable = **Claude Fable 5.1**.
Broad roles follow the [OpenAI guide](https://developers.openai.com/api/docs/guides/model-selection)
and [Anthropic guide](https://platform.claude.com/docs/en/about-claude/models/choosing-a-model),
read 2026-10-25. Assignments are task-fit recommendations, not measured superiority
on Mosaic. A capable agent already holding the slice's context may be the better
choice than switching to the preferred model below.

I recommend Opus for integrated recovery/state-machine work, Sonnet for settled
presentation-heavy work, Sol for tooling and focused OS integration, and Astra for
stop/spawn and trust boundaries. Fable is worth its extra time/budget for unresolved
cross-document recovery analysis and independent acceptance review. Luna remains
useful for bounded fixtures and presentation. These are starting choices to test,
not exclusive capabilities or a vendor ranking. Account costs/access were not checked.

Each row names one preferred lead and an alternative from the other family, not two
simultaneous owners. An optional independent review is useful on high-risk slices:
Astra checks Claude's work; Opus/Fable checks Codex's work against original evidence.
This is a tool for the sole maintainer, not a new approval gate. The same tests apply.
Suggested effort: Astra high, Sol medium-to-high, Luna medium; Claude at its supported
default, increased for demonstrated gaps. No automatic switching or delegation.

| Section | Preferred lead | Other-family alternative | Luna note / rationale |
|---|---|---|---|
| Why this repo exists | Sonnet | Sol | Luna: source/link checking against the audit; preserve history. |
| §1 Architecture | Opus | Astra | Independent processes and trust boundaries; Luna can maintain an approved diagram. |
| §2 Repo and stack | Sol | Opus | Luna: workspace documentation after paths/commands are verified. |
| §3 Scope and order | Sonnet | Sol | Luna: completion tracking. Only the user opens later phases. |
| §4 Shared code placement | Opus | Sol | Luna: consumer inventory; lead verifies matching contracts. |
| §5 Discipline and gates | Sol | Opus | Luna: approved fixtures; lead owns gate semantics. |
| §6 Look | Sonnet | Sol | Good Luna work: token inventory and faithful presentation. |
| §7 Hub launcher | Sonnet | Sol | Luna: static astrolabe; lead owns launch/status behavior. |
| §8 Proven | Fable | Astra | Independent evidence review; Luna maintains the ledger. |
| §9.1 Lifecycle | Astra | Opus | World-loss risk, identity and reattach; no Luna lead. |
| §9.2 Config | Opus | Sol | Resolve comparison deviation first; Luna extracts redacted fixtures. |
| §9.3 Saves | Opus | Astra | Destruction and recovery; Luna only for settled display work. |
| §9.4 Mods / dev loop | Sol | Opus | Snapshot/update ordering; Luna renders build identity rows. |
| §9.5 Automation | Opus | Astra | Joining, Abort and recovery interact; Luna formats history/fixtures. |
| §9.6 GUI plumbing | Sol | Opus | Trust boundaries; Luna handles settled presentation. |
| §9.7 Migration / release | Opus | Astra | Upgrade reattach/PZ protection; Luna drafts release prose. |
| References | Luna | Sonnet | Bounded source inventory; never silently rewrite evidence. |

See [build-plan assignments](docs/design/build-plan.md#agent-recommendations-and-review-notes-2026-10-25)
for every phase, numbered slice and unnumbered live proof. The same note records seven
findings with options: shared SteamCMD, float equality, interrupted-operation recovery,
unassigned server-update execution, incomplete proof allocation, bench-to-DSL handoff,
and conflicting Dev Kit launch ownership. Sources and the reproducible float check are
in [review evidence](docs/evidence/plan-review-2026-10-25.md). Behavioral amendments
remain for the user's decision.

## Review decisions and development direction — user, 2026-10-25

Accepted: per-install SteamCMD; investigate measured float comparison/type rules;
explicit operation recovery design; allocate regression/slice proofs; manager-owned
Dev Kit launch and cook guard. Dated amendments in the affected design docs and
`build-plan.md` record the changes. R2's numeric policy and R3's detailed recovery
choices remain open; agents must not invent them.

Update checks run on **manager startup and Conan GUI open**, under the manager, with
the existing stopped-only download and snapshot rules. Scheduled checks still serve
headless operation. No mandatory legacy-world transfer/bench return remains. The user
chooses install and world; new-world persistence still must be proven.

Development workflow requested: launch Dev Kit → compile/save/close → existing Python
cook/push → launch server → launch game. Add memory-pressure readings, cook progress
log, filtered warnings/errors and confirmed completion. Program suppression/termination
and a Funcom-launcher button require explicit target/ownership policy. Save selection
uses Conan's fixed world destination through the saves owner, not a guessed server
switch. Drafts: `docs/design/conan-recovery.md` and `docs/design/conan-dev-workflow.md`.
These controls are design scope, not implemented capability or a release promise.
The user approved a **read-only SQLite save explorer and verification** (2026-10-25):
tables/schema, filtered rows, read-only queries and integrity checks on a working copy.
The development draft separates structural database integrity from clean-save
provenance. Save editing and repair are outside the approved scope.

## The manager is the Overwatch — user decisions, 2026-11-18

What this plan calls a game's "manager" is its Overwatch (decision 29 of
`docs/design/conan-dev-workflow.md`). The Conan Overwatch's program is `DLO.exe`, for Dev Launch
Overwatch. The sections
above keep the old word as history. Details: `docs/design/conan-lifecycle.md`, amendment of
2026-11-18, later.
