import assert from "node:assert/strict";
import { test } from "node:test";

import { tidings } from "../src/tidings.ts";

const exit = (cls: string) => ({ class: cls, reason: null, pid: 41, created: "2026-11-17T21:00:00.0000000Z", exit_code: 0 });
const done = (kind: unknown, outcome: unknown) => ({ op_id: "op-1", kind, outcome });

test("a stop's end says how the run ended, in that class's tone", () => {
  assert.deepEqual(tidings(done("stop", { ok: exit("stopped_by_mosaic") })), { opId: "op-1", tone: "ok", text: "The stop finished: stopped by Mosaic, verified" });
  assert.deepEqual(tidings(done("stop", { ok: exit("stopped_unverified") })), { opId: "op-1", tone: "warn", text: "The stop finished: stopped, unverified" });
  assert.deepEqual(tidings(done("stop", { ok: exit("crashed") })), { opId: "op-1", tone: "danger", text: "The stop finished: crashed" });
  assert.deepEqual(tidings(done("stop", { ok: exit("stopped_outside_mosaic") })), { opId: "op-1", tone: "info", text: "The stop finished: stopped outside Mosaic" });
});

test("a scuttle's end says so, and that a restore is offered", () => {
  assert.deepEqual(tidings(done("stop", { ok: { ...exit("stopped_unverified"), reason: "scuttled" } })), {
    opId: "op-1",
    tone: "warn",
    text: "Scuttled: the server ended without saving more. A restore is offered.",
  });
});

test("a stop whose end can't be read is never said as success", () => {
  for (const ok of [exit("a_class_from_a_newer_overwatch"), {}, null, "stopped"]) {
    const told = tidings(done("stop", { ok }));
    assert.equal(told?.tone, "warn", JSON.stringify(ok));
    assert.equal(told?.text, "The stop finished, but how the run ended can't be read here");
  }
});

test("a start and a restart say the server is ready", () => {
  assert.deepEqual(tidings(done("start", { ok: { pid: 41 } })), { opId: "op-1", tone: "ok", text: "The server is ready" });
  assert.deepEqual(tidings(done("restart", { ok: { stopped: exit("stopped_by_mosaic"), started: { pid: 42 } } })), {
    opId: "op-1",
    tone: "ok",
    text: "Restarted: the server is ready",
  });
});

test("a failure is said in the Overwatch's own words", () => {
  const err = { code: "restart_halted", message: "The stop wasn't verified, so the server wasn't started again", params: {} };
  for (const kind of ["start", "stop", "restart"]) {
    assert.deepEqual(tidings(done(kind, { err })), { opId: "op-1", tone: "danger", text: err.message });
  }
});

test("an outcome that can't be read is said as such, never as success", () => {
  const unread = [
    [done("start", undefined), "The start ended, but its outcome can't be read here"],
    [done("start", "ok"), "The start ended, but its outcome can't be read here"],
    [done("restart", {}), "The restart ended, but its outcome can't be read here"],
    [done("stop", { err: "gone" }), "The stop ended, but its outcome can't be read here"],
    [done("reboot", { ok: {} }), "The operation ended, but its outcome can't be read here"],
    [{ op_id: "op-1" }, "The operation ended, but its outcome can't be read here"],
  ] as const;
  for (const [data, text] of unread) assert.deepEqual(tidings(data), { opId: "op-1", tone: "warn", text }, JSON.stringify(data));
});

test("data that names no operation tells nothing", () => {
  for (const data of [undefined, null, "op_done", {}, { op_id: 7, kind: "stop", outcome: { ok: exit("crashed") } }]) {
    assert.equal(tidings(data), undefined, JSON.stringify(data));
  }
});
