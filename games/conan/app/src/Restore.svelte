<!-- The restore offer a scuttle leaves open (`conan-lifecycle.md`, amendments of 2026-11-18,
     Scuttle, item 4): every world from before it, with its time, newest first, none chosen. Shown
     while the Overwatch says the offer is open; the list is read from the Overwatch when shown,
     never kept. A restore is the Overwatch's mount, behind its own confirm; Dismiss closes the
     offer. The Overwatch enforces both whatever this window shows. -->
<script lang="ts">
  import type { OverwatchClient } from "@mosaic/ui/client.ts";
  import Button from "@mosaic/ui/components/Button.svelte";
  import Confirm from "@mosaic/ui/components/Confirm.svelte";
  import Panel from "@mosaic/ui/components/Panel.svelte";
  import { codeWords } from "@mosaic/ui/format.ts";
  import { run } from "@mosaic/ui/run.ts";
  import { buttonGroup, fact, factKey, factValue, factValueMono, facts, hint } from "@mosaic/ui/theme/base.css.ts";

  import type { Methods } from "../../bindings/Methods";
  import type { Snapshot } from "../../bindings/Snapshot";
  import { type RestorePoint, restorePoints } from "./restore.ts";

  type Props = { client: OverwatchClient<Methods, Snapshot>; snapshot: Snapshot };

  let { client, snapshot }: Props = $props();
  let points = $state<RestorePoint[] | undefined>();
  let chosen = $state<RestorePoint | undefined>();

  async function read() {
    const slots = await run(() => client.call("slots", {}));
    points = slots ? restorePoints(slots) : undefined;
  }

  async function restore() {
    const point = chosen;
    chosen = undefined;
    if (!point) return;
    await run(() => client.call("mount", point.params), { ok: `Restored: ${point.label} is in place` });
    await read();
  }

  async function dismiss() {
    await run(() => client.call("dismiss_restore", {}), { ok: "The restore offer is dismissed" });
  }

  const why = $derived(snapshot.can.dismiss_restore.allowed ? undefined : codeWords(snapshot.can.dismiss_restore.reason ?? "denied"));
  const confirmText = $derived(
    chosen
      ? `${chosen.label}, written ${chosen.written}, goes in as the world. The scuttled world is moved into a slot first and kept there, even if it fails its own check. The source is checked before it goes in: a passing check means the file is sound, not that it holds the world you want.`
      : "",
  );

  void read();
</script>

<Panel title="Restore a world from before the scuttle">
  {#snippet aside()}
    <div class={buttonGroup}>
      <Button size="sm" onclick={() => void read()}>Read again</Button>
      <Button size="sm" disabled={!snapshot.can.dismiss_restore.allowed} title={why} onclick={() => void dismiss()}>Dismiss</Button>
    </div>
  {/snippet}
  <p class={hint}>The scuttle stopped further saving. What the server had already written stays in this world. If a clean world from before the trouble exists, one of these may be it; Mosaic doesn't know which.</p>
  {#if points === undefined}
    <p class={hint}>Reading the worlds…</p>
  {:else if points.length === 0}
    <p class={hint}>No world from before the scuttle was found: no backup of Conan's, no archived copy, no slot.</p>
  {:else}
    <dl class={facts}>
      {#each points as point (point.key)}
        <div class={fact}>
          <dt class={factKey}>{point.group}</dt>
          <dd class={[factValue, factValueMono]}>
            {point.written} · {point.label}
            <Button size="sm" variant="primary" onclick={() => (chosen = point)}>Restore</Button>
          </dd>
        </div>
      {/each}
    </dl>
  {/if}
</Panel>

<Confirm open={chosen !== undefined} title="Restore this world?" text={confirmText} confirm="Restore it" tone="primary" onconfirm={() => void restore()} oncancel={() => (chosen = undefined)} />
