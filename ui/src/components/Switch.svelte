<!-- A switch: an on/off setting drawn as the original app's track and thumb (`.switch` at
     `pz-frozen`). It is a checkbox underneath, so the keyboard and a label work as for one. -->
<script lang="ts">
  import { switchBox, switchDanger, switchInput, switchThumb, switchTrack } from "../theme/base.css.ts";

  /** `danger`: a setting that makes something destructive go further, drawn in the danger tone. */
  type Props = { checked: boolean; disabled?: boolean; label: string; title?: string; tone?: "danger" };

  let { checked = $bindable(), disabled = false, label, title, tone }: Props = $props();
</script>

<label class={[switchBox, tone === "danger" && switchDanger]} {title}>
  <input class={switchInput} type="checkbox" aria-label={label} {disabled} bind:checked />
  <span class={switchTrack}><span class={switchThumb}></span></span>
</label>
