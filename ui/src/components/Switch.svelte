<!-- A switch: an on/off setting drawn as the original app's track and thumb (`.switch` at
     `pz-frozen`). It is a checkbox underneath, so the keyboard and a label work as for one. -->
<script lang="ts">
  import { switchBox, switchInput, switchThumb, switchTrack } from "../theme/base.css.ts";

  type Props = { checked: boolean; disabled?: boolean; label: string; title?: string };

  let { checked = $bindable(), disabled = false, label, title }: Props = $props();
</script>

<label class={switchBox} {title}>
  <input class={switchInput} type="checkbox" aria-label={label} {disabled} bind:checked />
  <span class={switchTrack}><span class={switchThumb}></span></span>
</label>
