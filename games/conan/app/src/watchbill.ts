// The Scheduled actions box's editing (`conan-automation.md`, amendment of 2026-12-25): the frozen
// app's two-times-a-day grid, turned into the Overwatch's restart slots and back, its summary, and
// a warning's time as m:ss. Words and form state only: when a restart comes, the countdown and
// every rule are the Overwatch's (`CLAUDE.md` §6.4), which checks whatever is saved.

import type { CountdownFacts } from "../../bindings/CountdownFacts";
import type { RestartSlot } from "../../bindings/RestartSlot";
import type { Schedule } from "../../bindings/Schedule";

/** 0 for Sunday to 6 for Saturday: a weekday's bit in a slot's `days`. */
export const DAY_NAMES = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
/** The per-day rows' order, Monday first. */
export const WEEK = [1, 2, 3, 4, 5, 6, 0];
export const WEEKDAYS = [1, 2, 3, 4, 5];
export const WEEKEND = [6, 0];

/** Each weekday's two times, "HH:MM" or "" for none. */
export type Grid = string[][];

export function emptyGrid(): Grid {
  return Array.from({ length: 7 }, () => ["", ""]);
}

/** `04:00` for minute 240. */
export function clock(minute: number): string {
  return `${String(Math.floor(minute / 60)).padStart(2, "0")}:${String(minute % 60).padStart(2, "0")}`;
}

/** The minute of the day an `HH:MM` names, or undefined for anything else. */
export function minuteOf(time: string): number | undefined {
  const match = /^(\d{2}):(\d{2})$/.exec(time.trim());
  if (!match) return undefined;
  const hour = Number(match[1]);
  const minute = Number(match[2]);
  return hour < 24 && minute < 60 ? hour * 60 + minute : undefined;
}

/** The slots laid on the grid: each slot's time on each weekday it names, in that day's first free field. */
export function gridOf(slots: RestartSlot[]): Grid {
  const grid = emptyGrid();
  for (const slot of [...slots].sort((a, b) => a.minute - b.minute)) {
    const time = clock(slot.minute);
    for (let day = 0; day < 7; day++) {
      const times = grid[day];
      if (times === undefined || (slot.days & (1 << day)) === 0 || times.includes(time)) continue;
      const free = times.indexOf("");
      if (free >= 0) times[free] = time;
    }
  }
  return grid;
}

/** The grid as slots: one a time, its days every weekday that has it ("04:00 Mon–Fri" is one slot). */
export function slotsOf(grid: Grid): RestartSlot[] {
  const byMinute = new Map<number, number>();
  grid.forEach((times, day) => {
    for (const time of times) {
      const minute = minuteOf(time);
      if (minute !== undefined) byMinute.set(minute, (byMinute.get(minute) ?? 0) | (1 << day));
    }
  });
  return [...byMinute].sort(([a], [b]) => a - b).map(([minute, days]) => ({ minute, days }));
}

function timesOf(grid: Grid, day: number): string[] {
  return (grid[day] ?? []).filter((time) => time !== "");
}

/** "Mon–Fri 04:00 · Sat–Sun 06:00", or a row per day; "no times set" with none. */
export function summary(grid: Grid, split: boolean): string {
  const parts: string[] = [];
  if (split) {
    const weekdays = timesOf(grid, 1);
    const weekend = timesOf(grid, 6);
    if (weekdays.length > 0) parts.push(`Mon–Fri ${weekdays.join(", ")}`);
    if (weekend.length > 0) parts.push(`Sat–Sun ${weekend.join(", ")}`);
  } else {
    for (const day of WEEK) {
      const times = timesOf(grid, day);
      if (times.length > 0) parts.push(`${DAY_NAMES[day]} ${times.join(", ")}`);
    }
  }
  return parts.length > 0 ? parts.join(" · ") : "no times set";
}

/** In Weekday / Weekend, a lane is edited on every day of its group at once. */
export function setLane(grid: Grid, days: number[], field: number, time: string): void {
  for (const day of days) {
    const times = grid[day];
    if (times) times[field] = time;
  }
}

/** Switching to Weekday / Weekend: every weekday takes Monday's times, the weekend Saturday's, so what's shown is what's saved. */
export function folded(grid: Grid): Grid {
  const out = emptyGrid();
  for (const day of WEEKDAYS) out[day] = [...(grid[1] ?? ["", ""])];
  for (const day of WEEKEND) out[day] = [...(grid[6] ?? ["", ""])];
  return out;
}

/** `5:00` for 300 seconds. */
export function minutesSeconds(seconds: number): string {
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}

/** `5:00`, `0:30` or a bare number of seconds; undefined for anything else, never a guess. */
export function secondsOf(text: string): number | undefined {
  const trimmed = text.trim();
  const match = /^(\d+):(\d{2})$/.exec(trimmed);
  if (match) {
    const seconds = Number(match[2]);
    return seconds < 60 ? Number(match[1]) * 60 + seconds : undefined;
  }
  return /^\d+$/.test(trimmed) ? Number(trimmed) : undefined;
}

/** Two schedules the same as the Overwatch would run them: slots and warnings in any order. */
export function sameSchedule(a: Schedule, b: Schedule): boolean {
  const key = (schedule: Schedule) =>
    JSON.stringify({
      ...schedule,
      slots: schedule.slots.map((slot) => `${slot.minute}#${slot.days}`).sort(),
      warnings: schedule.warnings.map((warning) => `${warning.at_seconds}#${warning.message.trim()}`).sort(),
    });
  return key(a) === key(b);
}

/** The countdown chip's hover: why it runs, and whether players are warned. */
export function countdownTitle(countdown: CountdownFacts): string {
  const why = countdown.reasons.map((reason) => (reason.kind === "scheduled" ? `the ${reason.at.time} scheduled restart` : "an update the check found")).join(" and ");
  const warned = countdown.warned ? "Players are warned by RCON broadcast." : "RCON is off: players aren't warned in-game. The restart still saves the world.";
  return `For ${why}. ${warned} It ends early if nobody is on.`;
}

/** The countdown chip's time: what's left until `endsAt` at `now`, as m:ss. Display only. */
export function countdownWords(endsAt: string, now: number): string {
  const end = Date.parse(endsAt);
  if (Number.isNaN(end)) throw new Error(`Not a time: ${endsAt}`);
  return minutesSeconds(Math.max(0, Math.ceil((end - now) / 1000)));
}
