# Evidence: parallel stand-ins can make an unrelated world look occupied (2026-11-01)

The `overwatch` integration binary runs tests concurrently. Every `Stage` puts a stand-in
under the Conan stub and server executable names, each in its own scratch install. A census
is machine-wide before it sorts processes by install path (`census::take`). An uninspectable
process with one of those names is a suspect because its path cannot be checked, and
`Census::world_occupied` conservatively counts it. This is the locked recovery rule, not
evidence that two tests shared a world.

The test `an_exit_while_the_manager_was_down_is_classified_from_the_log_and_the_world`
passed 30 isolated runs. In the full 16-test binary it failed intermittently with
`stopped_unverified`, reason `world_in_use`. A diagnostic run captured no resident server
from that test's install, but one uninspectable named PID; a second captured
`ConanSandboxServer.exe` (PID 460) with `QueryFullProcessImageNameW` error 5. The manager
briefly reported `process_inaccessible`, then Stopped on the next look. The failed test
expected `stopped_outside_mosaic`, so it was asserting an uncontended exit while other
tests could create named suspects.

`Stage` now holds one test-binary mutex for its whole lifetime. This removes that overlap
within a test binary without changing the manager's safety rule. The overwatch memoir
records resident server PIDs and named suspects when a world is considered in use at an
unwatched exit, so a future classification can be traced to its process facts.

## Separate November 1 gate failure: fixture time conversion

After the stand-in isolation change, the gate failed in
`run_log::tests::binds_by_open_stamp_never_by_name_and_finds_a_rotated_log` at `expect("bound")`.
Its fixture's log opens on October 25, 2026. The test helper `ticks_at_local` had made the
corresponding FILETIME by applying **the current day's** UTC offset to that historical
local timestamp. On November 1 the local offset changed for daylight saving, so the
fabricated process creation time was one hour away from the log's open stamp and exceeded
the 60-second binding window. The test now corrects the first guess using the offset at
the target date and asserts that the resulting local stamp is the requested one. The
focused binding test passes with that correction.
