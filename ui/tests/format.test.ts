import assert from "node:assert/strict";
import { test } from "node:test";

import { bytes, codeWords, elapsed, localTime, plural } from "../src/format.ts";

test("plurals", () => {
  assert.equal(plural(1, "mod"), "1 mod");
  assert.equal(plural(0, "mod"), "0 mods");
  assert.equal(plural(3, "entry", "entries"), "3 entries");
});

test("sizes in binary units", () => {
  assert.equal(bytes(1), "1 byte");
  assert.equal(bytes(512), "512 bytes");
  assert.equal(bytes(1536), "1.5 KiB");
  assert.equal(bytes(11_090_000_000), "10.3 GiB");
});

test("a time off the wire is shown in local time, in one format", () => {
  const iso = "2026-11-18T23:31:58.9222241Z";
  const at = new Date(iso);
  const two = (n: number) => String(n).padStart(2, "0");
  const expected = `${at.getFullYear()}-${two(at.getMonth() + 1)}-${two(at.getDate())} ${two(at.getHours())}:${two(at.getMinutes())}:${two(at.getSeconds())}`;
  assert.equal(localTime(iso), expected);
  assert.match(localTime(iso), /^\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}$/);
  assert.throws(() => localTime("not a time"));
});

test("elapsed time, to its two largest units", () => {
  const from = "2026-11-18T01:16:30.0770201Z";
  const at = (seconds: number) => Date.parse(from) + seconds * 1000;
  assert.equal(elapsed(from, at(0.4)), "just now");
  assert.equal(elapsed(from, at(-30)), "just now", "a clock behind the Overwatch's never reads negative");
  assert.equal(elapsed(from, at(12)), "12 s");
  assert.equal(elapsed(from, at(3 * 60 + 5)), "3 min");
  assert.equal(elapsed(from, at(2 * 3600)), "2 h");
  assert.equal(elapsed(from, at(2 * 3600 + 5 * 60)), "2 h 5 min");
  assert.equal(elapsed(from, at(4 * 86400 + 3 * 3600)), "4 d 3 h");
  assert.throws(() => elapsed("not a time", at(0)), /Not a time/);
});

test("codes as words", () => {
  assert.equal(codeWords("stopping_outside_mosaic"), "stopping outside mosaic");
});
