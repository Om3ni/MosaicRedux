<!-- One row of a roll (`ui-spec.md` §7): its name and tags, a detail line, a hint line when a tag
     needs explaining, and its actions at the right. The row itself is never clickable, so a click
     on it never acts. A warning that bites marks its left edge. -->
<script lang="ts">
  import type { Snippet } from "svelte";

  import { hint, rollActions, rollBody, rollDetail, rollHead, rollLead, rollName, rollRow, rollRowBiting } from "../theme/base.css.ts";
  import Tag, { type TagItem } from "./Tag.svelte";

  type Props = {
    name: string;
    tags?: TagItem[];
    /** Times, files, ids: mono, faint. */
    detail?: string;
    hintText?: string;
    biting?: boolean;
    /** Before the body: a position, a handle. */
    lead?: Snippet;
    actions?: Snippet;
  };

  let { name, tags = [], detail, hintText, biting = false, lead, actions }: Props = $props();
</script>

<div class={[rollRow, biting && rollRowBiting]}>
  {#if lead}<div class={rollLead}>{@render lead()}</div>{/if}
  <div class={rollBody}>
    <div class={rollHead}>
      <span class={rollName}>{name}</span>
      {#each tags as item (item.text)}<Tag {item} />{/each}
    </div>
    {#if detail}<span class={rollDetail}>{detail}</span>{/if}
    {#if hintText}<span class={hint}>{hintText}</span>{/if}
  </div>
  {#if actions}<div class={rollActions}>{@render actions()}</div>{/if}
</div>
