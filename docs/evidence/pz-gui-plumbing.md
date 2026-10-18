# Evidence: how the PZ app's GUI talks to its backend (2026-10-18)

Read-only, from the frozen app (tag `pz-frozen`, old repo). Complements
`docs/audit-2026-10-17.md` §1 (#21–#23) and §2, which catalogued the duplication.

## Transport

| Mechanism | Used for | Where |
|---|---|---|
| **Tauri `invoke`**, ~50 commands | every action and query. **Nearly every command returns the whole `AppState`**, which the store swaps in. | `src/lib/api.ts` (76 lines of hand-typed wrappers) |
| **A 2.5 s status poll** (`getStatus`) | server state, stats, boot errors. **Paused while the frontend thinks it's busy.** | `state.svelte.ts:144-158` |
| **Tauri events** | SteamCMD only: `update:log/status/progress`, `mods:begin/item`; plus `quit-requested` | `exec.rs:116-182`, `lib.rs:61` |
| **Frontend timers** | the scheduler (1 s), the log view (1.2 s), toasts (2.8 s) | `schedule.svelte.ts:102`, `LogsView.svelte:16` |

## What that caused

- **The frontend computes server state.** The status pill is derived from frontend-only flags
  (`busy`, `updating`, `restarting`, `stopping`) layered over the polled state. A comment
  explains why: during a graceful stop "the status poll is paused while busy … without them
  the pill would show a stale RUNNING for the whole world save" (`state.svelte.ts:94-104`). A
  second window, a CLI or a restarted GUI can't see those flags.
- **Errors are English strings.** `catch (e) { this.toast(String(e), 'err') }` appears at ~35
  sites. `setup.svelte.ts:43,65` branches on the error's wording.
- **Types are hand-copied.** `types.ts` (261 lines) mirrors `dto.rs` by hand. The audit lists
  the drift: missing fields, untyped `kind`, types with no TS twin, dead events.
- **Guards are duplicated in the UI:** "stop the server first" checks at ~10 frontend sites,
  some using `running`, others `running || starting` (audit §1 #3).
- **Draft re-sync is copied four times** (SettingsForm, SettingsView, ScheduledActions,
  SetupPanel), with different signatures (audit §1 #22).
- **Closing the window is a decision point:** the backend intercepts close while a server runs
  and asks whether to stop it (`QuitPrompt.svelte`).

## The look

- `app.css` (409 lines) defines **10 CSS variables** (`--bg`, `--text`, `--accent`, `--border`,
  `--amber`, `--green`, `--red`, `--mono`, `--sans`, `--radius`) used ~200 times. Hard-coded
  colours remain in a handful of components (e.g. `#ffe9b0`, `#1a0d06`).
- Eight components carry their own `<style>` blocks.
