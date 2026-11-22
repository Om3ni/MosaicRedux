# Conan: a hosted server's `ServerSettings.ini` (2026-11-22)

The user pasted the `ServerSettings.ini` of their Indifferent Broccoli **dev** server into the
project chat on 2026-11-22 (15:35 UTC), as the set of settings a host lets you edit ("Whether
GPortal or IB, i've not seen more than this that are editable"). The user calls that server a
throwaway; its admin password is masked here all the same (`CLAUDE.md` §8). Nothing was read from
the server itself. Compared below with the DSL test install's file, read only.

## 1. What it holds

- **219 keys, each once,** in one `[ServerSettings]` section, under the
  `;METADATA=(Diff=true, UseCommands=true)` line.
- By the look of each value (not a type the game declares, `conan-config.md` §5):
  63 `True`/`False`; 10 with a decimal point (`0.25`, `3.75`, `0.100000001`, `1.10000002`,
  `0.150000006`); 137 whole numbers; 6 empty; 2 parenthesised lists; and the admin password.
- **47 whole-number values belong to keys named `…Multiplier` or `…Scale`** (`PlayerDamageMultiplier=1`,
  `PlayerMovementSpeedScale=1`): a float setting written with no decimal point. Typing by the value's
  look would call them integers (R2, `conan-config.md` amendment of 2026-10-25).
- **Two list values:** `BuildingPVPWhitelist=("80901","80111","80112","80915","80912")` and
  `ItemRepairDurabilityLossByRepairkitTier=(0.200000,0.200000,0.150000,0.100000,0.050000,0.025000)`.
  Neither is a number.
- **Empty values:** `ServerPassword`, `ServerMessageOfTheDay`, `ServerTransferServersWhitelist`,
  `RegionBlockList`, `ServerModList`, `ServerMergeDestination`.
- **One key written with spaces around `=`:** `AdminPassword = <masked>`, the last line. Every other
  line is `Key=value`.
- **Keys the server keeps for itself, by their names:** `ConfigVersion=13`,
  `BlueprintConfigVersion=25`, `CachedLandClaimRadiusMultiplier`, `CachedBuildingReplicationDistance`.
  That editing them does anything useful, or anything safe, is *verify*.
- `serverRegion=0` (Europe on the launcher's list), `PVPEnabled=False`.

## 2. Beside the DSL install's file

- The DSL install's `[ServerSettings]` holds 248 keys: 33 of them Funcom's launcher's own
  (`DedicatedServerLauncher…`, `conan-config-writes.md` finding 3), and also `ElderThingSpawnRate`
  and `IsVACEnabled`, which this file lacks.
- This file's 6 empty-valued keys aren't in the DSL install's file.
- Every other key name is the same in both.

## 3. Not settled

- Whether the host's own panel is limited to these keys, or this file is just what that server's
  first boot wrote; the user's word is that hosts show no more.
- What a host does with a key it doesn't list (`ElderThingSpawnRate` is added by the server itself
  at its next write when missing, `conan-config-writes.md` T2).
