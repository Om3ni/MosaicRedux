// How Conan's states and exit classes look: a word and a tone for each. Presentation only: what
// the state is, and what it allows, comes from the Overwatch (`CLAUDE.md` §6.4).

import { bytes } from "@mosaic/ui/format.ts";
import type { Tone } from "@mosaic/ui/theme/tones.ts";

import type { Branch } from "../../bindings/Branch";
import type { BuildFacts } from "../../bindings/BuildFacts";
import type { CapabilityFacts } from "../../bindings/CapabilityFacts";
import type { ExitClass } from "../../bindings/ExitClass";
import type { MetricsFacts } from "../../bindings/MetricsFacts";
import type { Origin } from "../../bindings/Origin";
import type { Snapshot } from "../../bindings/Snapshot";
import type { StartStage } from "../../bindings/StartStage";
import type { State } from "../../bindings/State";

export type Look = { tone: Tone; label: string; pulsing: boolean };

export function stateLook(state: State): Look {
  switch (state) {
    case "running":
      return { tone: "ok", label: "Running", pulsing: true };
    case "starting":
      return { tone: "info", label: "Starting", pulsing: true };
    case "updating":
      return { tone: "info", label: "Updating", pulsing: true };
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

/** A capability in the status strip: its name, and its standing as a tone (`ui-spec.md`,
 * amendment of 2026-11-19, item 4). The standing is the Overwatch's; only the look is here. */
export function capabilityLook(capability: CapabilityFacts): { tone: Tone; label: string } {
  const label = { process: "Process", records: "Records", rcon: "RCON" }[capability.name];
  switch (capability.status) {
    case "ok":
      return { tone: "ok", label };
    case "degraded":
      return { tone: "warn", label };
    case "unavailable":
      return { tone: "danger", label };
  }
}

/** A branch as the person knows it (`docs/evidence/conan-branches-2026-11-19.md`). */
export function branchWords(branch: Branch): string {
  return branch === "public" ? "Enhanced" : "Legacy";
}

/** What the last update check found, for the Server card (`conan-automation.md`, A4.2 opening,
 * item 5): every fact is the Overwatch's; only the words are here. */
export function updateWords(build: BuildFacts, shownTime: (iso: string) => string): string {
  if (build.checking_try !== null) return build.checking_try === 0 ? "checking for updates: getting SteamCMD ready" : `checking for updates (try ${build.checking_try} of 3)`;
  if (build.checked_at === null) return "never checked";
  const when = shownTime(build.checked_at);
  if (build.check_problem !== null) return `check failed ${when}: ${build.check_problem}`;
  return build.update_found ? `update found: ${build.latest ?? "?"} (checked ${when})` : `up to date (checked ${when})`;
}

/** Where the run came from, for the Server card (`ui-spec.md`, amendment of 2026-11-19, later). */
export function originWords(origin: Origin | null): string {
  if (origin === "spawned") return "started by Mosaic";
  if (origin === "adopted") return "adopted: started outside Mosaic";
  return "foreign: not managed";
}

/** The operation under way, in plain words for Home: no op ids, which stay in the journal. */
export function underWayWords(snapshot: Pick<Snapshot, "stop" | "start" | "restart">): string[] {
  const words: string[] = [];
  const { restart, stop, start } = snapshot;
  if (restart) {
    const stage = { stopping: "stopping the server first", stopped: "the server stopped; starting it again", starting: "starting the server again" }[restart.stage];
    words.push(`Restart: ${stage}`);
  }
  if (stop) {
    if (stop.forced) words.push(stop.scuttle ? "Scuttled: waiting for the process to end" : "Forced: waiting for the process to end");
    else words.push(stop.acknowledged ? "Stopping: the server is saving and shutting down" : "Stopping: waiting for the server to take the request");
  }
  if (start) {
    const doing = start.update ? "Updating" : "Starting";
    const stages: Record<StartStage, string> = {
      checking: "checking for updates",
      snapshotting: "keeping a copy of the world before the update",
      updating: "SteamCMD is downloading the update",
      verifying: "checking the update landed",
      spawning: "launching the server",
      spawned: "launching the server",
      identifying: "launching the server",
      starting: "the server is booting",
    };
    const stage = stages[start.stage];
    words.push(start.update ? `${doing}: ${stage}` : `${doing}: ${stage}, ports ${start.ports.game}/${start.ports.query}`);
  }
  return words;
}

/** What a count of conflicts waiting asks of the user, for a blinking entry's hover; none when none. */
export function conflictWords(conflicts: number): string | undefined {
  if (conflicts <= 0) return undefined;
  return conflicts === 1 ? "1 setting needs a decision: keep your queued value or the file's" : `${conflicts} settings need a decision: keep your queued value or the file's`;
}

/** The status strip's live readout while a run is watched, as Funcom's launcher shows its bar
 * (`ui-spec.md`, amendment of 2026-12-23): the machine's load, the server's CPU and memory, and
 * its I/O since it started. A fact the Overwatch couldn't read at this look is left out. */
export function vitalsStrip(metrics: MetricsFacts): string[] {
  const parts: string[] = [];
  if (metrics.machine_load_percent !== null) parts.push(`System load ${metrics.machine_load_percent.toFixed(0)} %`);
  if (metrics.cpu_core_percent !== null) parts.push(`Server CPU ${metrics.cpu_core_percent.toFixed(0)} % of a core`);
  if (metrics.working_set !== null) parts.push(`Memory ${bytes(metrics.working_set)}${metrics.peak_working_set !== null ? ` (peak ${bytes(metrics.peak_working_set)})` : ""}`);
  if (metrics.io !== null) {
    const count = (n: number) => n.toLocaleString("en-US");
    parts.push(`${count(metrics.io.read_ops)} reads (${bytes(metrics.io.read_bytes)}), ${count(metrics.io.write_ops)} writes (${bytes(metrics.io.write_bytes)}), ${count(metrics.io.other_ops)} other (${bytes(metrics.io.other_bytes)})`);
  }
  return parts;
}
