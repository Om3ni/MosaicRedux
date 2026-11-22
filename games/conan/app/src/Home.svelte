<!-- Home, in the original app's shape (`ui-spec.md`, amendment of 2026-11-19, later): the state
     panels across the top while they matter, then the server's side. Essentials (A7) takes the left
     column when it exists; until then the server's side takes the whole width. Development detail
     (the process, the last run) isn't here: the pill says how the last run ended, and the status
     strip's Records says when records can't be kept. -->
<script lang="ts">
  import type { OverwatchClient } from "@mosaic/ui/client.ts";
  import Panel from "@mosaic/ui/components/Panel.svelte";
  import { codeWords } from "@mosaic/ui/format.ts";
  import { hint, stack, wide } from "@mosaic/ui/theme/base.css.ts";

  import type { Methods } from "../../bindings/Methods";
  import type { Snapshot } from "../../bindings/Snapshot";
  import MetricsPanel from "./MetricsPanel.svelte";
  import NetworkPanel from "./NetworkPanel.svelte";
  import QuickActions from "./QuickActions.svelte";
  import { underWayWords } from "./presentation.ts";
  import ServerPanel from "./ServerPanel.svelte";

  type Props = { client: OverwatchClient<Methods, Snapshot>; snapshot: Snapshot; now: number };

  let { client, snapshot, now }: Props = $props();

  const underWay = $derived(underWayWords(snapshot));
</script>

{#if underWay.length > 0}
  <div class={wide}>
    <Panel title="Under way">
      {#each underWay as line (line)}<p class={hint}>{line}</p>{/each}
    </Panel>
  </div>
{/if}
{#if snapshot.unclean_world}
  <div class={wide}>
    <Panel title="World">
      <p class={hint}>The last exit left the world's -wal behind. Its check on a copy: {codeWords(snapshot.unclean_world.result)}. A passing check doesn't prove the game state is complete.</p>
      {#each snapshot.unclean_world.detail as line (line)}<p class={hint}>{line}</p>{/each}
    </Panel>
  </div>
{/if}
<!-- The original's shape: settings on the left (Essentials comes with A7, above Network & RCON),
     the server on the right. -->
<div class={stack}>
  <NetworkPanel {client} {snapshot} />
</div>
<div class={stack}>
  <ServerPanel {client} {snapshot} {now} />
  <QuickActions {client} {snapshot} />
  {#if snapshot.metrics}<MetricsPanel metrics={snapshot.metrics} />{/if}
</div>
