<!-- A small square icon button beside a value (PZ's `.copybtn`): copy, unhide. Its label is for
     the hover and for screen readers, since the icon has no words. -->
<script lang="ts">
  import { iconButton, iconButtonGlyph } from "../theme/base.css.ts";
  import Icon, { type IconName } from "./Icon.svelte";

  type Props = { icon: IconName; label: string; disabled?: boolean; onclick: () => void };

  let { icon, label, disabled = false, onclick }: Props = $props();
</script>

<button type="button" class={iconButton} title={label} aria-label={label} {disabled} {onclick}><Icon name={icon} class={iconButtonGlyph} /></button>
