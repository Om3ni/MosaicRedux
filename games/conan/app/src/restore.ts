// The worlds a scuttle's restore offer lists (`conan-lifecycle.md`, amendments of 2026-11-18,
// Scuttle, item 4): Conan's own backups, the archived copies of them, and the slots, each with
// when it was written, newest first in its group. The list is the Overwatch's `slots` answer, read
// when the offer is shown, never kept: Conan thins its backups at a boot. Nothing here picks one,
// and every warning on a row is one the Overwatch reported (`ui-spec.md` §0.1, §7).

import type { TagItem } from "@mosaic/ui/components/Tag.svelte";

import type { MountParams } from "../../bindings/MountParams";
import type { Slots } from "../../bindings/Slots";

export type RestorePoint = {
  /** Unique within the list. */
  key: string;
  /** What it is, by its own name. */
  name: string;
  /** What kind it is first, then the warnings the Overwatch reported for it. */
  tags: TagItem[];
  /** When it was written, ISO 8601 UTC, as the Overwatch gave it. */
  written: string;
  /** What the restore's confirm has to name: the row's warnings, in words. */
  warnings: string[];
  /** A warning that bites (a check that failed) marks the row's edge. */
  biting: boolean;
  /** What the mount is asked with. The world being replaced is kept in a slot whatever its own
   * check says (saves amendment of 2026-11-18, item 2); a warned source is accepted only because
   * its confirm names the warning (saves §4.2: "refused unless confirmed"). */
  params: MountParams;
};

const OTHER_BUILD: TagItem = { text: "other build", tone: "warn", mark: "⚠", title: "Saved under another server build, or one that isn't known" };
const CHECK_FAILED: TagItem = { text: "check failed", tone: "warn", mark: "⚠", title: "Its check failed when the slot was made" };

type Source = Partial<Pick<MountParams, "slot" | "conan_backup" | "archived">>;

function point(key: string, name: string, kind: string, written: string, source: Source, otherBuild: boolean, damaged: boolean): RestorePoint {
  const tags: TagItem[] = [{ text: kind, tone: "kind" }];
  const warnings: string[] = [];
  if (otherBuild) {
    tags.push(OTHER_BUILD);
    warnings.push("it may be from another server build");
  }
  if (damaged) {
    tags.push(CHECK_FAILED);
    warnings.push("its check failed when it was made");
  }
  return {
    key,
    name,
    tags,
    written,
    warnings,
    biting: damaged,
    params: {
      slot: source.slot ?? null,
      conan_backup: source.conan_backup ?? null,
      archived: source.archived ?? null,
      path: null,
      accept_damaged_world: true,
      accept_damaged_source: damaged,
      accept_other_build: otherBuild,
    },
  };
}

export function restorePoints(slots: Slots): RestorePoint[] {
  const backups = slots.conan_backups.map((backup) =>
    point(`conan:${backup.file}`, backup.file, backup.upgrade ? "Conan upgrade snapshot" : "Conan backup", backup.modified, { conan_backup: backup.file }, backup.other_build, false),
  );
  const archived = slots.archive.map((copy) =>
    point(`archive:${copy.file}`, copy.file, "Archived", copy.modified, { archived: copy.file }, copy.other_build, false),
  );
  const kept = slots.slots.map((slot) =>
    point(`slot:${slot.name}`, slot.name, "Slot", slot.manifest.captured_at, { slot: slot.name }, slot.other_build, slot.manifest.check !== "sound"),
  );
  return [...backups, ...archived, ...kept];
}
