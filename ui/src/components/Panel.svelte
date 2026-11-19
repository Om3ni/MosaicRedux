<!-- A panel: the shared look's rounded card, with a head and, when it has one, a foot. -->
<script lang="ts">
  import type { Snippet } from "svelte";

  import { badge as badgeStyle, panel, panelBody, panelFoot, panelHead, panelTitle, spacer } from "../theme/base.css.ts";

  type Props = {
    title: string;
    /** A short mono label beside the title. */
    badge?: string;
    /** The head's right-hand side. */
    aside?: Snippet;
    children: Snippet;
    foot?: Snippet;
    /** The body without its padding, for content that draws its own edges (`InfoGrid`). */
    flush?: boolean;
  };

  let { title, badge, aside, children, foot, flush = false }: Props = $props();
</script>

<section class={panel}>
  <header class={panelHead}>
    <h2 class={panelTitle}>{title}</h2>
    {#if badge}<span class={badgeStyle}>{badge}</span>{/if}
    <span class={spacer}></span>
    {#if aside}{@render aside()}{/if}
  </header>
  {#if flush}
    {@render children()}
  {:else}
    <div class={panelBody}>{@render children()}</div>
  {/if}
  {#if foot}<footer class={panelFoot}>{@render foot()}</footer>{/if}
</section>
