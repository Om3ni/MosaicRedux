import assert from "node:assert/strict";
import { test } from "node:test";

import type { Schedule } from "../../bindings/Schedule";
import { countdownWords, emptyGrid, folded, gridOf, minuteOf, sameSchedule, secondsOf, setLane, slotsOf, summary, WEEKDAYS } from "../src/watchbill.ts";

const MON_FRI = 0b011_1110;
const WEEKEND = 0b100_0001;

test("the grid and the slots turn into each other, one slot a time", () => {
  const slots = [
    { minute: 240, days: MON_FRI },
    { minute: 360, days: WEEKEND },
  ];
  const grid = gridOf(slots);
  assert.deepEqual(grid[1], ["04:00", ""]);
  assert.deepEqual(grid[0], ["06:00", ""]);
  assert.deepEqual(slotsOf(grid), slots);
  assert.equal(summary(grid, true), "Mon–Fri 04:00 · Sat–Sun 06:00");
  assert.equal(summary(grid, false), "Mon 04:00 · Tue 04:00 · Wed 04:00 · Thu 04:00 · Fri 04:00 · Sat 06:00 · Sun 06:00");
  assert.equal(summary(emptyGrid(), true), "no times set");
});

test("a lane edits its whole group, and folding keeps what's shown", () => {
  const grid = emptyGrid();
  setLane(grid, WEEKDAYS, 1, "18:51");
  assert.deepEqual(slotsOf(grid), [{ minute: 1131, days: MON_FRI }]);
  grid[3] = ["05:00", ""];
  assert.deepEqual(slotsOf(folded(grid)), [{ minute: 1131, days: MON_FRI }], "Wednesday's own time goes: the lanes show Monday's");
});

test("times and warnings are read exactly, never guessed", () => {
  assert.equal(minuteOf("04:00"), 240);
  assert.equal(minuteOf("24:00"), undefined);
  assert.equal(minuteOf("4:00"), undefined);
  assert.equal(secondsOf("5:00"), 300);
  assert.equal(secondsOf("0:30"), 30);
  assert.equal(secondsOf("45"), 45);
  assert.equal(secondsOf("1:75"), undefined);
  assert.equal(secondsOf("soon"), undefined);
  assert.equal(countdownWords("2026-12-25T04:00:00.0000000Z", Date.parse("2026-12-25T03:55:00Z")), "5:00");
  assert.equal(countdownWords("2026-12-25T04:00:00.0000000Z", Date.parse("2026-12-25T04:01:00Z")), "0:00");
});

test("a schedule is unchanged when only its order is", () => {
  const schedule: Schedule = {
    restarts: true,
    split: true,
    slots: [
      { minute: 240, days: MON_FRI },
      { minute: 360, days: WEEKEND },
    ],
    warnings: [
      { at_seconds: 300, message: "Server restarting in {t}." },
      { at_seconds: 60, message: "Server restarting in {t}." },
    ],
    check: true,
    check_minutes: 30,
    restart_on_update: true,
    least_up_minutes: 120,
  };
  assert.ok(sameSchedule(schedule, { ...schedule, slots: [...schedule.slots].reverse(), warnings: [...schedule.warnings].reverse() }));
  assert.ok(!sameSchedule(schedule, { ...schedule, least_up_minutes: 0 }));
});
