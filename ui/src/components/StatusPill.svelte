<!-- The status pill: a state in words, coloured by its tone. Which tone a state takes is the app's
     to say, since the states are its game's; the pill only draws it. -->
<script lang="ts">
  import { pill, pillDot, pillDotPulse, pillDotTone, pillLabel, pillMeta, pillPending, pillTone } from "../theme/base.css.ts";
  import type { Tone } from "../theme/tones.ts";

  type Props = {
    tone: Tone;
    label: string;
    /** A word or two after the state: its reason, or how long it has held. */
    meta?: string;
    /** Said on hover: more about the state than its word. */
    title?: string;
    /** The dot pulses: something is happening now. */
    pulsing?: boolean;
    /** Changes waiting, as the Overwatch counts them, and what they wait for, on hover
     * (`ui-spec.md` §4, U2 and U3). Drawn only when there are some. */
    pending?: { count: number; title: string };
  };

  let { tone, label, meta, title, pulsing = false, pending }: Props = $props();
</script>

<span class={[pill, pillTone[tone]]} role="status" {title}>
  <span class={[pillDot, pillDotTone[tone], pulsing && pillDotPulse[tone]]}></span>
  <span class={pillLabel}>{label}</span>
  {#if meta}<span class={pillMeta}>{meta}</span>{/if}
  {#if pending && pending.count > 0}<span class={pillPending} title={pending.title}>· {pending.count} pending</span>{/if}
</span>
