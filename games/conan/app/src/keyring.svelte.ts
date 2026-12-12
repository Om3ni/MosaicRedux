// The keyring: the window's eye and copy for the passwords (Home's Essentials and the Settings
// screen). The passwords are never in the snapshot (`CLAUDE.md` §8): they're asked of the Overwatch
// only when an eye is opened or a copy needs one, held while a screen shows them, and forgotten
// after a save. What's typed into a box is the box's own; the keyring holds only the files' values.

import type { OverwatchClient } from "@mosaic/ui/client.ts";
import { copy, run } from "@mosaic/ui/run.ts";

import type { Methods } from "../../bindings/Methods";
import type { Passwords } from "../../bindings/Passwords";
import type { Setting } from "../../bindings/Setting";
import type { Snapshot } from "../../bindings/Snapshot";

export type Which = keyof Passwords;

/** The settings whose value the keyring can show: the three passwords `passwords` answers with. */
const HELD: Record<Setting, Which> = { join_password: "join", admin_password: "admin", rcon_password: "rcon" };

/** Which password `setting` is, if the keyring holds it. */
export const whichOf = (setting: Setting): Which | undefined => HELD[setting];

/** What a set password shows in its box while hidden. */
export const MASK = "••••••••••••";

const ALL_HIDDEN: Record<Which, boolean> = { join: false, admin: false, rcon: false };

export class Keyring {
  /** The passwords as the files hold them, once asked for. */
  held = $state<Passwords | undefined>();
  /** Which boxes show their text: what's typed, and the one set now. */
  unhidden = $state<Record<Which, boolean>>({ ...ALL_HIDDEN });

  /** The client asked, read when asking: a screen's client may be replaced. */
  readonly #client: () => OverwatchClient<Methods, Snapshot>;

  constructor(client: () => OverwatchClient<Methods, Snapshot>) {
    this.#client = client;
  }

  /** What an empty password box shows: none, the set password masked, or in the clear with its eye open. */
  shown(which: Which, set: boolean, none: string): string {
    if (!set) return none;
    return this.unhidden[which] && this.held ? (this.held[which] ?? none) : MASK;
  }

  async #read(): Promise<Passwords | undefined> {
    this.held ??= await run(() => this.#client().call("passwords", {}));
    return this.held;
  }

  async copy(which: Which, name: string) {
    const value = (await this.#read())?.[which];
    if (value) await copy(value, name);
  }

  async eye(which: Which) {
    if (this.unhidden[which]) {
      this.unhidden[which] = false;
      return;
    }
    if (!(await this.#read())) return;
    this.unhidden[which] = true;
  }

  /** After a save: the files may hold new passwords, and every box goes back to hidden. */
  forget() {
    this.held = undefined;
    this.unhidden = { ...ALL_HIDDEN };
  }
}
