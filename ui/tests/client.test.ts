// The Overwatch client's rules, against a transport the test drives: a lost Overwatch is never shown
// with a state, a newer snapshot replaces the one held, an overtaken one doesn't, and a gap in
// revisions asks the Overwatch again.
import assert from "node:assert/strict";
import { test } from "node:test";

import type { ConduitError } from "../../core/bindings/ConduitError";
import { type Connection, type Delivery, MALFORMED_SNAPSHOT, OverwatchClient, type Transport, isConduitError } from "../src/client.ts";

type Snap = { revision: number; state: string };
type Methods = {
  snapshot: { params: null; result: Snap };
  stop: { params: null; result: { op_id: string; joined: boolean } };
};

/** A transport whose deliveries and answers the test controls. */
class Scripted implements Transport {
  calls: { method: string; params: unknown }[] = [];
  answers = new Map<string, () => Promise<unknown>>();
  #deliver: ((delivery: Delivery) => void) | undefined;

  call(method: string, params: unknown): Promise<unknown> {
    this.calls.push({ method, params });
    const answer = this.answers.get(method);
    return answer ? answer() : Promise.reject(error("no_answer", `nothing scripted for ${method}`));
  }

  listen(deliver: (delivery: Delivery) => void): () => void {
    this.#deliver = deliver;
    return () => (this.#deliver = undefined);
  }

  send(delivery: Delivery): void {
    assert.ok(this.#deliver, "the client listens");
    this.#deliver(delivery);
  }
}

function error(code: string, message = code): ConduitError {
  return { code, params: {}, message };
}

function connected(transport: Scripted, revision = 4, state = "running"): OverwatchClient<Methods, Snap> {
  const client = new OverwatchClient<Methods, Snap>(transport);
  transport.send({ kind: "welcome", overwatch_version: "2.0.0", snapshot: { revision, state } });
  return client;
}

function snapshotOf(connection: Connection<Snap>): Snap {
  assert.equal(connection.status, "connected", JSON.stringify(connection));
  if (connection.status !== "connected") throw new Error("unreachable");
  return connection.snapshot;
}

const settled = () => new Promise((resolve) => setImmediate(resolve));

test("a client is connecting until the welcome, then holds its snapshot", () => {
  const transport = new Scripted();
  const client = new OverwatchClient<Methods, Snap>(transport);
  const seen: string[] = [];
  client.subscribe((connection) => seen.push(connection.status));
  assert.equal(client.connection.status, "connecting");
  transport.send({ kind: "welcome", overwatch_version: "2.0.0", snapshot: { revision: 1, state: "stopped" } });
  assert.deepEqual(snapshotOf(client.connection), { revision: 1, state: "stopped" });
  assert.deepEqual(seen, ["connecting", "connected"]);
});

test("a lost Overwatch leaves no state behind, and a new welcome starts again from its revision", () => {
  const transport = new Scripted();
  const client = connected(transport, 40);
  transport.send({ kind: "lost", error: error("transport", "The pipe closed") });
  assert.deepEqual(client.connection, { status: "unreachable", error: error("transport", "The pipe closed") });
  // A restarted Overwatch counts from 1 again: its welcome stands.
  transport.send({ kind: "welcome", overwatch_version: "2.0.1", snapshot: { revision: 1, state: "unknown" } });
  assert.equal(versionOf(client.connection), "2.0.1");
  assert.equal(snapshotOf(client.connection).revision, 1);
});

function versionOf(connection: Connection<Snap>): string | undefined {
  return connection.status === "connected" ? connection.overwatchVersion : undefined;
}

test("a newer snapshot replaces the one held and an overtaken one is passed over", () => {
  const transport = new Scripted();
  const client = connected(transport, 4);
  transport.send({ kind: "event", event: "snapshot", data: { revision: 5, state: "stopping" } });
  assert.equal(snapshotOf(client.connection).state, "stopping");
  transport.send({ kind: "event", event: "snapshot", data: { revision: 5, state: "running" } });
  transport.send({ kind: "event", event: "snapshot", data: { revision: 3, state: "running" } });
  assert.equal(snapshotOf(client.connection).state, "stopping", "an equal or older revision never wins");
  assert.equal(transport.calls.length, 0, "no gap, nothing asked");
});

test("a gap in revisions asks the Overwatch for its snapshot, and the newest stands", async () => {
  const transport = new Scripted();
  const client = connected(transport, 4);
  transport.answers.set("snapshot", () => Promise.resolve({ revision: 9, state: "stopped" }));
  transport.send({ kind: "event", event: "snapshot", data: { revision: 7, state: "stopping" } });
  assert.equal(snapshotOf(client.connection).revision, 7, "the gap's own snapshot is held at once");
  await settled();
  assert.deepEqual(transport.calls, [{ method: "snapshot", params: null }]);
  assert.deepEqual(snapshotOf(client.connection), { revision: 9, state: "stopped" });
});

test("a resync the Overwatch can't answer makes it unreachable, never quietly kept", async () => {
  const transport = new Scripted();
  const client = connected(transport, 4);
  transport.answers.set("snapshot", () => Promise.reject(error("watchkeeper_unavailable")));
  transport.send({ kind: "event", event: "snapshot", data: { revision: 8, state: "running" } });
  await settled();
  assert.deepEqual(client.connection, { status: "unreachable", error: error("watchkeeper_unavailable") });
});

test("a snapshot with no revision to order it fails the connection loudly", () => {
  const transport = new Scripted();
  const client = connected(transport, 4);
  transport.send({ kind: "event", event: "snapshot", data: { state: "running" } });
  const connection = client.connection;
  assert.equal(connection.status === "unreachable" && connection.error.code, MALFORMED_SNAPSHOT);
  const fresh = new OverwatchClient<Methods, Snap>(transport);
  transport.send({ kind: "welcome", overwatch_version: "2.0.0", snapshot: "nonsense" });
  assert.equal(fresh.connection.status, "unreachable");
});

test("other events reach their listeners, and calls go through the transport with their answer", async () => {
  const transport = new Scripted();
  const client = connected(transport);
  const heard: [string, unknown][] = [];
  const stop = client.onEvent((event, data) => heard.push([event, data]));
  transport.send({ kind: "event", event: "op_done", data: { op_id: "stop-1" } });
  stop();
  transport.send({ kind: "event", event: "op_done", data: { op_id: "stop-2" } });
  assert.deepEqual(heard, [["op_done", { op_id: "stop-1" }]]);

  transport.answers.set("stop", () => Promise.resolve({ op_id: "stop-3", joined: false }));
  assert.deepEqual(await client.call("stop", null), { op_id: "stop-3", joined: false });
  transport.answers.set("stop", () => Promise.reject(error("not_running", "No server is running from this install")));
  await assert.rejects(client.call("stop", null), (failure) => isConduitError(failure) && failure.code === "not_running");
});

test("only a typed error is a ConduitError", () => {
  assert.equal(isConduitError(error("x")), true);
  assert.equal(isConduitError({ code: "x", message: "y" }), false, "params are part of the shape");
  assert.equal(isConduitError(new Error("boom")), false);
  assert.equal(isConduitError(null), false);
});
