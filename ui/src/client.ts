// The window's one connection to a manager (`gui-plumbing.md` §2 and §5): its calls, its
// snapshot and its events, whatever carries them. A GUI renders what this holds and computes
// nothing about the server (`CLAUDE.md` §6.4). The transport is each app's own, relayed by its
// shell; `ui/` never imports Tauri.

import type { ConduitError } from "../../core/bindings/ConduitError";

/** What a transport delivers, in order: the manager's welcome, its events, and the loss of the
 * connection. After a loss, a new welcome starts the connection again. */
export type Delivery =
  | { kind: "welcome"; managerVersion: string; snapshot: unknown }
  | { kind: "event"; event: string; data: unknown }
  | { kind: "lost"; error: ConduitError };

export interface Transport {
  /** One request. Resolves with the manager's result; rejects with a `ConduitError`, the
   * manager's or the transport's own. */
  call(method: string, params: unknown): Promise<unknown>;
  /** Every delivery from now on. Returns how to stop listening. */
  listen(deliver: (delivery: Delivery) => void): () => void;
}

/** A manager's method table, as its bindings declare it: each method's params and result. */
export type MethodTable = { [method: string]: { params: unknown; result: unknown } };

/** A snapshot this client can order: each carries a revision that grows by one per change. */
export type Revisioned = { revision: number };

/** Where the connection stands. Unreachable holds no snapshot: a lost manager's last word is
 * never shown as its state (`CLAUDE.md` §11 case 3). */
export type Connection<S> =
  | { status: "connecting" }
  | { status: "connected"; managerVersion: string; snapshot: S }
  | { status: "unreachable"; error: ConduitError };

/** The code a snapshot that can't be ordered fails the connection with. */
export const MALFORMED_SNAPSHOT = "malformed_snapshot";

export class ManagerClient<M extends MethodTable, S extends Revisioned> {
  #transport: Transport;
  #connection: Connection<S> = { status: "connecting" };
  #watchers = new Set<(connection: Connection<S>) => void>();
  #listeners = new Set<(event: string, data: unknown) => void>();
  #stop: () => void;

  constructor(transport: Transport) {
    this.#transport = transport;
    this.#stop = transport.listen((delivery) => this.#receive(delivery));
  }

  get connection(): Connection<S> {
    return this.#connection;
  }

  /** The Svelte store contract: `run` hears the connection now and at every change. */
  subscribe(run: (connection: Connection<S>) => void): () => void {
    this.#watchers.add(run);
    run(this.#connection);
    return () => this.#watchers.delete(run);
  }

  /** Every event but snapshots (`op_progress`, `op_done`, …), as the manager sent it. */
  onEvent(listener: (event: string, data: unknown) => void): () => void {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  }

  /** One request to the manager, typed by its method table. Rejects with a `ConduitError`. */
  async call<K extends keyof M & string>(method: K, params: M[K]["params"]): Promise<M[K]["result"]> {
    return typed<M[K]["result"]>(await this.#transport.call(method, params));
  }

  close(): void {
    this.#stop();
    this.#watchers.clear();
    this.#listeners.clear();
  }

  #receive(delivery: Delivery): void {
    switch (delivery.kind) {
      case "welcome": {
        const snapshot = ordered<S>(delivery.snapshot);
        // A new welcome is a new connection, perhaps to a new manager whose revisions start
        // again from 1: its snapshot stands whatever came before.
        this.#set(snapshot === undefined ? malformed() : { status: "connected", managerVersion: delivery.managerVersion, snapshot });
        return;
      }
      case "event":
        if (delivery.event === "snapshot") {
          this.#snapshot(delivery.data);
        } else {
          for (const listener of this.#listeners) listener(delivery.event, delivery.data);
        }
        return;
      case "lost":
        this.#set({ status: "unreachable", error: delivery.error });
        return;
    }
  }

  /** A newer snapshot replaces the one held; an older one, overtaken, is passed over. A gap in
   * revisions means changes went by unseen, so the manager is asked for its snapshot again
   * (§2): each snapshot is whole, and the newest one stands. */
  #snapshot(data: unknown): void {
    const current = this.#connection;
    if (current.status !== "connected") return;
    const snapshot = ordered<S>(data);
    if (snapshot === undefined) {
      this.#set(malformed());
      return;
    }
    if (snapshot.revision <= current.snapshot.revision) return;
    const gap = snapshot.revision > current.snapshot.revision + 1;
    this.#set({ ...current, snapshot });
    if (gap) void this.#resync();
  }

  async #resync(): Promise<void> {
    let fetched: unknown;
    try {
      fetched = await this.#transport.call("snapshot", null);
    } catch (failure) {
      // A manager that can't say its status can't be shown as having one.
      if (!isConduitError(failure)) throw failure;
      this.#set({ status: "unreachable", error: failure });
      return;
    }
    const current = this.#connection;
    const snapshot = ordered<S>(fetched);
    if (current.status === "connected" && snapshot !== undefined && snapshot.revision > current.snapshot.revision) {
      this.#set({ ...current, snapshot });
    }
  }

  #set(connection: Connection<S>): void {
    this.#connection = connection;
    for (const watcher of this.#watchers) watcher(connection);
  }
}

/** Whether a rejection is a typed error, the only kind a client branches on (`CLAUDE.md` §6.6). */
export function isConduitError(value: unknown): value is ConduitError {
  if (typeof value !== "object" || value === null) return false;
  if (!("code" in value) || !("message" in value) || !("params" in value)) return false;
  return typeof value.code === "string" && typeof value.message === "string" && typeof value.params === "object" && value.params !== null;
}

/** The one place a value from the manager is given its type (`gui-plumbing.md`, amendment of
 * 2026-10-25, typed payloads, item 1). Parsed JSON has no type; the manager's generated
 * bindings say what it sent, and the manager validates every request it receives. */
function typed<T>(value: unknown): T {
  return value as T;
}

/** A snapshot, if it carries the revision that orders it; undefined if it doesn't. */
function ordered<S extends Revisioned>(value: unknown): S | undefined {
  if (typeof value !== "object" || value === null || !("revision" in value)) return undefined;
  return typeof value.revision === "number" && Number.isInteger(value.revision) ? typed<S>(value) : undefined;
}

function malformed<S>(): Connection<S> {
  return {
    status: "unreachable",
    error: { code: MALFORMED_SNAPSHOT, params: {}, message: "The manager sent a status this window can't read" },
  };
}
