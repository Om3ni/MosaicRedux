<!-- One of several, chosen from a menu: which install a window shows. Choosing changes only what's
     shown; every install's Overwatch carries on whatever the window shows. -->
<script lang="ts" module>
  export type PickerItem = { id: string; name: string; detail: string };
</script>

<script lang="ts">
  import {
    menu,
    menuAdd,
    menuCheck,
    menuDetail,
    menuItem,
    menuItemInfo,
    menuName,
    picker,
    pickerCaret,
    pickerDetail,
    pickerInfo,
    pickerName,
    pickerWrap,
  } from "../theme/base.css.ts";

  type Props = {
    items: PickerItem[];
    selected: string | undefined;
    /** Shown when nothing is chosen yet. */
    empty: string;
    onselect: (id: string) => void;
    /** A last menu entry that adds one, when the window offers that. */
    add?: { label: string; onadd: () => void };
  };

  let { items, selected, empty, onselect, add }: Props = $props();
  let open = $state(false);
  let wrap: HTMLElement | undefined = $state();

  const chosen = $derived(items.find((item) => item.id === selected));

  function choose(id: string) {
    open = false;
    onselect(id);
  }

  function away(event: MouseEvent) {
    if (open && wrap && event.target instanceof Node && !wrap.contains(event.target)) open = false;
  }
</script>

<svelte:window onclick={away} onkeydown={(event) => event.key === "Escape" && (open = false)} />

<div class={pickerWrap} bind:this={wrap}>
  <button type="button" class={picker} aria-haspopup="menu" aria-expanded={open} onclick={() => (open = !open)}>
    <span class={pickerInfo}>
      <span class={pickerName}>{chosen?.name ?? empty}</span>
      {#if chosen}<span class={pickerDetail} title={chosen.detail}>{chosen.detail}</span>{/if}
    </span>
    <svg class={pickerCaret} viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" aria-hidden="true">
      <path d="M4 6l4 4 4-4" />
    </svg>
  </button>
  {#if open}
    <div class={menu} role="menu">
      {#each items as item (item.id)}
        <button type="button" class={menuItem} role="menuitemradio" aria-checked={item.id === selected} onclick={() => choose(item.id)}>
          <span class={menuItemInfo}>
            <span class={menuName}>{item.name}</span>
            <span class={menuDetail}>{item.detail}</span>
          </span>
          {#if item.id === selected}
            <svg class={menuCheck} viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true">
              <path d="M3 8.5l3.2 3L13 5" />
            </svg>
          {/if}
        </button>
      {/each}
      {#if add}
        <button type="button" class={[menuItem, menuAdd]} role="menuitem" onclick={() => { open = false; add.onadd(); }}>
          <span class={menuName}>{add.label}</span>
        </button>
      {/if}
    </div>
  {/if}
</div>
