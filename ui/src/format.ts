// Formatting for people (`gui-plumbing.md` §5): one home for each way a number or a time is
// written, so no screen writes its own. Only what the windows use so far is here; `m:ss`,
// `HH:MM` and readable key names arrive with the screens that need them.

/** A typed error's code or a `can` flag's reason, as words: "not_running" → "not running". The
 * Overwatch words its errors itself (`message`); a code with no message, such as a denied
 * control's reason, is shown this way rather than through a second table of English here. */
export function codeWords(code: string): string {
  return code.replaceAll("_", " ");
}

/** "1 mod", "3 mods". `many` for a word whose plural isn't an added "s". */
export function plural(count: number, one: string, many: string = `${one}s`): string {
  return `${count} ${count === 1 ? one : many}`;
}

const KIB = 1024;
const UNITS = ["bytes", "KiB", "MiB", "GiB", "TiB"];

/** A size in the binary units Windows reports memory in: "512 bytes", "9.3 GiB". */
export function bytes(count: number): string {
  if (count < KIB) return plural(count, "byte");
  let value = count;
  let unit = 0;
  while (value >= KIB && unit < UNITS.length - 1) {
    value /= KIB;
    unit += 1;
  }
  return `${value.toFixed(1)} ${UNITS[unit]}`;
}

/** A moment (ISO 8601) in this machine's local time, in the one format every window shows:
 * "2026-11-18 18:42:15". A time off the wire is never shown as it comes (`ui-spec.md` §2). */
export function localTime(iso: string): string {
  const at = new Date(iso);
  if (Number.isNaN(at.getTime())) throw new Error(`Not a time: ${iso}`);
  const two = (n: number) => String(n).padStart(2, "0");
  return `${at.getFullYear()}-${two(at.getMonth() + 1)}-${two(at.getDate())} ${two(at.getHours())}:${two(at.getMinutes())}:${two(at.getSeconds())}`;
}

/** How long ago `from` (ISO 8601) was at `now` (milliseconds since the epoch), to the largest
 * two units that matter: "12 s", "3 min", "2 h 5 min", "4 d 3 h". For display only: no rule
 * is ever drawn from it (`CLAUDE.md` §2). A time in the future reads "just now". */
export function elapsed(from: string, now: number): string {
  const then = Date.parse(from);
  if (Number.isNaN(then)) throw new Error(`Not a time: ${from}`);
  const seconds = Math.max(0, Math.floor((now - then) / 1000));
  if (seconds < 1) return "just now";
  if (seconds < 60) return `${seconds} s`;
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${minutes} min`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return minutes % 60 === 0 ? `${hours} h` : `${hours} h ${minutes % 60} min`;
  const days = Math.floor(hours / 24);
  return hours % 24 === 0 ? `${days} d` : `${days} d ${hours % 24} h`;
}
