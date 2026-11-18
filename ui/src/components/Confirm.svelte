<!-- A confirmation for a control that can't be taken back, such as a force. It says exactly what
     will happen; the Overwatch still enforces the request whatever the window confirmed. Escape
     cancels; nothing outside the dialog confirms it. -->
<script lang="ts">
  import { dialog, dialogFoot, dialogHead, dialogText, dialogTitle, scrim } from "../theme/base.css.ts";
  import Button from "./Button.svelte";

  type Props = {
    open: boolean;
    title: string;
    text: string;
    confirm: string;
    /** `danger` for a control that ends something. */
    tone?: "danger" | "primary";
    onconfirm: () => void;
    oncancel: () => void;
  };

  let { open, title, text, confirm, tone = "danger", onconfirm, oncancel }: Props = $props();
  const id = $props.id();
</script>

<svelte:window onkeydown={(event) => open && event.key === "Escape" && oncancel()} />

{#if open}
  <div class={scrim}>
    <div class={dialog} role="alertdialog" aria-modal="true" aria-labelledby="{id}-title" aria-describedby="{id}-text">
      <div class={dialogHead}><h2 class={dialogTitle} id="{id}-title">{title}</h2></div>
      <p class={dialogText} id="{id}-text">{text}</p>
      <div class={dialogFoot}>
        <Button variant={tone} onclick={onconfirm}>{confirm}</Button>
        <Button onclick={oncancel}>Cancel</Button>
      </div>
    </div>
  </div>
{/if}
