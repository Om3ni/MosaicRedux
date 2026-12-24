import assert from "node:assert/strict";
import { test } from "node:test";

import type { Slots } from "../../bindings/Slots";
import { restorePoints } from "../src/restore.ts";

const slots: Slots = {
  folder: "C:\\Conan\\Mosaic-Backups",
  slots: [
    {
      name: "before-mount 2026-11-18T22-00-00Z",
      manifest: {
        format: 1,
        game: "conan_exiles",
        server_build: "25792439",
        captured_at: "2026-11-18T22:00:00.0000000Z",
        trigger: "before_mount",
        op_id: "mount-1",
        verified_stop: null,
        files: ["game_0.db"],
        check: "failed",
        check_detail: ["page 3: damaged"],
      },
      other_build: false,
    },
  ],
  incomplete: [],
  not_slots: [],
  conan_backups: [
    { file: "game_0_backup_1.db", upgrade: false, modified: "2026-11-18T22:04:37.0000000Z", size: 757760, other_build: false },
    { file: "game_0_upgrade_tags_%d30_1.db", upgrade: true, modified: "2026-10-29T20:50:20.0000000Z", size: 172032, other_build: true },
  ],
  archive: [{ file: "game_0_backup 2026-11-18T14-44-05Z.db", upgrade: false, modified: "2026-11-18T14:44:05.0000000Z", size: 757760, other_build: false }],
  server_build: "25792439",
};

test("every world from before is listed, in the Overwatch's order, none chosen", () => {
  const points = restorePoints(slots);
  assert.deepEqual(
    points.map((point) => [point.tags[0].text, point.written]),
    [
      ["Conan backup", "2026-11-18T22:04:37.0000000Z"],
      ["Conan upgrade snapshot", "2026-10-29T20:50:20.0000000Z"],
      ["Archived", "2026-11-18T14:44:05.0000000Z"],
      ["Slot", "2026-11-18T22:00:00.0000000Z"],
    ],
  );
  assert.equal(new Set(points.map((point) => point.key)).size, points.length);
  for (const point of points) assert.equal(point.tags[0].tone, "kind", "the first tag says what it is");
});

test("a row's warnings are the Overwatch's, as tags, never in its name", () => {
  const [rolling, upgrade, archived, slot] = restorePoints(slots);
  assert.equal(rolling.tags.length, 1, "a backup of this install's own carries no warning");
  assert.deepEqual(upgrade.tags.slice(1).map((tag) => tag.text), ["other build"]);
  assert.deepEqual(slot.tags.slice(1).map((tag) => tag.text), ["check failed"]);
  assert.equal(slot.biting, true);
  assert.equal(archived.biting, false);
  for (const point of [rolling, upgrade, archived, slot]) assert.ok(!point.name.includes("("), point.name);
});

test("each asks the mount for its own source, accepting only what its confirm names", () => {
  const [rolling, upgrade, archived, slot] = restorePoints(slots);
  assert.deepEqual(rolling.params, { slot: null, conan_backup: "game_0_backup_1.db", archived: null, path: null, accept_damaged_world: true, accept_damaged_source: false, accept_other_build: false });
  assert.equal(upgrade.params.accept_other_build, true);
  assert.deepEqual(upgrade.warnings, ["it may be from another server build"]);
  assert.equal(archived.params.archived, "game_0_backup 2026-11-18T14-44-05Z.db");
  assert.equal(slot.params.slot, "before-mount 2026-11-18T22-00-00Z");
  assert.equal(slot.params.accept_damaged_source, true);
  assert.deepEqual(slot.warnings, ["its check failed when it was made"]);
});
