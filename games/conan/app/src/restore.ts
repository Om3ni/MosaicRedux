// The worlds a scuttle's restore offer lists (`conan-lifecycle.md`, amendments of 2026-11-18,
// Scuttle, item 4): Conan's own backups, the archived copies of them, and the slots, each with
// when it was written, newest first in its group. The list is the Overwatch's `slots` answer, read
// when the offer is shown, never kept: Conan thins its backups at a boot. Nothing here picks one.

import type { MountParams } from "../../bindings/MountParams";
import type { Slots } from "../../bindings/Slots";

export type RestorePoint = {
  /** Unique within the list. */
  key: string;
  group: "Conan's backups" | "Archived copies" | "Slots";
  /** What it is, as a person reads it. */
  label: string;
  /** When it was written, ISO 8601 UTC. */
  written: string;
  /** What the mount is asked with. The world being replaced is kept in a slot whatever its own
   * check says: the restore's confirm says so (saves amendment of 2026-11-18, item 2). */
  params: MountParams;
};

const mount = (source: Partial<Pick<MountParams, "slot" | "conan_backup" | "archived">>): MountParams => ({
  slot: source.slot ?? null,
  conan_backup: source.conan_backup ?? null,
  archived: source.archived ?? null,
  accept_damaged_world: true,
  accept_damaged_source: false,
  accept_other_build: false,
});

export function restorePoints(slots: Slots): RestorePoint[] {
  const backups = slots.conan_backups.map(
    (backup): RestorePoint => ({
      key: `conan:${backup.file}`,
      group: "Conan's backups",
      label: backup.upgrade ? `${backup.file} (from before the last server update)` : backup.file,
      written: backup.modified,
      params: mount({ conan_backup: backup.file }),
    }),
  );
  const archived = slots.archive.map(
    (copy): RestorePoint => ({
      key: `archive:${copy.file}`,
      group: "Archived copies",
      label: copy.upgrade ? `${copy.file} (from before a server update)` : copy.file,
      written: copy.modified,
      params: mount({ archived: copy.file }),
    }),
  );
  const kept = slots.slots.map(
    (slot): RestorePoint => ({
      key: `slot:${slot.name}`,
      group: "Slots",
      label: slot.manifest.check === "sound" ? slot.name : `${slot.name} (its check: ${slot.manifest.check})`,
      written: slot.manifest.captured_at,
      params: mount({ slot: slot.name }),
    }),
  );
  return [...backups, ...archived, ...kept];
}
