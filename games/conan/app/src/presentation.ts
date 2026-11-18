// How Conan's states and exit classes look: a word and a tone for each. Presentation only: what
// the state is, and what it allows, comes from the Overwatch (`CLAUDE.md` §6.4).

import type { Tone } from "@mosaic/ui/theme/tones.ts";

import type { ExitClass } from "../../bindings/ExitClass";
import type { State } from "../../bindings/State";

export type Look = { tone: Tone; label: string; pulsing: boolean };

export function stateLook(state: State): Look {
  switch (state) {
    case "running":
      return { tone: "ok", label: "Running", pulsing: true };
    case "starting":
      return { tone: "info", label: "Starting", pulsing: true };
    case "stopping":
      return { tone: "warn", label: "Stopping", pulsing: true };
    case "stalled":
      return { tone: "danger", label: "Stalled", pulsing: false };
    case "stopped":
      return { tone: "quiet", label: "Stopped", pulsing: false };
    case "foreign":
      return { tone: "info", label: "Foreign", pulsing: false };
    case "unknown":
      // Unknown is never Stopped: it asks to be looked at.
      return { tone: "warn", label: "Unknown", pulsing: false };
  }
}

export function exitLook(exit: ExitClass): { tone: Tone; label: string } {
  switch (exit) {
    case "stopped_by_mosaic":
      return { tone: "ok", label: "Stopped by Mosaic, verified" };
    case "stopped_outside_mosaic":
      return { tone: "quiet", label: "Stopped outside Mosaic" };
    case "stopped_unverified":
      return { tone: "warn", label: "Stopped, unverified" };
    case "crashed":
      return { tone: "danger", label: "Crashed" };
  }
}

/** How a run ended, inside a sentence: "stopped by Mosaic, verified". */
export function exitPhrase(exit: ExitClass): string {
  const { label } = exitLook(exit);
  return label.charAt(0).toLowerCase() + label.slice(1);
}
