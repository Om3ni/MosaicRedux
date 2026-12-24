// The window's transport (`ui/src/client.ts`, `Transport`): requests and deliveries relayed by
// this app's Tauri shell (`src-tauri/src/courier.rs`). It's the place what the shell sends is
// given its type (`gui-plumbing.md`, amendment of 2026-10-25, typed payloads, item 1): the shell
// emits the core's `Parcel`, generated to TypeScript from the same Rust type.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import type { Delivery, Transport } from "@mosaic/ui/client.ts";

import type { Parcel } from "../../../../core/bindings/Parcel";
import type { Roster } from "../../bindings/Roster";

/** The event the shell emits deliveries on. */
const DELIVERY_EVENT = "conduit";

export type Watched = { transport: Transport; stop: () => void };

/** Starts watching an install: the window listens first, then asks the shell to watch, so the
 * Overwatch's welcome is never missed. Deliveries about any other install are passed over: they
 * belong to a watch the window has left. */
export async function watch(install: string): Promise<Watched> {
  let deliver: ((delivery: Delivery) => void) | undefined;
  const early: Delivery[] = [];
  const unlisten = await listen<Parcel>(DELIVERY_EVENT, (event) => {
    if (event.payload.install !== install) return;
    if (deliver) deliver(event.payload.delivery);
    else early.push(event.payload.delivery);
  });
  const transport: Transport = {
    call: (method, params) => invoke("call", { install, method, params }),
    listen(next) {
      deliver = next;
      for (const delivery of early.splice(0)) next(delivery);
      return () => {
        deliver = undefined;
      };
    },
  };
  await invoke("watch", { install });
  return { transport, stop: unlisten };
}

/** The installs the Overwatches keep records for. */
export function installs(): Promise<Roster> {
  return invoke<Roster>("installs");
}

/** The shell's pickers: `install` asks for a folder and starts its Overwatch, answering the new
 * install's id; `pak` asks for a mod's `.pak`, and `world` for a world file to mount, each
 * answering its path, which the Overwatch checks when it's used. Null when the picker was closed. */
export function choose(what: "install" | "pak" | "world"): Promise<string | null> {
  return what === "install" ? invoke<string | null>("add_install") : invoke<string | null>("pick_file", { wanted: what });
}

/** Opens a Workshop item's page in the person's own browser (the shell's signpost): only the
 * id is sent; the address is built there. */
export function openWorkshopPage(id: string): Promise<void> {
  return invoke<void>("open_workshop_page", { id });
}

/** Asks for an empty folder and lays it as a new install on `branch`, starting its Overwatch:
 * answers the new install's id, or null when the picker was closed. */
export function newInstall(branch: "enhanced" | "legacy"): Promise<string | null> {
  return invoke<string | null>("new_install", { branch });
}

/** Shows one of the Setup box's places in Explorer, by the install's id and the place's name: the
 * shell charts the path itself, so the window never names one. */
export function showPlace(install: string, place: string): Promise<void> {
  return invoke<void>("show_place", { install, place });
}

/** Shows a mod's `.pak` selected in its folder in Explorer; the shell opens only an existing `.pak`. */
export function showModFile(path: string): Promise<void> {
  return invoke<void>("show_mod_file", { path });
}
