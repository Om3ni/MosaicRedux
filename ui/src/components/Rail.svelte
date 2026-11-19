<!-- The rail: one entry per screen, icon over label, the current one tinted with a bar at its left
     (`ui-spec.md` §1.1, U1). An entry not built yet is greyed with its reason on hover and can't be
     chosen (amendment of 2026-11-19, item 2). Which screen is shown is the window's own memory;
     the rail only draws it. -->
<script lang="ts" module>
  import type { IconName } from "./Icon.svelte";

  export type RailEntry = {
    id: string;
    label: string;
    icon: IconName;
    /** Why it can't be chosen now, in words; absent when it can. */
    unavailable?: string;
    /** A count at its top right: the changes waiting on that screen, as the Overwatch counts them. */
    badge?: number;
  };
</script>

<script lang="ts">
  import { rail, railBadge, railIcon, railItem, railItemCurrent, railLabel, spacer } from "../theme/base.css.ts";
  import Icon from "./Icon.svelte";

  type Props = { entries: RailEntry[]; current: string; onselect: (id: string) => void };

  let { entries, current, onselect }: Props = $props();
</script>

<nav class={rail} aria-label="Screens">
  {#each entries as entry (entry.id)}
    <button
      type="button"
      class={[railItem, entry.id === current && railItemCurrent]}
      disabled={entry.unavailable !== undefined}
      title={entry.unavailable}
      aria-current={entry.id === current ? "page" : undefined}
      onclick={() => onselect(entry.id)}
    >
      <Icon name={entry.icon} class={railIcon} />
      <span class={railLabel}>{entry.label}</span>
      {#if entry.badge}<span class={railBadge}>{entry.badge}</span>{/if}
    </button>
  {/each}
  <span class={spacer}></span>
</nav>
