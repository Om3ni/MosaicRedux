// The mod list as the person edits it in the window (`conan-dev-workflow.md`, decisions 12 and 31;
// `conan-mods.md`, A4.1's contract). These only reorder the list the person is making: whether a
// line is valid, and whether the edit is written now or at the next stop, are the Overwatch's.

import type { ModLineFacts } from "../../bindings/ModLineFacts";
import type { ModListFacts } from "../../bindings/ModListFacts";

/** The list the person edits: the queued edit when there is one, since that's what the next stop
 * writes, otherwise the file's. A conflict is shown apart and edited only once chosen. */
export function shownLines(list: ModListFacts): ModLineFacts[] {
  return list.pending?.lines ?? list.lines;
}

/** Moves the line at `from` (0-based) to `position` (1-based, as the row shows it). Past the end
 * goes to the bottom; 0 or less to the top (decision 31). */
export function moveTo<T>(lines: readonly T[], from: number, position: number): T[] {
  const result = [...lines];
  const [moved] = result.splice(from, 1);
  if (moved === undefined) return [...lines];
  const to = Math.min(Math.max(position, 1), lines.length) - 1;
  result.splice(to, 0, moved);
  return result;
}

/** A position as typed: a whole number, or nothing (refused where it's typed, decision 31). */
export function typedPosition(text: string): number | undefined {
  const trimmed = text.trim();
  return /^-?\d+$/.test(trimmed) ? Number(trimmed) : undefined;
}

export function without<T>(lines: readonly T[], index: number): T[] {
  return lines.filter((_, at) => at !== index);
}

/** Every position typed at once, applied in row order: each typed row goes to its number, the
 * rest keep their order around them (decision 12: the rows read 1 2 3 5 4 until applied). */
export function applyTyped<T>(lines: readonly T[], typed: ReadonlyMap<number, number>): T[] {
  let result = [...lines];
  const order = [...typed.entries()].sort(([a], [b]) => a - b);
  // Each move is made on the row as it stands after the moves before it.
  const items = order.map(([index, position]) => ({ item: lines[index], position }));
  for (const { item, position } of items) {
    if (item === undefined) continue;
    result = moveTo(result, result.indexOf(item), position);
  }
  return result;
}
