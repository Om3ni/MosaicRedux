<!-- A tag after a row's name (`ui-spec.md` §7): a fact or a warning in its tone, with ✓ or ⚠ when it
     has one. Its words are the Overwatch's code in words; which tone a code takes is the app's. -->
<script lang="ts" module>
  export type TagTone = "ok" | "info" | "warn" | "danger" | "kind";
  export type TagItem = { text: string; tone: TagTone; mark?: "✓" | "⚠"; title?: string };
</script>

<script lang="ts">
  import { tag, tagTone } from "../theme/base.css.ts";

  type Props = { item: TagItem };

  let { item }: Props = $props();
</script>

<span class={[tag, tagTone[item.tone]]} title={item.title}>{#if item.mark}{item.mark}{/if}{item.text}</span>
