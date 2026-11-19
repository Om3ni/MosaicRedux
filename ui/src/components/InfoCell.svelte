<!-- One cell of an info grid (PZ's `.infogrid .cell`): a key above its value, the value's own
     controls (copy, unhide) after it. -->
<script lang="ts">
  import type { Snippet } from "svelte";

  import { infoCell, infoKey, infoValue, infoValueMono } from "../theme/base.css.ts";

  type Props = { key: string; mono?: boolean; children: Snippet };

  let { key, mono = false, children }: Props = $props();
</script>

<div class={infoCell}>
  <div class={infoKey}>{key}</div>
  <div class={[infoValue, mono && infoValueMono]}>{@render children()}</div>
</div>
