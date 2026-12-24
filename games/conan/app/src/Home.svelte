<!-- Home, in the original app's shape (`ui-spec.md`, amendment of 2026-11-19, later): the state
     panels across the top while they matter, then the server's side. Essentials (A7) takes the left
     column when it exists; until then the server's side takes the whole width. Development detail
     (the process, the last run) isn't here: the pill says how the last run ended, and the status
     strip's Records says when records can't be kept. -->
<script lang="ts">
  import type { OverwatchClient } from "@mosaic/ui/client.ts";
  import Button from "@mosaic/ui/components/Button.svelte";
  import Panel from "@mosaic/ui/components/Panel.svelte";
  import { codeWords } from "@mosaic/ui/format.ts";
  import { run } from "@mosaic/ui/run.ts";
  import { hint, stack, wide } from "@mosaic/ui/theme/base.css.ts";

  import type { Methods } from "../../bindings/Methods";
  import type { Snapshot } from "../../bindings/Snapshot";
  import MetricsPanel from "./MetricsPanel.svelte";
  import SettingsForm from "./SettingsForm.svelte";
  import QuickActions from "./QuickActions.svelte";
  import { underWayWords } from "./presentation.ts";
  import ServerPanel from "./ServerPanel.svelte";
  import SetupPanel from "./SetupPanel.svelte";

  /** `install`: the roster's id for this install. */
  type Props = { client: OverwatchClient<Methods, Snapshot>; snapshot: Snapshot; now: number; install: string; newServer: () => void };

  let { client, snapshot, now, install, newServer }: Props = $props();

  const provision = $derived(snapshot.can.provision);

  const underWay = $derived(underWayWords(snapshot));
</script>

{#if underWay.length > 0}
  <div class={wide}>
    <Panel title="Under way">
      {#each underWay as line (line)}<p class={hint}>{line}</p>{/each}
    </Panel>
  </div>
{/if}
{#if snapshot.state === "not_installed"}
  <div class={wide}>
    <Panel title="Not installed">
      <p class={hint}>This folder was set up for a new server, and the server isn't downloaded yet. Mosaic's own SteamCMD downloads it on the branch chosen; if a download fails or is cut short, the folder is left as it is and downloading again resumes it.</p>
      <div><Button variant="primary" disabled={!provision.allowed} title={provision.allowed ? undefined : codeWords(provision.reason ?? "denied")} onclick={() => void run(() => client.call("provision", {}), { ok: "Downloading the server" })}>Download the server</Button></div>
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
<!-- The original's shape: settings on the left (Essentials, then Network & RCON), the server on the
     right. -->
<div class={stack}>
  <SettingsForm {client} {snapshot} />
  <!-- Setup under the settings, at their width (user, 2026-12-24). -->
  <SetupPanel {client} {snapshot} {install} {newServer} />
</div>
<div class={stack}>
  <ServerPanel {client} {snapshot} {now} />
  <QuickActions {client} {snapshot} />
  {#if snapshot.metrics}<MetricsPanel metrics={snapshot.metrics} />{/if}
</div>
