<!-- The restore offer a scuttle leaves open (`conan-lifecycle.md`, amendments of 2026-11-18,
     Scuttle, item 4; `ui-spec.md` §7 and §9): every world from before it, with its time, newest
     first, none chosen. Shown while the Overwatch says the offer is open; the list is read from
     the Overwatch when shown, never kept. A restore is the Overwatch's mount, behind its own
     confirm, greyed only by `can.mount`; Dismiss by `can.dismiss_restore`. The Overwatch enforces
     both whatever this window shows. -->
<script lang="ts">
  import type { OverwatchClient } from "@mosaic/ui/client.ts";
  import Button from "@mosaic/ui/components/Button.svelte";
  import Confirm from "@mosaic/ui/components/Confirm.svelte";
  import Panel from "@mosaic/ui/components/Panel.svelte";
  import Roll from "@mosaic/ui/components/Roll.svelte";
  import RollRow from "@mosaic/ui/components/RollRow.svelte";
  import { codeWords, localTime } from "@mosaic/ui/format.ts";
  import { run } from "@mosaic/ui/run.ts";
  import { buttonGroup, hint } from "@mosaic/ui/theme/base.css.ts";

  import type { Methods } from "../../bindings/Methods";
  import type { Permission } from "../../bindings/Permission";
  import type { Snapshot } from "../../bindings/Snapshot";
  import { type RestorePoint, restorePoints } from "./restore.ts";

  type Props = { client: OverwatchClient<Methods, Snapshot>; snapshot: Snapshot };

  let { client, snapshot }: Props = $props();
  let points = $state<RestorePoint[] | undefined>();
  let unread = $state(false);
  let chosen = $state<RestorePoint | undefined>();

  const why = (permission: Permission) => (permission.allowed ? undefined : codeWords(permission.reason ?? "denied"));

  async function read() {
    const slots = await run(() => client.call("slots", {}));
    unread = slots === undefined;
    points = slots ? restorePoints(slots) : [];
  }

  async function restore() {
    const target = chosen;
    chosen = undefined;
    if (!target) return;
    await run(() => client.call("mount", target.params), { ok: `Restored: ${target.name} is in place` });
    await read();
  }

  async function dismiss() {
    await run(() => client.call("dismiss_restore", {}), { ok: "The restore offer is dismissed" });
  }

  const confirmText = $derived.by(() => {
    if (!chosen) return "";
    const warned = chosen.warnings.length > 0 ? ` Mind that ${chosen.warnings.join(", and ")}.` : "";
    return `${chosen.name}, written ${localTime(chosen.written)}, goes in as the world.${warned} The scuttled world is moved into a slot first and kept there, even if it fails its own check. The source is checked before it goes in: a passing check means the file is sound, not that it holds the world you want.`;
  });

  void read();
</script>

<Panel title="Restore a world from before the scuttle" flush>
  {#snippet aside()}
    <div class={buttonGroup}>
      <Button size="sm" onclick={() => void read()}>Read again</Button>
      <Button size="sm" disabled={!snapshot.can.dismiss_restore.allowed} title={why(snapshot.can.dismiss_restore)} onclick={() => void dismiss()}>Dismiss</Button>
    </div>
  {/snippet}
  <p class={hint} style:padding="12px 14px 4px">
    The scuttle stopped further saving. What the server had already written stays in this world. If a clean world from before the trouble exists, one of these may be it; Mosaic doesn't know which.
  </p>
  {#if unread}
    <p class={hint} style:padding="0 14px 12px">The list of worlds couldn't be read; Read again tries once more.</p>
  {:else}
    <Roll items={points} key={(each) => each.key} reading="Reading the worlds…" empty="No world from before the scuttle was found: no backup of Conan's, no archived copy, no slot.">
      {#snippet entry(each)}
        <RollRow name={each.name} tags={each.tags} detail={localTime(each.written)} biting={each.biting}>
          {#snippet actions()}
            <Button size="sm" variant="primary" disabled={!snapshot.can.mount.allowed} title={why(snapshot.can.mount)} onclick={() => (chosen = each)}>Restore</Button>
          {/snippet}
        </RollRow>
      {/snippet}
    </Roll>
  {/if}
</Panel>

<Confirm open={chosen !== undefined} title="Restore this world?" text={confirmText} confirm="Restore it" tone="primary" onconfirm={() => void restore()} oncancel={() => (chosen = undefined)} />
