# Evidence: Phase 3 delivery records and failed ledger rollback (2026-10-29)

Read-only code trace of the Phase 3 worktree before the correctness change. This is a
failure-path proof from the code, not a claim that a live server hit the failure.

1. `overwatch::stop` wrote an un-re-posted `StopRecord` before calling `window::close`.
   When `window::close` returned `NoWindow` or an error, it tried to remove that record.
   If the removal write failed, the response was an error with `record_left`, while the
   original record remained on disk (`games/conan/manager/src/overwatch.rs`, `stop`).
2. On a later look, `reckoning::living` saw that record with the control window still
   present and `reposted == false`, and asked `Change::RepostStop`. The manager could then
   post `WM_CLOSE` after the operator had been told the stop failed. A manager restart did
   not remove this possibility (`reckoning.rs`, table 2; `overwatch.rs`, `repost_stop`).
3. `force_stop` likewise wrote `forced` before `TerminateProcess`; if Windows refused the
   call and the rollback write failed, a later exit was classified as `forced` without
   proof that termination was delivered (`overwatch.rs`, `force_stop`; `reckoning.rs`,
   `classify_exit`).
4. `observe` kept the preceding `Pulse.activity` when a tick's process fact read failed,
   yet still announced `op_progress`. Its current-tick movement was then unknown, not the
   old activity (`overwatch.rs`, `observe`; `pulse.rs`, `feel`).

The 2026-10-29 stop correction uses a prepared/confirmed delivery distinction and clears
activity at the start of each tick. The stand-in and unit tests prove recovery from a
prepared record, a confirmed post across manager restart, legacy format-3 reading, and
the unreadable-tick activity rule. The force request's durable pending/confirmed policy
was resolved in the 2026-11-01 recovery amendment. A disk failure between two ledger writes and the
real-server behavior of the corrected build are still unverified.
