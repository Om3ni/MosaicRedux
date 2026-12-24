<!-- A panel: the shared look's rounded card, with a head and, when it has one, a foot. A
     collapsible one (`ui-spec.md`: a chevron before the title, for what is read rarely) opens and
     closes from its whole head; whether it's open is the window's own memory. -->
<script lang="ts">
  import type { Snippet } from "svelte";

  import { badge as badgeStyle, panel, panelBody, panelChevron, panelChevronOpen, panelFoot, panelHead, panelHeadToggle, panelIcon, panelTitle, panelTitleLink, spacer } from "../theme/base.css.ts";
  import Icon, { type IconName } from "./Icon.svelte";

  type Props = {
    title: string;
    /** An icon before the title, in the accent. */
    icon?: IconName;
    /** Makes the title a button that opens something, with this said on hover. */
    opentitle?: { title: string; onopen: () => void };
    /** A short mono label beside the title. */
    badge?: string;
    /** The head's right-hand side. */
    aside?: Snippet;
    children: Snippet;
    foot?: Snippet;
    /** The body without its padding, for content that draws its own edges (`InfoGrid`). */
    flush?: boolean;
    /** Draws a chevron and lets the head open and close the panel. */
    collapsible?: boolean;
    open?: boolean;
    /** A mono line at the head's right while closed: what's inside, in brief. */
    closedNote?: string;
  };

  let { title, icon, opentitle, badge, aside, children, foot, flush = false, collapsible = false, open = $bindable(true), closedNote }: Props = $props();
</script>

<section class={panel}>
  {#if collapsible}
    <button type="button" class={[panelHead, panelHeadToggle]} aria-expanded={open} onclick={() => (open = !open)}>
      <Icon name="chevron" class={open ? panelChevronOpen : panelChevron} />
      <h2 class={panelTitle}>{#if icon}<Icon name={icon} class={panelIcon} />{/if}{title}</h2>
      <span class={spacer}></span>
      {#if !open && closedNote}<span class={badgeStyle}>{closedNote}</span>{/if}
    </button>
  {:else}
  <header class={panelHead}>
    {#if opentitle}
      <h2 class={panelTitle}><button type="button" class={panelTitleLink} title={opentitle.title} onclick={opentitle.onopen}>{title}</button></h2>
    {:else}
      <h2 class={panelTitle}>{#if icon}<Icon name={icon} class={panelIcon} />{/if}{title}</h2>
    {/if}
    {#if badge}<span class={badgeStyle}>{badge}</span>{/if}
    <span class={spacer}></span>
    {#if aside}{@render aside()}{/if}
  </header>
  {/if}
  {#if collapsible && !open}
    <!-- Closed: the head alone. -->
  {:else if flush}
    {@render children()}
  {:else}
    <div class={panelBody}>{@render children()}</div>
  {/if}
  {#if foot}<footer class={panelFoot}>{@render foot()}</footer>{/if}
</section>
