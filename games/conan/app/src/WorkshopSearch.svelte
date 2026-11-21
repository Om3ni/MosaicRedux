<!-- The Workshop search on the Mods screen (`conan-mods.md`, amendments of 2026-11-20 and
     2026-11-21): the cards update as the person types, a moment after the last key; only the
     newest search's answer is shown. Each card has Add, and Go to mod, which opens its Workshop
     page in the person's own browser; a card can also be dragged onto the list. The search is the
     Overwatch's, through the user's own key, which never reaches this window. -->
<script lang="ts">
  import type { OverwatchClient } from "@mosaic/ui/client.ts";
  import Button from "@mosaic/ui/components/Button.svelte";
  import Icon from "@mosaic/ui/components/Icon.svelte";
  import Panel from "@mosaic/ui/components/Panel.svelte";
  import { bytes } from "@mosaic/ui/format.ts";
  import { run } from "@mosaic/ui/run.ts";
  import { buttonGroup, hint, searchGrid, searchPicture, searchPicturePlaceholder, searchTile, searchTitle, textInput } from "@mosaic/ui/theme/base.css.ts";

  import type { Methods } from "../../bindings/Methods";
  import type { Snapshot } from "../../bindings/Snapshot";
  import type { WorkshopPage } from "../../bindings/WorkshopPage";
  import { openWorkshopPage } from "./transport.ts";

  type Props = { client: OverwatchClient<Methods, Snapshot>; onadd: (link: string) => void; disabled: boolean };

  /** How long after the last key the search is made: a display clock, deciding nothing. */
  const PAUSE_MS = 350;

  let { client, onadd, disabled }: Props = $props();
  let text = $state("");
  let page = $state(1);
  let found = $state<WorkshopPage | undefined>();
  let searching = $state(false);
  /** Each search's number: an answer is shown only if it's the newest's. */
  let asked = 0;

  async function search(at: number) {
    const mine = ++asked;
    searching = true;
    const answer = await run(() => client.call("search_workshop", { text, page: at }));
    if (mine !== asked) return;
    searching = false;
    if (!answer) return;
    found = answer;
    page = at;
  }

  // Typing searches anew from page 1, once the keys pause.
  $effect(() => {
    void text;
    const waiting = setTimeout(() => void search(1), PAUSE_MS);
    return () => clearTimeout(waiting);
  });

  const pages = $derived(found ? Math.max(1, Math.ceil(found.total / found.per_page)) : 1);
  const link = (id: string) => `https://steamcommunity.com/sharedfiles/filedetails/?id=${id}`;
</script>

<Panel title="Search the Workshop" badge={found ? String(found.total) : undefined}>
  {#snippet aside()}{#if searching}<span class={hint}>searching…</span>{/if}{/snippet}
  <input class={textInput} aria-label="Search the Workshop" placeholder="A mod's name, id or Workshop link; empty for the most popular" bind:value={text} />
  {#if found}
    {#if found.items.length === 0}
      <p class={hint}>Nothing on the Workshop matches.</p>
    {:else}
      <div class={searchGrid}>
        {#each found.items as item (item.id)}
          <div
            class={searchTile}
            role="listitem"
            draggable={!disabled}
            title="Drag onto the mod list, or press Add"
            ondragstart={(event) => event.dataTransfer?.setData("text/uri-list", link(item.id))}
          >
            {#if item.picture}
              <img class={searchPicture} src={item.picture} alt="" width="150" height="150" draggable="false" />
            {:else}
              <span class={searchPicturePlaceholder} aria-hidden="true"><Icon name="mods" /></span>
            {/if}
            <span class={searchTitle}>{item.title ?? `Workshop item ${item.id}`}</span>
            <span class={hint}>{item.size === null ? "size not given" : bytes(item.size)}</span>
            <div class={buttonGroup}>
              <Button size="sm" variant="primary" {disabled} onclick={() => onadd(link(item.id))}>Add</Button>
              <Button size="sm" onclick={() => void run(() => openWorkshopPage(item.id))}>Go to mod</Button>
            </div>
          </div>
        {/each}
      </div>
      <div class={buttonGroup}>
        <Button size="sm" disabled={searching || page <= 1} onclick={() => void search(page - 1)}>Previous</Button>
        <span class={hint}>Page {page} of {pages}</span>
        <Button size="sm" disabled={searching || page >= pages} onclick={() => void search(page + 1)}>Next</Button>
      </div>
    {/if}
  {/if}
  <p class={hint}>Legacy and Enhanced mods come mixed; their names usually say which.</p>
</Panel>
