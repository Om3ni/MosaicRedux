<!-- The stall question (`conan-lifecycle.md`, amendment of 2026-11-21, item 4): shown while the
     Overwatch says to ask (`stall.ask`); when to ask is its decision, never this window's. "Not
     now" is this window's own, for this stall only: a new stall asks again. -->
<script lang="ts">
  import Button from "@mosaic/ui/components/Button.svelte";
  import Icon from "@mosaic/ui/components/Icon.svelte";
  import { localTime } from "@mosaic/ui/format.ts";
  import { banner, bannerIcon, bannerText, buttonGroup } from "@mosaic/ui/theme/base.css.ts";

  import type { StallFacts } from "../../bindings/StallFacts";

  type Props = { stall: StallFacts | null; onscuttle: () => void };

  let { stall, onscuttle }: Props = $props();
  /** The stall answered "Not now", by when it began. */
  let notNow = $state<string | undefined>();

  const words = $derived.by(() => {
    if (!stall) return "";
    const since = `The server has had no CPU or disk activity since ${localTime(stall.since)}`;
    if (stall.ask_after_minutes === null) return `${since}. Its settings can't be read${stall.problem ? ` (${stall.problem})` : ""}, so Mosaic is asking now. Scuttle it?`;
    return `${since}, ${stall.ask_after_minutes} minutes or more. Scuttle it?`;
  });
</script>

{#if stall?.ask && notNow !== stall.since}
  <div class={banner} role="alert">
    <Icon name="hazard" class={bannerIcon} />
    <span class={bannerText}>{words}</span>
    <div class={buttonGroup}>
      <Button size="sm" variant="danger" onclick={onscuttle}>Scuttle…</Button>
      <Button size="sm" onclick={() => (notNow = stall.since)}>Not now</Button>
    </div>
  </div>
{/if}
