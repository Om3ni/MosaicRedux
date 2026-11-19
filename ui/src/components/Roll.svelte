<!-- A roll: a list of entries, each with its own action (`ui-spec.md` §7). Each entry is drawn by
     the caller's `entry` snippet inside a `RollRow`; the roll draws the list, and a hint line when
     it's empty or still being read, never a blank panel. -->
<script lang="ts" generics="T">
  import type { Snippet } from "svelte";

  import { hint, roll } from "../theme/base.css.ts";

  type Props = {
    /** Undefined while it's being read. */
    items: T[] | undefined;
    key: (item: T) => string;
    entry: Snippet<[T]>;
    /** Said while it's being read. */
    reading: string;
    /** Said when there's nothing: what was looked for. */
    empty: string;
  };

  let { items, key, entry, reading, empty }: Props = $props();
</script>

{#if items === undefined}
  <p class={hint}>{reading}</p>
{:else if items.length === 0}
  <p class={hint}>{empty}</p>
{:else}
  <div class={roll}>
    {#each items as item (key(item))}{@render entry(item)}{/each}
  </div>
{/if}
