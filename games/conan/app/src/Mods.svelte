<!-- The Mods screen, step A4.1 (`conan-mods.md`, A4.1's contract; `conan-dev-workflow.md`, decisions
     3, 12, 13, 23 and 31): the mod list as `modlist.txt` holds it, or as the edit queued for the next
     stop will write it. Ordered by dragging a row, or by typing its position and pressing Enter; a
     `.pak` added by path; a row removed. Every change is sent as the whole list with the base it was
     made from; the Overwatch checks it, and writes it now or queues it, as it says. Pictures and the
     Workshop come with A4.3. -->
<script lang="ts">
  import type { OverwatchClient } from "@mosaic/ui/client.ts";
  import Button from "@mosaic/ui/components/Button.svelte";
  import Icon from "@mosaic/ui/components/Icon.svelte";
  import IconButton from "@mosaic/ui/components/IconButton.svelte";
  import Panel from "@mosaic/ui/components/Panel.svelte";
  import Roll from "@mosaic/ui/components/Roll.svelte";
  import RollRow from "@mosaic/ui/components/RollRow.svelte";
  import type { TagItem } from "@mosaic/ui/components/Tag.svelte";
  import { codeWords, localTime } from "@mosaic/ui/format.ts";
  import { run } from "@mosaic/ui/run.ts";
  import { buttonGroup, hint, iconButtonGlyph, numberInput, rollRowDragging, rollRowDropTarget, stack, wide } from "@mosaic/ui/theme/base.css.ts";
  import { toasts } from "@mosaic/ui/toasts.ts";

  import type { Methods } from "../../bindings/Methods";
  import type { ModLineFacts } from "../../bindings/ModLineFacts";
  import type { Snapshot } from "../../bindings/Snapshot";
  import { applyTyped, moveTo, shownLines, typedPosition, without } from "./outfit.ts";
  import { choose } from "./transport.ts";

  type Props = { client: OverwatchClient<Methods, Snapshot>; snapshot: Snapshot };

  let { client, snapshot }: Props = $props();
  /** Positions typed and not yet applied, by row (decision 12). */
  let typed = $state(new Map<number, string>());
  let dragFrom = $state<number | undefined>();
  let dropAt = $state<number | undefined>();
  let sending = $state(false);

  const list = $derived(snapshot.mod_list);
  const lines = $derived(shownLines(list));
  const conflict = $derived(list.pending?.conflict ?? null);
  /** Editing waits for a readable file, and for a conflict to be chosen. */
  const editable = $derived(list.base !== null && conflict === null && !sending);
  const appliesWords = $derived(list.applies === "now" ? "changes are written to modlist.txt at once" : "changes apply at the next stop");

  function tagsOf(line: ModLineFacts): TagItem[] {
    const tags: TagItem[] = [line.workshop_id ? { text: `Workshop ${line.workshop_id}`, tone: "kind" } : { text: "Local", tone: "kind" }];
    if (line.problem) tags.push({ text: codeWords(line.problem), tone: "warn", mark: "⚠", title: "The server can't read this file" });
    if (line.mounted === true) tags.push({ text: "mounted", tone: "ok", mark: "✓" });
    if (line.mounted === false) tags.push({ text: "not mounted", tone: "danger", mark: "⚠", title: "The running server didn't mount this mod" });
    return tags;
  }

  async function send(paths: string[]) {
    if (list.base === null) return;
    sending = true;
    const answer = await run(() => client.call("set_mod_list", { base: list.base ?? "", paths }));
    sending = false;
    typed = new Map();
    if (answer) toasts.say("ok", answer.written ? "Mod list written" : "Mod list queued: it applies at the next stop");
  }

  const paths = (from: ModLineFacts[]) => from.map((line) => line.path);

  function applyOrder() {
    const numbers = new Map<number, number>();
    for (const [row, text] of typed) {
      const position = typedPosition(text);
      if (position !== undefined) numbers.set(row, position);
    }
    void send(paths(applyTyped(lines, numbers)));
  }

  function typeAt(row: number, text: string) {
    const next = new Map(typed);
    next.set(row, text);
    typed = next;
  }

  async function add() {
    const picked = await run(() => choose("pak"));
    if (picked) void send([...paths(lines), picked]);
  }

  function drop(row: number) {
    if (dragFrom !== undefined && dragFrom !== row) void send(paths(moveTo(lines, dragFrom, row + 1)));
    dragFrom = undefined;
    dropAt = undefined;
  }

  const pendingTyped = $derived([...typed.values()].some((text) => typedPosition(text) !== undefined));
  const refusedTyped = $derived([...typed.values()].some((text) => text.trim() !== "" && typedPosition(text) === undefined));
</script>

<div class={[stack, wide]}>
  {#if conflict}
    <Panel title="The mod list changed by hand">
      <p class={hint}>
        modlist.txt was edited while your changes waited for the stop, so they weren't written. Keep yours, written over the file's, or keep the file's and
        drop yours. The server won't start until you choose.
      </p>
      <p class={hint}>Yours: {list.pending?.lines.map((line) => line.name).join(", ") || "no mods"}</p>
      <p class={hint}>The file's: {conflict.map((line) => line.name).join(", ") || "no mods"}</p>
      {#snippet foot()}
        <div class={buttonGroup}>
          <Button variant="primary" onclick={() => void run(() => client.call("resolve_mod_list", { keep: "yours" }), { ok: "Your mod list was kept" })}>Keep yours</Button>
          <Button onclick={() => void run(() => client.call("resolve_mod_list", { keep: "file" }), { ok: "The file's mod list was kept" })}>Keep the file's</Button>
        </div>
      {/snippet}
    </Panel>
  {/if}

  <Panel title="Mod list" badge={String(lines.length)} flush>
    {#snippet aside()}
      <span class={hint}>{list.pending && !conflict ? `queued ${localTime(list.pending.queued_at)}: applies at the next stop` : appliesWords}</span>
    {/snippet}
    {#if list.problem}<p class={hint} style:padding="10px 14px">{list.problem}</p>{/if}
    {#if list.pending_problem}<p class={hint} style:padding="10px 14px">The queued mod list: {list.pending_problem}</p>{/if}
    <Roll items={list.base === null ? [] : lines} key={(line) => line.path} reading="Reading the mod list…" empty="No mods: the server boots without any.">
      {#snippet entry(line)}
        {@const row = lines.indexOf(line)}
        <div
          role="listitem"
          draggable={editable}
          class={[dragFrom === row && rollRowDragging, dropAt === row && dragFrom !== row && rollRowDropTarget]}
          ondragstart={() => (dragFrom = row)}
          ondragover={(event) => {
            event.preventDefault();
            dropAt = row;
          }}
          ondragend={() => {
            dragFrom = undefined;
            dropAt = undefined;
          }}
          ondrop={(event) => {
            event.preventDefault();
            drop(row);
          }}
        >
          <RollRow name={line.name} tags={tagsOf(line)} detail={line.path} biting={line.problem !== null || line.mounted === false}>
            {#snippet lead()}
              <span title={editable ? "Drag to reorder" : undefined}><Icon name="grip" class={iconButtonGlyph} /></span>
              <input
                class={numberInput}
                aria-label={`Position of ${line.name}`}
                disabled={!editable}
                value={typed.get(row) ?? String(row + 1)}
                oninput={(event) => typeAt(row, event.currentTarget.value)}
                onkeydown={(event) => {
                  if (event.key === "Enter") applyOrder();
                }}
              />
            {/snippet}
            {#snippet actions()}
              <IconButton icon="remove" label={`Remove ${line.name}`} disabled={!editable} onclick={() => void send(paths(without(lines, row)))} />
            {/snippet}
          </RollRow>
        </div>
      {/snippet}
    </Roll>
    {#snippet foot()}
      <div class={buttonGroup}>
        <Button disabled={!editable} onclick={() => void add()}>Add a .pak…</Button>
        {#if pendingTyped}<Button variant="primary" disabled={!editable || refusedTyped} onclick={applyOrder}>Apply the new order</Button>{/if}
        {#if list.pending && !conflict}
          <Button disabled={sending} onclick={() => void run(() => client.call("discard_mod_list_edit", {}), { ok: "The queued mod list was dropped" })}>Discard the queued changes</Button>
        {/if}
      </div>
      {#if refusedTyped}<span class={hint}>A position is a whole number.</span>{/if}
    {/snippet}
  </Panel>
</div>
