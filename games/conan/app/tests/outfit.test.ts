import assert from "node:assert/strict";
import { test } from "node:test";

import type { ModLineFacts } from "../../bindings/ModLineFacts";
import type { ModLinesPage } from "../../bindings/ModLinesPage";
import { applyTyped, moveTo, readPages, shownLines, typedPosition, without } from "../src/outfit.ts";

const list = ["A", "B", "C", "D", "E"];

test("typing 5 on the fourth mod moves it to fifth (decision 12)", () => {
  assert.deepEqual(moveTo(list, 3, 5), ["A", "B", "C", "E", "D"]);
  assert.deepEqual(moveTo(list, 4, 1), ["E", "A", "B", "C", "D"]);
  assert.deepEqual(moveTo(list, 1, 2), list, "its own place changes nothing");
});

test("a position past the end goes to the bottom, 0 or less to the top (decision 31)", () => {
  assert.deepEqual(moveTo(list, 0, 99), ["B", "C", "D", "E", "A"]);
  assert.deepEqual(moveTo(list, 2, 0), ["C", "A", "B", "D", "E"]);
  assert.deepEqual(moveTo(list, 2, -4), ["C", "A", "B", "D", "E"]);
  assert.deepEqual(moveTo(list, 9, 1), list, "no such row: nothing moves");
});

test("only a whole number is a position", () => {
  assert.equal(typedPosition(" 5 "), 5);
  assert.equal(typedPosition("-1"), -1);
  assert.equal(typedPosition("2.5"), undefined);
  assert.equal(typedPosition("five"), undefined);
  assert.equal(typedPosition(""), undefined);
});

test("several typed positions apply in row order, the rest keeping theirs", () => {
  assert.deepEqual(applyTyped(list, new Map([[3, 5]])), ["A", "B", "C", "E", "D"]);
  assert.deepEqual(applyTyped(list, new Map([[4, 1], [0, 5]])), ["E", "B", "C", "D", "A"]);
  assert.deepEqual(applyTyped(list, new Map()), list);
  assert.deepEqual(without(list, 1), ["A", "C", "D", "E"]);
});

const line = (path: string): ModLineFacts => ({ path, name: path, picture: null, gone_from_workshop: false, local_picture: false, workshop_id: null, packed_workshop_id: null, packed_problem: null, twin: false, problem: null, mounted: null });

test("the list edited is the queued one when there is one, else the file's", () => {
  const read = { revision: "r", file: [line("file")], queued: null, conflict: null };
  assert.deepEqual(shownLines(read), [line("file")]);
  assert.deepEqual(shownLines({ ...read, queued: [line("queued")] }), [line("queued")]);
});

/** A list served in pages of two, at revision `revision(from)`. */
const served = (paths: string[], revision: (from: number) => string = () => "r") => async (from: number): Promise<ModLinesPage> => {
  const next = from + 2 < paths.length ? from + 2 : null;
  return { revision: revision(from), lines: paths.slice(from, from + 2).map(line), total: paths.length, next };
};

test("a list is read page by page, in order, once (amendment of 2026-12-23)", async () => {
  assert.deepEqual(await readPages(served(["a", "b", "c", "d", "e"])), { revision: "r", lines: ["a", "b", "c", "d", "e"].map(line) });
  assert.deepEqual(await readPages(served([])), { revision: "r", lines: [] });
});

test("pages from two revisions, or a refused page, read as nothing yet, never a mixed list", async () => {
  assert.equal(await readPages(served(["a", "b", "c"], (from) => (from === 0 ? "r1" : "r2"))), undefined);
  assert.equal(await readPages(async () => undefined), undefined);
});

test("a page that doesn't move on is a defect, never a loop", async () => {
  await assert.rejects(readPages(async () => ({ revision: "r", lines: [], total: 3, next: 0 })));
});
