<!-- Named values in cells, two to a row, with hairlines between (PZ's `.infogrid`): what the
     Overwatch reports about a server, shown as it reports it. -->
<script lang="ts">
  import type { Snippet } from "svelte";

  import { infoGrid } from "../theme/base.css.ts";

  type Props = { children: Snippet };

  let { children }: Props = $props();
</script>

<div class={infoGrid}>{@render children()}</div>
