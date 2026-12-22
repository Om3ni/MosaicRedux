import assert from "node:assert/strict";
import { test } from "node:test";

import type { ExitClass } from "../../bindings/ExitClass";
import type { State } from "../../bindings/State";
import { branchWords, conflictWords, exitLook, exitPhrase, originWords, stateLook, underWayWords, updateWords } from "../src/presentation.ts";

const STATES: readonly State[] = ["unknown", "stopped", "starting", "updating", "running", "stopping", "stalled", "foreign"];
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

test("a run says where it came from, and a foreign one is never called managed", () => {
  assert.equal(originWords("spawned"), "started by Mosaic");
  assert.match(originWords("adopted"), /outside Mosaic/);
  assert.match(originWords(null), /not managed/);
});

test("the operation under way is said in plain words, without its op id", () => {
  const ports = { game: 7787, query: 27025 };
  const stop = { op_id: "stop-1", requested_at: "t", acknowledged: false, forced: null, scuttle: false };
  assert.deepEqual(underWayWords({ stop: null, start: null, restart: null }), []);
  assert.deepEqual(underWayWords({ stop, start: null, restart: null }), ["Stopping: waiting for the server to take the request"]);
  assert.deepEqual(underWayWords({ stop: { ...stop, acknowledged: true }, start: null, restart: null }), ["Stopping: the server is saving and shutting down"]);
  assert.deepEqual(underWayWords({ stop: { ...stop, forced: "t", scuttle: true }, start: null, restart: null }), ["Scuttled: waiting for the process to end"]);
  const start = { op_id: "start-1", requested_at: "t", stage: "spawning" as const, ports, update: false };
  assert.deepEqual(underWayWords({ stop: null, start, restart: null }), ["Starting: launching the server, ports 7787/27025"]);
  const update = { ...start, op_id: "update-1", stage: "updating" as const, update: true };
  assert.deepEqual(underWayWords({ stop: null, start: update, restart: null }), ["Updating: SteamCMD is downloading the update"]);
  const restart = { op_id: "restart-1", requested_at: "t", stage: "stopping" as const, stop: "stop-1", start: null };
  const said = underWayWords({ stop, start: null, restart });
  assert.equal(said[0], "Restart: stopping the server first");
  assert.ok(said.every((line) => !line.includes("-1")));
});

test("a branch is said as the person knows it", () => {
  assert.equal(branchWords("public"), "Enhanced");
  assert.equal(branchWords("conan-exiles-legacy"), "Legacy");
});

test("an update check is said as the Overwatch reports it, never up to date unless it answered", () => {
  const base = { installed: "26672347", installed_branch: "public", branch: "public" as const, branch_differs: false, problem: null, latest: null, checked_at: null, check_problem: null, checking_try: null, update_found: false };
  const at = (iso: string) => `at ${iso}`;
  assert.equal(updateWords(base, at), "never checked");
  assert.equal(updateWords({ ...base, checking_try: 0 }, at), "checking for updates: getting SteamCMD ready");
  assert.equal(updateWords({ ...base, checking_try: 2 }, at), "checking for updates (try 2 of 3)");
  assert.equal(updateWords({ ...base, checked_at: "t", check_problem: "no answer" }, at), "check failed at t: no answer");
  assert.equal(updateWords({ ...base, checked_at: "t", latest: "26672347" }, at), "up to date (checked at t)");
  assert.equal(updateWords({ ...base, checked_at: "t", latest: "26700000", update_found: true }, at), "update found: 26700000 (checked at t)");
});

test("a waiting conflict is named on hover, and nothing blinks without one", () => {
  assert.equal(conflictWords(0), undefined);
  assert.equal(conflictWords(1), "1 setting needs a decision: keep your queued value or the file's");
  assert.equal(conflictWords(3), "3 settings need a decision: keep your queued value or the file's");
});
