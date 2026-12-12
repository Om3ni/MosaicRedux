<!-- Where one setting stands beyond its value: its file can't be read, an edit of it is queued for the
     next stop, or the server changed it in-game after it was queued and the stop asks which to keep
     (`conan-config.md` §3). Shown under the setting on Home and on the Settings screen alike. Whether
     "Keep mine" can be written now is the Overwatch's (`applies`); the window only greys by it. -->
<script lang="ts">
  import type { OverwatchClient } from "@mosaic/ui/client.ts";
  import Button from "@mosaic/ui/components/Button.svelte";
  import { localTime } from "@mosaic/ui/format.ts";
  import { run } from "@mosaic/ui/run.ts";
  import { buttonGroup, formNoteWarn } from "@mosaic/ui/theme/base.css.ts";

  import type { EditApplies } from "../../bindings/EditApplies";
  import type { Methods } from "../../bindings/Methods";
  import type { SettingFacts } from "../../bindings/SettingFacts";
  import type { SettingKeep } from "../../bindings/SettingKeep";
  import type { Snapshot } from "../../bindings/Snapshot";

  type Props = { client: OverwatchClient<Methods, Snapshot>; facts: SettingFacts | undefined; applies: EditApplies; settled?: () => void };

  let { client, facts, applies, settled }: Props = $props();

  /** What the queued edit does, in words: a value, or a key the raw view takes out. */
  const yours = $derived(facts?.conflict?.removal || facts?.pending?.removal ? "take it out" : undefined);

  async function keep(which: SettingKeep) {
    if (!facts) return;
    const setting = facts.setting;
    const done = await run(() => client.call("resolve_setting", { setting, keep: which }), { ok: which === "yours" ? "Yours is written" : "The file's is kept" });
    if (done) settled?.();
  }
</script>

{#if facts?.problem}<span class={formNoteWarn}>⚠ {facts.problem}</span>{/if}
{#if facts?.conflict}
  <span class={formNoteWarn}>
    ⚠ Changed in the file since yours was queued{yours
      ? `: the file has "${facts.conflict.file ?? ""}", yours takes it out`
      : facts.conflict.file !== null || facts.conflict.yours !== null
        ? `: the file has "${facts.conflict.file ?? ""}", yours is "${facts.conflict.yours ?? ""}"`
        : ""}.
  </span>
  <div class={buttonGroup}>
    <Button size="sm" disabled={applies !== "now"} title={applies === "now" ? undefined : "Written only while the server is stopped"} onclick={() => void keep("yours")}>Keep mine</Button>
    <Button size="sm" onclick={() => void keep("file")}>Keep the file's</Button>
  </div>
{:else if facts?.pending}
  <span class={formNoteWarn}>
    Queued{yours ? `: ${yours}` : facts.pending.value !== null ? `: "${facts.pending.value}"` : ""}, since {localTime(facts.pending.queued_at)}; applies at the next stop.
    <Button size="sm" onclick={() => void keep("file")}>Drop it</Button>
  </span>
{/if}
