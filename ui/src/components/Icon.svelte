<!-- A line icon, 24-unit, 1.9 stroke, drawn after the frozen PZ app's rail (`ui-spec.md`,
     amendment of 2026-11-19, item 6). Inline SVG, so no icon library is needed. Its colour is the
     text's around it. -->
<script lang="ts" module>
  export type IconName = "home" | "mods" | "saves" | "logs" | "rcon" | "settings" | "deploy" | "start" | "stop" | "restart" | "copy" | "show" | "hide" | "remove" | "grip" | "add" | "update" | "hazard" | "clock" | "network" | "search" | "chevron" | "folder";
</script>

<script lang="ts">
  type Props = { name: IconName; class?: string };

  let { name, class: className }: Props = $props();
</script>

<svg class={className} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" width="16" height="16">
  {#if name === "home"}
    <path d="M3 9.5 12 3l9 6.5V20a1 1 0 0 1-1 1h-5v-6h-6v6H4a1 1 0 0 1-1-1z" />
  {:else if name === "mods"}
    <path d="M3 7l9-4 9 4-9 4z" /><path d="M3 12l9 4 9-4" /><path d="M3 17l9 4 9-4" />
  {:else if name === "saves"}
    <ellipse cx="12" cy="5" rx="8" ry="3" /><path d="M4 5v6c0 1.7 3.6 3 8 3s8-1.3 8-3V5" /><path d="M4 11v6c0 1.7 3.6 3 8 3s8-1.3 8-3v-6" />
  {:else if name === "logs"}
    <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z" /><path d="M14 2v6h6" /><path d="M8 13h8" /><path d="M8 17h6" />
  {:else if name === "rcon"}
    <rect x="3" y="4" width="18" height="16" rx="2" /><path d="m7 9 3 3-3 3" /><path d="M13 15h4" />
  {:else if name === "settings"}
    <path d="M20 7h-7" /><path d="M6 7H4" /><circle cx="9" cy="7" r="2" /><path d="M20 17h-3" /><path d="M10 17H4" /><circle cx="14" cy="17" r="2" />
  {:else if name === "chevron"}
    <path d="m9 18 6-6-6-6" />
  {:else if name === "folder"}
    <path d="M3 7h6l2 2h10v9a2 2 0 0 1-2 2H3z" />
  {:else if name === "search"}
    <circle cx="11" cy="11" r="7" /><path d="m21 21-4-4" />
  {:else if name === "deploy"}
    <path d="M12 3v12" /><path d="m7 8 5-5 5 5" /><path d="M5 21h14" />
  {:else if name === "start"}
    <path d="M7 5v14l11-7z" />
  {:else if name === "stop"}
    <rect x="6" y="6" width="12" height="12" rx="1.5" />
  {:else if name === "copy"}
    <rect x="9" y="9" width="11" height="11" rx="2" /><path d="M5 15V5a2 2 0 0 1 2-2h10" />
  {:else if name === "show"}
    <path d="M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12z" /><circle cx="12" cy="12" r="3" />
  {:else if name === "hide"}
    <path d="M3 3l18 18" /><path d="M10.6 5.1A10.6 10.6 0 0 1 12 5c6.5 0 10 7 10 7a17.7 17.7 0 0 1-3.1 4.1" /><path d="M6.6 6.6A17.6 17.6 0 0 0 2 12s3.5 7 10 7a10.4 10.4 0 0 0 5.4-1.6" /><path d="M9.9 9.9a3 3 0 0 0 4.2 4.2" />
  {:else if name === "remove"}
    <path d="M6 6l12 12" /><path d="M18 6 6 18" />
  {:else if name === "grip"}
    <circle cx="9" cy="6" r="1" /><circle cx="15" cy="6" r="1" /><circle cx="9" cy="12" r="1" /><circle cx="15" cy="12" r="1" /><circle cx="9" cy="18" r="1" /><circle cx="15" cy="18" r="1" />
  {:else if name === "hazard"}
    <path d="M12 3.5 2.5 20h19z" /><path d="M12 10v4.5" /><path d="M12 17.5v.01" />
  {:else if name === "update"}
    <path d="M12 4v11" /><path d="m7 10 5 5 5-5" /><path d="M5 20h14" />
  {:else if name === "add"}
    <path d="M12 5v14" /><path d="M5 12h14" />
  {:else if name === "restart"}
    <path d="M21 12a9 9 0 1 1-2.64-6.36" /><path d="M21 3v6h-6" />
  {:else if name === "clock"}
    <circle cx="12" cy="12" r="9" /><path d="M12 7v5l3 2" />
  {:else if name === "network"}
    <rect x="5" y="8" width="14" height="8" rx="2" /><path d="M9 16v3a2 2 0 0 0 2 2h2a2 2 0 0 0 2-2v-3M7 8V5a1 1 0 0 1 1-1h8a1 1 0 0 1 1 1v3" />
  {/if}
</svg>
