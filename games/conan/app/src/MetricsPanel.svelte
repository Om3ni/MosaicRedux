<!-- Home's Metrics box (user, 2026-11-19: "those are more metrics than anything"; `ui-spec.md`,
     amendment of 2026-11-19, later): memory and CPU from the Overwatch's own look at the process,
     every second, and who is on by name from the server query. Shown only while a run is watched.
     Names are shown, never logged (`CLAUDE.md` §8). -->
<script lang="ts">
  import InfoCell from "@mosaic/ui/components/InfoCell.svelte";
  import InfoGrid from "@mosaic/ui/components/InfoGrid.svelte";
  import Panel from "@mosaic/ui/components/Panel.svelte";
  import { bytes } from "@mosaic/ui/format.ts";
  import { hint } from "@mosaic/ui/theme/base.css.ts";

  import type { MetricsFacts } from "../../bindings/MetricsFacts";

  type Props = { metrics: MetricsFacts };

  let { metrics }: Props = $props();

  const names = $derived.by(() => {
    if (metrics.players === null) return metrics.players_problem ? `Who is on: the server query didn't answer (${metrics.players_problem}).` : "Who is on: not asked yet.";
    return metrics.players.length === 0 ? "Nobody connected." : `On now: ${metrics.players.map((player) => player.name).join(", ")}`;
  });
</script>

<Panel title="Metrics" flush>
  <InfoGrid>
    <InfoCell key="Memory" mono>{metrics.working_set != null ? `${bytes(metrics.working_set)} (peak ${bytes(metrics.peak_working_set ?? metrics.working_set)})` : "—"}</InfoCell>
    <InfoCell key="CPU" mono>{metrics.cpu_core_percent != null ? `${metrics.cpu_core_percent.toFixed(0)} % of a core` : "—"}</InfoCell>
  </InfoGrid>
  <p class={hint} style:padding="10px 14px">{names}</p>
</Panel>
