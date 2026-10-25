# TODO — known debt

The one list (`CLAUDE.md`, Working is not good). One line per item: what, where, and which
slice or session found it. Paid items are struck through (`~~like this~~`), never deleted.

- ~~The evidence tools (`pestrings.py`, `pecalls.py`, `pecalls_range.py`, `pexref.py`,
  `findstr.py`, `watch-shutdown.ps1`) exist only in a session scratchpad, yet
  `docs/evidence/` cites them. Move them into `tools/Evidence/` so the findings can be
  reproduced.~~ Copied byte-for-byte with source hashes and usage notes, slice 0.3,
  2026-10-25. (Design sessions, 2026-10-17/18.)
- ~~R1: Resolve fixed SteamCMD path versus per-install isolation before 9.2/11.1.~~ Resolved by the approved per-install data-directory amendment in `migration-release.md`, 2026-10-25; runtime proof remains in the build plan.
- R2: Decide float tolerance and integer-looking float schema handling before 8.1/8.2; the documented equality fails a float32 check. (Plan review, 2026-10-25.)
- R3: Specify interrupted-operation reconciliation, durable stop intent and current-run exit evidence before 2.3/3.1 and destructive operations. (Plan review, 2026-10-25.)
- R4: Assign implementation/failure proofs for updating an existing game server; 10.3 currently covers checks only. (Plan review, 2026-10-25.)
- ~~R5: Allocate all 12 regression cases and missing slice proofs before implementation.~~ Build-plan amendment supplies the ledger and per-slice checks, 2026-10-25; all runtime results remain not run.
- ~~R6: Reconcile bench adoption, return and Milestone A's DSL adoption.~~ User removed the mandatory old-world transfer; install/save selection replaces it, 2026-10-25. External-save import details remain in the development-workflow draft.
- ~~R7: Resolve Dev Kit launch ownership between lifecycle §8 and GUI plumbing §4 before 9.3.~~ Manager ownership recorded in both dated amendments, 2026-10-25.
- Lock the new development-workflow contracts before implementation: external-save import, cook diagnostics, process suppression targets/recovery and Funcom-launcher coexistence (`docs/design/conan-dev-workflow.md`). (User workflow discussion, 2026-10-25.)
- ~~`check-layers` missed real crate and package imports (`use mosaic_conan::…`, `@mosaic/hub`), camelCase game names, multi-line and dynamic imports, every manifest dependency, named and system colours, and anything under a `tests/` folder.~~ Imports and Cargo/npm dependencies now resolve to their owner; 27 planted cases, 7 of which the old gate caught. Slice 0.2, 2026-10-25. (Phase 0 review, 2026-10-25.)
- ~~`check-helpers` skipped `tests/` folders and lost copies after a Rust raw string ending in `\`, a nested Rust block comment, or an apostrophe in Svelte markup.~~ Fixed with fixtures, slice 0.2, 2026-10-25. (Phase 0 review, 2026-10-25.)
- ~~Clippy denied `unwrap`/`expect` inside tests too, against `CLAUDE.md` §7, and nothing proved clippy, `cargo test` or svelte-check fail on a planted violation.~~ `clippy.toml` allows them in tests; `tools/Gates/tests/test-toolchain-gates.py` runs each gate's own wrapper against probes and checks every crate opts into the workspace lints. Slice 0.2, 2026-10-25. (Phase 0 review, 2026-10-25.)
- ~~`gate.bat` printed "PASS" while `check-bindings` hadn't run.~~ Exit code 77 marks a gate as not yet built; `gate.bat` lists it as NOT RUN. Slice 0.2, 2026-10-25. (Phase 0 review, 2026-10-25.)
- Before `Om3ni/MosaicRedux` is ever made public: scrub personal install paths (`C:\Users\…`) from `docs/` and `tools/Evidence/watch-shutdown.ps1`, in the history as well as the tree, and re-run the secrets/player-data scan (`CLAUDE.md` §8). (First push, 2026-10-25.)
- Phase 0 placeholders stand in for real code until their slices land: `games/conan/manager/src/lib.rs` (Phase 1), and `ui/src/index.ts` with `ui/src/WorkspaceCheck.svelte`, which only keep svelte-check from running on nothing (Phase 5). Remove each when its first real code arrives. (Phase 0 review, 2026-10-25.)
