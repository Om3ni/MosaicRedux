import assert from "node:assert/strict";
import { test } from "node:test";

import type { ExitClass } from "../../bindings/ExitClass";
import type { State } from "../../bindings/State";
import { exitLook, exitPhrase, restoreWords, snapshotWords, stateLook } from "../src/presentation.ts";

const STATES: readonly State[] = ["unknown", "stopped", "starting", "running", "stopping", "stalled", "foreign"];
const EXITS: readonly ExitClass[] = ["stopped_by_mosaic", "stopped_outside_mosaic", "stopped_unverified", "crashed"];

test("Unknown never looks like Stopped (CLAUDE.md §11 case 3)", () => {
  const unknown = stateLook("unknown");
  const stopped = stateLook("stopped");
  assert.equal(unknown.label, "Unknown");
  assert.notEqual(unknown.tone, stopped.tone);
  assert.notEqual(unknown.tone, "quiet", "Unknown asks to be looked at");
});

test("every state has its own word", () => {
  const labels = STATES.map((state) => stateLook(state).label);
  assert.equal(new Set(labels).size, STATES.length, labels.join(", "));
});

test("only a stop by Mosaic is said to be verified", () => {
  for (const exit of EXITS) {
    const { label } = exitLook(exit);
    assert.equal(/\bverified\b/.test(label), exit === "stopped_by_mosaic", label);
  }
  assert.equal(exitLook("crashed").tone, "danger");
});

test("inside a sentence, only the first letter is lowered", () => {
  assert.equal(exitPhrase("stopped_by_mosaic"), "stopped by Mosaic, verified");
  assert.equal(exitPhrase("crashed"), "crashed");
});

test("a snapshot and a restore offer are said as they stand", () => {
  assert.equal(snapshotWords("pending"), "pending");
  assert.equal(snapshotWords({ taken: "after-stop x" }), "taken: after-stop x");
  assert.equal(snapshotWords({ failed: "no world" }), "not taken: no world");
  assert.equal(restoreWords("open"), "offered");
  assert.equal(restoreWords({ restored: "slot base" }), "restored: slot base");
  assert.equal(restoreWords("started"), "closed: the server was started");
  assert.equal(restoreWords("dismissed"), "dismissed");
});
