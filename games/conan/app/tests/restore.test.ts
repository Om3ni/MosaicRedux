import assert from "node:assert/strict";
import { test } from "node:test";

import type { Slots } from "../../bindings/Slots";
import { restorePoints } from "../src/restore.ts";

const slots: Slots = {
  folder: "C:\Conan\Mosaic-Backups",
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
    },
  ],
  incomplete: [],
  not_slots: [],
  conan_backups: [
    { file: "game_0_backup_1.db", upgrade: false, modified: "2026-11-18T22:04:37.0000000Z", size: 757760 },
    { file: "game_0_upgrade_tags_%d30_1.db", upgrade: true, modified: "2026-10-29T20:50:20.0000000Z", size: 172032 },
  ],
  archive: [{ file: "game_0_backup 2026-11-18T14-44-05Z.db", upgrade: false, modified: "2026-11-18T14:44:05.0000000Z", size: 757760 }],
  server_build: "25792439",
};

test("every world from before is listed, in the Overwatch's order, none chosen", () => {
  const points = restorePoints(slots);
  assert.deepEqual(
    points.map((point) => [point.group, point.written]),
    [
      ["Conan's backups", "2026-11-18T22:04:37.0000000Z"],
      ["Conan's backups", "2026-10-29T20:50:20.0000000Z"],
      ["Archived copies", "2026-11-18T14:44:05.0000000Z"],
      ["Slots", "2026-11-18T22:00:00.0000000Z"],
    ],
  );
  assert.equal(new Set(points.map((point) => point.key)).size, points.length);
  assert.match(points[1].label, /before the last server update/);
  assert.match(points[3].label, /its check: failed/);
});

test("each asks the mount for its own source only, keeping the replaced world whatever its check", () => {
  const [rolling, , archived, slot] = restorePoints(slots);
  assert.deepEqual(rolling.params, { slot: null, conan_backup: "game_0_backup_1.db", archived: null, accept_damaged_world: true, accept_damaged_source: false, accept_other_build: false });
  assert.equal(archived.params.archived, "game_0_backup 2026-11-18T14-44-05Z.db");
  assert.equal(slot.params.slot, "before-mount 2026-11-18T22-00-00Z");
  for (const point of restorePoints(slots)) {
    assert.equal(point.params.accept_damaged_source, false, "a damaged source is refused, never mounted unasked");
  }
});
