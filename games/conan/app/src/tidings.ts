// The tidings of an operation this window asked for: how it ended, in words, when its `op_done`
// arrives (`gui-plumbing.md`, amendment of 2026-11-17, later, item 5). A failure is said in the
// Overwatch's own words; a stop's end with how the run ended, in that exit class's tone, never
// "finished" alone; an outcome this window can't read is said as such, never as success. Words
// only: the outcome itself is the Overwatch's (`CLAUDE.md` §6.4).

import { isConduitError } from "@mosaic/ui/client.ts";
import type { ToastTone } from "@mosaic/ui/theme/tones.ts";

import type { ExitClass } from "../../bindings/ExitClass";
import type { OpKind } from "../../bindings/OpKind";
import { exitLook, exitPhrase } from "./presentation.ts";

/** What to say about an ended operation, and which operation it was. */
export type Tidings = { opId: string; tone: ToastTone; text: string };

const KINDS: readonly OpKind[] = ["start", "update", "stop", "restart"];
const EXIT_CLASSES: readonly ExitClass[] = ["stopped_by_mosaic", "stopped_outside_mosaic", "stopped_unverified", "crashed"];

/** The tidings of an `op_done` event's data; nothing when the data names no operation. */
export function tidings(data: unknown): Tidings | undefined {
  if (typeof data !== "object" || data === null || !("op_id" in data) || typeof data.op_id !== "string") return undefined;
  const opId = data.op_id;
  const kind = "kind" in data ? KINDS.find((known) => known === data.kind) : undefined;
  const outcome = "outcome" in data ? data.outcome : undefined;
  const unread = (what: string): Tidings => ({ opId, tone: "warn", text: `The ${what} ended, but its outcome can't be read here` });
  if (kind === undefined) return unread("operation");
  if (typeof outcome !== "object" || outcome === null) return unread(kind);
  if ("err" in outcome) return isConduitError(outcome.err) ? { opId, tone: "danger", text: outcome.err.message } : unread(kind);
  if (!("ok" in outcome)) return unread(kind);
  switch (kind) {
    case "stop": {
      const ended = exitClassOf(outcome.ok);
      if (ended === undefined) return { opId, tone: "warn", text: "The stop finished, but how the run ended can't be read here" };
      const { tone } = exitLook(ended);
      if (scuttled(outcome.ok)) return { opId, tone: "warn", text: "Scuttled: the server ended without saving more. A restore is offered." };
      return { opId, tone: tone === "quiet" ? "info" : tone, text: `The stop finished: ${exitPhrase(ended)}` };
    }
    case "start":
      return { opId, tone: "ok", text: "The server is ready" };
    case "restart":
      return { opId, tone: "ok", text: "Restarted: the server is ready" };
    case "update":
      return { opId, tone: "ok", text: "Updated: the server and its Workshop mods are as Steam has them" };
  }
}

function scuttled(facts: unknown): boolean {
  return typeof facts === "object" && facts !== null && "reason" in facts && facts.reason === "scuttled";
}

function exitClassOf(facts: unknown): ExitClass | undefined {
  if (typeof facts !== "object" || facts === null || !("class" in facts)) return undefined;
  return EXIT_CLASSES.find((known) => known === facts.class);
}
