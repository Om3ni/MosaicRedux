<!-- Named values in a two-column grid: what the Overwatch reports, shown as it reports it. -->
<script lang="ts" module>
  export type FactRow = { key: string; value: string; mono?: boolean };
</script>

<script lang="ts">
  import { fact, factKey, factValue, factValueMono, facts } from "../theme/base.css.ts";

  type Props = { rows: FactRow[] };

  let { rows }: Props = $props();
</script>

<dl class={facts}>
  {#each rows as row (row.key)}
    <div class={fact}>
      <dt class={factKey}>{row.key}</dt>
      <dd class={[factValue, row.mono && factValueMono]}>{row.value}</dd>
    </div>
  {/each}
</dl>
