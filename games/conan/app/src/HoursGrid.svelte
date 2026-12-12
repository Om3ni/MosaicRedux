<!-- One of the two hours grids, step A7.2c (`conan-settings-screen.md`, amendment of 2026-12-11): the
     original's shape (`ScheduleField.svelte` at `pz-frozen`, the user's screenshot of 2026-12-02), its
     label with "weekly · server-local time", then a framed table of Day, Active, Start and End. Each
     cell is a setting of its own, drawn by the one `SettingControl` and saved with the screen's other
     drafts; its queued edit or conflict is listed under the table. The cells, their days and their
     times as HH:MM are the Overwatch's. -->
<script lang="ts">
  import type { OverwatchClient } from "@mosaic/ui/client.ts";
  import {
    formNoteWarn,
    hoursBlock,
    hoursDay,
    hoursHead,
    hoursLabel,
    hoursNote,
    hoursOff,
    hoursRow,
    hoursStandings,
    hoursTable,
    sheetKey,
  } from "@mosaic/ui/theme/base.css.ts";

  import type { EditApplies } from "../../bindings/EditApplies";
  import type { HoursColumn } from "../../bindings/HoursColumn";
  import type { Methods } from "../../bindings/Methods";
  import type { SheetRow } from "../../bindings/SheetRow";
  import type { Snapshot } from "../../bindings/Snapshot";
  import { type Drafts, truth } from "./drafts.svelte.ts";
  import type { Keyring } from "./keyring.svelte.ts";
  import SettingControl from "./SettingControl.svelte";
  import SettingStanding from "./SettingStanding.svelte";

  type Props = {
    client: OverwatchClient<Methods, Snapshot>;
    /** The grid's cells, in the Overwatch's order: day by day, Active, Start, End. */
    rows: SheetRow[];
    drafts: Drafts;
    keyring: Keyring;
    disabled: boolean;
    applies: EditApplies;
    settled: () => void;
    /** A cell hovered or focused, for the side pane. */
    choose: (row: SheetRow) => void;
  };

  let { client, rows, drafts, keyring, disabled, applies, settled, choose }: Props = $props();

  const head = $derived(rows[0]?.cell);
  /** The days present, each with its cells by column (a search may find only some). */
  const days = $derived.by(() => {
    const out: { day: string; cells: Partial<Record<HoursColumn, SheetRow>> }[] = [];
    for (const row of rows) {
      if (!row.cell) continue;
      let day = out.find((entry) => entry.day === row.cell?.day);
      if (!day) {
        day = { day: row.cell.day, cells: {} };
        out.push(day);
      }
      day.cells[row.cell.column] = row;
    }
    return out;
  });
  const standing = $derived(rows.filter((row) => row.facts.pending || row.facts.conflict || row.facts.problem));
</script>

{#snippet cell(row: SheetRow | undefined)}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div onfocusin={() => row && choose(row)}>
    {#if row}<SettingControl {row} {drafts} {keyring} {disabled} fit="sheet" />{:else}<span class={sheetKey}>—</span>{/if}
  </div>
{/snippet}

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class={hoursBlock} onmouseenter={() => rows[0] && choose(rows[0])}>
  <div class={hoursLabel}>{head?.grid_label}<span class={hoursNote}>weekly · server-local time</span></div>
  <div class={hoursTable}>
    <div class={[hoursRow, hoursHead]}><span>Day</span><span>Active</span><span>Start</span><span>End</span><span></span></div>
    {#each days as day (day.day)}
      {@const active = day.cells.active}
      {@const off = active !== undefined && !truth(drafts.valueOf(active))}
      {@const unsaved = Object.values(day.cells).some((row) => row !== undefined && drafts.has(row.facts.setting))}
      <div class={hoursRow}>
        <span class={[hoursDay, off && hoursOff]}>{day.day}</span>
        {@render cell(active)}
        <div class={[off && hoursOff]}>{@render cell(day.cells.start)}</div>
        <div class={[off && hoursOff]}>{@render cell(day.cells.end)}</div>
        <span class={formNoteWarn} title="Not saved">{unsaved ? "●" : ""}</span>
      </div>
    {/each}
  </div>
  {#if standing.length > 0}
    <div class={hoursStandings}>
      {#each standing as row (row.facts.setting)}
        <div><span class={sheetKey}>{row.label}</span><SettingStanding {client} facts={row.facts} {applies} {settled} /></div>
      {/each}
    </div>
  {/if}
</div>
