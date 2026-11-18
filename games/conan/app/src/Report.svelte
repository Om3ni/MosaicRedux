<!-- What the Overwatch reports about the install, shown as it reports it: the server, the operation
     under way, how the last run ended (always beside Stopped: `gui-plumbing.md`, amendment of
     2026-10-25, exit classes), an unclean world, and records the Overwatch couldn't keep. -->
<script lang="ts">
  import Facts, { type FactRow } from "@mosaic/ui/components/Facts.svelte";
  import Panel from "@mosaic/ui/components/Panel.svelte";
  import StatusPill from "@mosaic/ui/components/StatusPill.svelte";
  import { codeWords, elapsed } from "@mosaic/ui/format.ts";
  import { hint, stack } from "@mosaic/ui/theme/base.css.ts";

  import type { Snapshot } from "../../bindings/Snapshot";
  import { exitLook, restoreWords, snapshotWords } from "./presentation.ts";

  type Props = { snapshot: Snapshot; now: number };

  let { snapshot, now }: Props = $props();

  const yes = (value: boolean) => (value ? "yes" : "no");
  const or = (value: string | number | null | undefined, missing: string) => (value === null || value === undefined ? missing : String(value));

  const serverRows = $derived.by((): FactRow[] => {
    const server = snapshot.server;
    const rows: FactRow[] = [{ key: "State for", value: elapsed(snapshot.since, now) }];
    if (snapshot.reason) rows.push({ key: "Reason", value: codeWords(snapshot.reason) });
    if (!server) return [...rows, { key: "Server", value: "none running" }];
    rows.push(
      { key: "Process", value: `${server.pid} (${server.role})`, mono: true },
      { key: "Started", value: server.created, mono: true },
      { key: "Managed", value: server.origin ? codeWords(server.origin) : "no: foreign" },
      { key: "Control window", value: yes(server.control_window) },
      { key: "Game port", value: or(server.game_port, "not announced yet"), mono: true },
      { key: "Query port", value: or(server.query_port, "not announced yet"), mono: true },
    );
    if (snapshot.activity) {
      rows.push({ key: "Activity", value: `CPU ${snapshot.activity.cpu ? "moving" : "still"}, I/O ${snapshot.activity.io ? "moving" : "still"}` });
    }
    return rows;
  });

  const underWay = $derived.by((): FactRow[] => {
    const rows: FactRow[] = [];
    const { restart, stop, start } = snapshot;
    if (restart) rows.push({ key: "Restart", value: `${restart.op_id}: ${codeWords(restart.stage)}`, mono: true });
    if (stop) {
      const taken = stop.forced ? `${stop.scuttle ? "scuttled" : "forced"} ${stop.forced}` : stop.acknowledged ? "the server took it" : "waiting for the server to take it";
      rows.push({ key: "Stop", value: `${stop.op_id}: ${taken}`, mono: true });
    }
    if (start) rows.push({ key: "Start", value: `${start.op_id}: ${codeWords(start.stage)}, ports ${start.ports.game}/${start.ports.query}`, mono: true });
    return rows;
  });

  const lastExit = $derived(snapshot.last_exit);
  const exitRows = $derived.by((): FactRow[] => {
    if (!lastExit) return [];
    const rows: FactRow[] = [
      { key: "Process", value: String(lastExit.pid), mono: true },
      { key: "Classified", value: lastExit.observed, mono: true },
      { key: "Exit code", value: or(lastExit.exit_code, "not watched") },
      { key: "Crash recovery", value: lastExit.recoverable ? "may apply" : "never" },
    ];
    if (lastExit.reason) rows.unshift({ key: "Reason", value: codeWords(lastExit.reason) });
    if (lastExit.crash_record) rows.push({ key: "Crash record", value: lastExit.crash_record, mono: true });
    if (lastExit.snapshot) rows.push({ key: "Snapshot", value: snapshotWords(lastExit.snapshot) });
    if (lastExit.restore_offer) rows.push({ key: "Restore", value: restoreWords(lastExit.restore_offer) });
    return rows;
  });

  const troubles = $derived([
    ...(snapshot.ledger.status === "fine" ? [] : [`Ledger ${snapshot.ledger.status}: ${snapshot.ledger.detail ?? ""}`]),
    ...snapshot.record_failures,
    ...snapshot.orphan_problems,
  ]);
</script>

<div class={stack}>
  <Panel title="Server" flush>
    <Facts rows={serverRows} />
  </Panel>
  {#if underWay.length > 0}
    <Panel title="Under way" flush>
      <Facts rows={underWay} />
    </Panel>
  {/if}
</div>

<div class={stack}>
  {#if lastExit}
    {@const look = exitLook(lastExit.class)}
    <Panel title="Last run" flush>
      {#snippet aside()}<StatusPill tone={look.tone} label={look.label} />{/snippet}
      <Facts rows={exitRows} />
    </Panel>
  {/if}
  {#if snapshot.unclean_world}
    <Panel title="World">
      <p class={hint}>The last exit left the world's -wal behind. Its check on a copy: {codeWords(snapshot.unclean_world.result)}. A passing check doesn't prove the game state is complete.</p>
      {#each snapshot.unclean_world.detail as line (line)}<p class={hint}>{line}</p>{/each}
    </Panel>
  {/if}
  {#if troubles.length > 0}
    <Panel title="Records">
      {#each troubles as trouble (trouble)}<p class={hint}>{trouble}</p>{/each}
    </Panel>
  {/if}
</div>
