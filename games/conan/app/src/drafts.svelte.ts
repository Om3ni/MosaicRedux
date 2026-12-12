// Drafts: what's typed or picked on a settings screen and not yet saved, by setting. The rows it
// edits are the Overwatch's (`SheetRow`), so a draft is only ever a value beside the file's; there's
// no other copy of a setting in the window. Kept until saved or discarded, across tabs and searches.
// Whether a value is valid is the Overwatch's to say, at the save.

import type { Setting } from "../../bindings/Setting";
import type { SettingChange } from "../../bindings/SettingChange";
import type { SheetRow } from "../../bindings/SheetRow";

/** A switch's value as the file writes it, in any case. */
export const truth = (value: string) => value.toLowerCase() === "true";

export class Drafts {
  #held = $state<Record<Setting, { value: string; row: SheetRow }>>({});

  get count(): number {
    return Object.keys(this.#held).length;
  }

  has(setting: Setting): boolean {
    return setting in this.#held;
  }

  /** What a control shows: yours if typed, else the file's (a secret's never: its box is blank). */
  valueOf(row: SheetRow): string {
    return this.#held[row.facts.setting]?.value ?? row.facts.value ?? "";
  }

  /** Records `value` for `row`, or forgets the draft when it's what the file holds (a secret's
   * blank box changes nothing). */
  edit(row: SheetRow, value: string) {
    const setting = row.facts.setting;
    const base = row.facts.value ?? "";
    const kind = row.control.kind;
    const unchanged = kind === "switch" ? truth(value) === truth(base) : kind === "secret" ? value === "" : value === base;
    if (unchanged) delete this.#held[setting];
    else this.#held[setting] = { value, row };
  }

  /** A secret emptied on purpose (Home's "Remove it, for an open server"), or no longer. */
  empty(row: SheetRow, on: boolean) {
    if (on) this.#held[row.facts.setting] = { value: "", row };
    else delete this.#held[row.facts.setting];
  }

  /** Whether `row`, a secret, is to be emptied at the save. */
  emptied(row: SheetRow): boolean {
    return this.#held[row.facts.setting]?.value === "" && row.control.kind === "secret";
  }

  /** The drafts as changes to save, those `taken` chooses. */
  changes(taken: (setting: Setting) => boolean = () => true): SettingChange[] {
    return Object.entries(this.#held)
      .filter(([setting]) => taken(setting))
      .map(([setting, draft]) => ({ setting, value: draft.value }));
  }

  /** Whether any draft is one `taken` chooses. */
  any(taken: (setting: Setting) => boolean): boolean {
    return Object.keys(this.#held).some(taken);
  }

  /** Forgets the drafts `taken` chooses (those just saved), or every draft. */
  clear(taken: (setting: Setting) => boolean = () => true) {
    for (const setting of Object.keys(this.#held)) if (taken(setting)) delete this.#held[setting];
  }
}
