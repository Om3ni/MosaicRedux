<!-- The rail: one entry per screen, icon over label, the current one tinted with a bar at its left
     (`ui-spec.md` §1.1, U1). An entry not built yet is greyed with its reason on hover and can't be
     chosen (amendment of 2026-11-19, item 2). Which screen is shown is the window's own memory;
     the rail only draws it. Below the screens, locked to its foot, the actions that end something
     (`ui-spec.md`, amendment of 2026-11-21): drawn in `danger`, unlike a screen, and never chosen
     as one. -->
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
    /** A decision waiting on that screen, in words: the entry blinks until it's made. */
    alert?: string;
  };

  /** An action at the rail's foot: it does something; it's never a screen. */
  export type RailAction = {
    id: string;
    label: string;
    icon: IconName;
    /** Why it can't be done now, in words; absent when it can. */
    unavailable?: string;
    /** What it does, on hover when it can be done. */
    title: string;
    onclick: () => void;
  };
</script>

<script lang="ts">
  import { rail, railAction, railBadge, railIcon, railItem, railItemAlert, railItemCurrent, railLabel, spacer } from "../theme/base.css.ts";
  import Icon from "./Icon.svelte";

  type Props = { entries: RailEntry[]; current: string; onselect: (id: string) => void; actions?: RailAction[] };

  let { entries, current, onselect, actions = [] }: Props = $props();
</script>

<nav class={rail} aria-label="Screens">
  {#each entries as entry (entry.id)}
    <button
      type="button"
      class={[railItem, entry.id === current && railItemCurrent, entry.alert !== undefined && railItemAlert]}
      disabled={entry.unavailable !== undefined}
      title={entry.unavailable ?? entry.alert}
      aria-current={entry.id === current ? "page" : undefined}
      onclick={() => onselect(entry.id)}
    >
      <Icon name={entry.icon} class={railIcon} />
      <span class={railLabel}>{entry.label}</span>
      {#if entry.badge}<span class={railBadge}>{entry.badge}</span>{/if}
    </button>
  {/each}
  <span class={spacer}></span>
  {#each actions as action (action.id)}
    <button type="button" class={[railItem, railAction]} disabled={action.unavailable !== undefined} title={action.unavailable ?? action.title} onclick={action.onclick}>
      <Icon name={action.icon} class={railIcon} />
      <span class={railLabel}>{action.label}</span>
    </button>
  {/each}
</nav>
