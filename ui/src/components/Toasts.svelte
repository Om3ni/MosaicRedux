<!-- The window's toasts (`toasts.ts`), newest last. -->
<script lang="ts">
  import { toast, toastClose, toastIcon, toastIconTone, toastText, toastTone, toasts as stack } from "../theme/base.css.ts";
  import { toasts, type Toasts } from "../toasts.ts";

  type Props = { shown?: Toasts };

  let { shown = toasts }: Props = $props();
</script>

<div class={stack} aria-live="polite">
  {#each $shown as said (said.id)}
    <div class={[toast, toastTone[said.tone]]} role={said.tone === "danger" ? "alert" : "status"}>
      <svg class={[toastIcon, toastIconTone[said.tone]]} viewBox="0 0 18 18" fill="none" stroke="currentColor" stroke-width="1.7" aria-hidden="true">
        {#if said.tone === "ok"}
          <path d="M4 9.5l3.2 3L14 6" />
        {:else if said.tone === "info"}
          <circle cx="9" cy="9" r="7" /><path d="M9 8v4.5M9 5.5v.2" />
        {:else if said.tone === "warn"}
          <path d="M9 2.5l7 12.5H2z" /><path d="M9 7.5v3.5M9 13v.2" />
        {:else}
          <circle cx="9" cy="9" r="7" /><path d="M6.5 6.5l5 5M11.5 6.5l-5 5" />
        {/if}
      </svg>
      <span class={toastText}>{said.text}</span>
      <button type="button" class={toastClose} aria-label="Dismiss" onclick={() => shown.dismiss(said.id)}>✕</button>
    </div>
  {/each}
</div>
