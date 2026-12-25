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
  import { buttonGroup, dropping, hint, iconButtonGlyph, numberInput, picture, pictureLink, picturePlaceholder, rollRowDragging, rollRowDropTarget, stack, textArea, textInput, wide } from "@mosaic/ui/theme/base.css.ts";
  import { toasts } from "@mosaic/ui/toasts.ts";

  import type { Methods } from "../../bindings/Methods";
  import type { ModLineFacts } from "../../bindings/ModLineFacts";
  import type { Snapshot } from "../../bindings/Snapshot";
  import type { ModLineList } from "../../bindings/ModLineList";
  import { applyTyped, type LinesRead, moveTo, readPages, shownLines, typedPosition, without } from "./outfit.ts";
  import WorkshopSearch from "./WorkshopSearch.svelte";
  import { choose, openWorkshopPage, showModFile } from "./transport.ts";

  type Props = { client: OverwatchClient<Methods, Snapshot>; snapshot: Snapshot };

  let { client, snapshot }: Props = $props();
  /** Positions typed and not yet applied, by row (decision 12). */
  let typed = $state(new Map<number, string>());
  let dragFrom = $state<number | undefined>();
  let dropAt = $state<number | undefined>();
  let sending = $state(false);
  /** The list as text, while it's being edited that way (the user, 2026-11-21); undefined when not. */
  let asText = $state<string | undefined>();

  const list = $derived(snapshot.mod_list);
  /** The lines, asked for whenever the snapshot's revision moves (amendment of 2026-12-23). */
  let read = $state<LinesRead | undefined>();
  $effect(() => {
    void readAt(list.revision, list.base !== null, list.pending !== null, list.pending?.conflict != null);
  });

  async function readAt(revision: string, file: boolean, queued: boolean, conflicted: boolean) {
    const of = async (which: ModLineList) => {
      const got = await readPages((from) => run(() => client.call("mod_lines", { list: which, from })));
      return got?.revision === revision ? got.lines : undefined;
    };
    const fileLines = file ? await of("file") : [];
    const queuedLines = queued ? await of("queued") : null;
    const conflictLines = conflicted ? await of("conflict") : null;
    // A list read at another revision is dropped: the snapshot's newer one asks again.
    if (fileLines === undefined || queuedLines === undefined || conflictLines === undefined || list.revision !== revision) return;
    read = { revision, file: fileLines, queued: queuedLines, conflict: conflictLines };
  }

  /** Read at the revision the snapshot shows now; until then, nothing is shown or edited. */
  const current = $derived(read?.revision === list.revision ? read : undefined);
  const lines = $derived(current ? shownLines(current) : []);
  const conflict = $derived(current?.conflict ?? null);
  /** Editing waits for a readable file, its lines as they are now, and a conflict to be chosen. */
  const editable = $derived(list.base !== null && current !== undefined && list.pending?.conflict == null && !sending);
  const appliesWords = $derived(list.applies === "now" ? "changes are written to modlist.txt at once" : "changes apply at the next stop");

  function tagsOf(line: ModLineFacts): TagItem[] {
    const tags: TagItem[] = [line.workshop_id ? { text: `Workshop ${line.workshop_id}`, tone: "kind" } : { text: "Local", tone: "kind" }];
    if (line.problem) tags.push({ text: codeWords(line.problem), tone: "warn", mark: "⚠", title: "The server can't read this file" });
    if (line.mounted === true) tags.push({ text: "mounted", tone: "ok", mark: "✓" });
    if (line.mounted === false) tags.push({ text: "not mounted", tone: "danger", mark: "⚠", title: "The running server didn't mount this mod" });
    if (line.gone_from_workshop) tags.push({ text: "gone from the Workshop", tone: "warn", mark: "⚠", title: "Steam says this Workshop item no longer exists; its line is left as it is" });
    if (line.packed_workshop_id) tags.push({ text: `built for ${line.packed_workshop_id}`, tone: "kind", title: "The Workshop item its packed modinfo.json names. Mosaic never updates or downloads a local mod" });
    if (line.packed_problem) tags.push({ text: "modinfo.json unreadable", tone: "warn", mark: "⚠", title: `Its name is its file's: ${line.packed_problem}` });
    if (line.twin) tags.push({ text: "also on the list from the Workshop", tone: "warn", mark: "⚠", title: "The same mod is on the list twice, once local and once from the Workshop; neither line is changed" });
    return tags;
  }

  /** Sends the whole list as an edit; whether the Overwatch took it. */
  async function send(paths: string[]): Promise<boolean> {
    if (list.base === null) return false;
    sending = true;
    const answer = await run(() => client.call("set_mod_list", { base: list.base ?? "", paths }));
    sending = false;
    typed = new Map();
    if (answer) toasts.say("ok", answer.written ? "Mod list written" : "Mod list queued: it applies at the next stop");
    return answer !== undefined;
  }

  const paths = (from: ModLineFacts[]) => from.map((line) => line.path);

  /** The text's lines as the list: one path per line, blank lines dropped. The Overwatch checks
   * each path, and refuses a line it can't take, naming it. */
  const textLines = (text: string) => text.split(/\r?\n/).map((each) => each.trim()).filter((each) => each !== "");

  async function saveText() {
    if (asText === undefined) return;
    // A refused list keeps the text as typed, to be put right.
    if (await send(textLines(asText))) asText = undefined;
  }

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

  /** A Workshop link or id, typed, pasted or dropped (`conan-mods.md`, A4.3 opening). */
  /** The key as typed: sent once, then cleared from the window. */
  let steamKey = $state("");

  async function keepKey() {
    const kept = await run(() => client.call("set_steam_key", { key: steamKey }), { ok: "Your Steam Web API key is kept" });
    if (kept) steamKey = "";
  }

  /** A Dev Kit cook's picture, its mod's `preview.png`, asked of the Overwatch once per line
   * (user, 2026-11-20); the window reads no file itself. */
  let localPictures = $state(new Map<string, string>());
  const asked = new Set<string>();
  $effect(() => {
    for (const line of lines) {
      if (!line.local_picture || asked.has(line.path)) continue;
      asked.add(line.path);
      void run(() => client.call("mod_picture", { line: line.path })).then((found) => {
        if (found) localPictures = new Map(localPictures).set(line.path, found.data_url);
      });
    }
  });
  let linkOver = $state(false);

  async function addWorkshop(link: string) {
    if (link.trim() === "") return;
    sending = true;
    const added = await run(() => client.call("add_workshop_mod", { link }));
    sending = false;
    if (!added) return;
    const name = added.title ?? `Workshop item ${added.id}`;
    toasts.say("ok", added.downloading ? `${name}: downloading, added once it's there` : added.written ? `${name} added` : added.after_download ? `${name}: downloaded once SteamCMD is done with this install` : `${name}: added at the next start`);
  }

  /** A link dropped from Steam's Workshop pages: the drop's link, as the browser hands it over. */
  function droppedLink(event: DragEvent): string | undefined {
    const data = event.dataTransfer;
    if (!data) return undefined;
    const uris = data.getData("text/uri-list").split(/\r?\n/).find((line) => line !== "" && !line.startsWith("#"));
    return uris ?? (data.getData("text/plain") || undefined);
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
      <p class={hint}>Yours: {current?.queued?.map((line) => line.name).join(", ") || "no mods"}</p>
      <p class={hint}>The file's: {conflict.map((line) => line.name).join(", ") || "no mods"}</p>
      {#snippet foot()}
        <div class={buttonGroup}>
          <Button variant="primary" onclick={() => void run(() => client.call("resolve_mod_list", { keep: "yours" }), { ok: "Your mod list was kept" })}>Keep yours</Button>
          <Button onclick={() => void run(() => client.call("resolve_mod_list", { keep: "file" }), { ok: "The file's mod list was kept" })}>Keep the file's</Button>
        </div>
      {/snippet}
    </Panel>
  {/if}

  <!-- A Workshop link dropped anywhere on the list is added; a row dragged within it is moved. -->
  <div
    role="region"
    aria-label="Mod list"
    class={[linkOver && dropping]}
    ondragover={(event) => {
      if (dragFrom !== undefined) return;
      event.preventDefault();
      linkOver = true;
    }}
    ondragleave={() => (linkOver = false)}
    ondrop={(event) => {
      linkOver = false;
      if (dragFrom !== undefined) return;
      event.preventDefault();
      const link = droppedLink(event);
      if (link && editable) void addWorkshop(link);
    }}
  >
  <Panel
    title="Mod list"
    opentitle={editable ? { title: "Edit the list as text: type, copy or paste its paths", onopen: () => (asText = paths(lines).join("\n")) } : undefined}
    badge={String(list.pending?.lines ?? list.lines)}
    flush
  >
    {#snippet aside()}
      <span class={hint}>{list.pending && !conflict ? `queued ${localTime(list.pending.queued_at)}: applies at the next stop` : appliesWords}</span>
    {/snippet}
    {#if list.problem}<p class={hint} style:padding="10px 14px">{list.problem}</p>{/if}
    {#if list.pending_problem}<p class={hint} style:padding="10px 14px">The queued mod list: {list.pending_problem}</p>{/if}
    {#if asText !== undefined}
      <div class={stack} style:padding="12px 14px">
        <p class={hint}>One path per line, in load order: the first loads first. Saving follows the list's own rule: {appliesWords}.</p>
        <textarea class={textArea} aria-label="The mod list as text" spellcheck="false" disabled={sending} bind:value={asText}></textarea>
        <div class={buttonGroup}>
          <Button variant="primary" disabled={sending || !editable} onclick={() => void saveText()}>Save</Button>
          <Button disabled={sending} onclick={() => (asText = undefined)}>Cancel</Button>
        </div>
      </div>
    {/if}
    <Roll items={list.base === null ? [] : current ? lines : undefined} key={(line) => line.path} reading="Reading the mod list…" empty="No mods: the server boots without any.">
      {#snippet entry(line)}
        {@const row = lines.indexOf(line)}
        <div
          role="listitem"
          draggable={editable}
          class={[dragFrom === row && rollRowDragging, dropAt === row && dragFrom !== row && rollRowDropTarget]}
          ondragstart={(event) => {
            dragFrom = row;
            // A move within the list: data of its own kind, so nothing else takes it for a link.
            event.dataTransfer?.setData("application/x-mosaic-row", String(row));
            if (event.dataTransfer) event.dataTransfer.effectAllowed = "move";
          }}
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
          <RollRow
            name={line.name}
            tags={tagsOf(line)}
            detail={line.path}
            opendetail={line.problem === null ? { title: "Show this file in its folder", onopen: () => void run(() => showModFile(line.path)) } : undefined}
            biting={line.problem !== null || line.mounted === false}
          >
            {#snippet lead()}
              {@const shown = line.picture ?? localPictures.get(line.path)}
              {@const item = line.workshop_id ?? line.packed_workshop_id}
              <span title={editable ? "Drag to reorder" : undefined}><Icon name="grip" class={iconButtonGlyph} /></span>
              {#if item}
                <button type="button" class={pictureLink} title="Open its Workshop page in your browser" aria-label={`Open the Workshop page of ${line.name}`} onclick={() => void run(() => openWorkshopPage(item))}>
                  {#if shown}
                    <img class={picture} src={shown} alt="" width="75" height="75" draggable="false" />
                  {:else}
                    <span class={picturePlaceholder} aria-hidden="true"><Icon name="mods" /></span>
                  {/if}
                </button>
              {:else if shown}
                <img class={picture} src={shown} alt="" width="75" height="75" draggable="false" />
              {:else}
                <span class={picturePlaceholder} aria-hidden="true"><Icon name="mods" /></span>
              {/if}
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
        <Button disabled={!editable} onclick={() => void add()}>Local Path</Button>
        {#if pendingTyped}<Button variant="primary" disabled={!editable || refusedTyped} onclick={applyOrder}>Apply the new order</Button>{/if}
        {#if list.pending && !conflict}
          <Button disabled={sending} onclick={() => void run(() => client.call("discard_mod_list_edit", {}), { ok: "The queued mod list was dropped" })}>Discard the queued changes</Button>
        {/if}
      </div>
      {#if refusedTyped}<span class={hint}>A position is a whole number.</span>{/if}
    {/snippet}
  </Panel>
  </div>

  {#if list.downloading || list.waiting > 0 || list.download_problem}
    <Panel title="Workshop downloads">
      {#if list.downloading}<p class={hint}>Downloading Workshop item {list.downloading}… its line is added once it's there.</p>{/if}
      {#if list.waiting > 0}<p class={hint}>{list.waiting === 1 ? "1 Workshop mod waits" : `${list.waiting} Workshop mods wait`}: each is downloaded once the server is stopped and SteamCMD is free, or at the next start.</p>{/if}
      {#if list.download_problem}<p class={hint}>The last Workshop download: {list.download_problem}</p>{/if}
    </Panel>
  {/if}

  <WorkshopSearch {client} disabled={!editable} onadd={(link) => void addWorkshop(link)} />

  <Panel title="Steam Web API key">
    {#if list.steam_key}
      <div class={buttonGroup}>
        <span class={hint}>A key is kept: the Workshop is searched through Steam's Web API with it. It's never shown.</span>
        <Button onclick={() => void run(() => client.call("forget_steam_key", {}), { ok: "The key was forgotten" })}>Forget it</Button>
      </div>
    {:else}
      <div class={buttonGroup}>
        <input
          class={textInput}
          type="password"
          autocomplete="off"
          spellcheck="false"
          aria-label="Your Steam Web API key"
          placeholder="Your own key, from steamcommunity.com/dev/apikey"
          bind:value={steamKey}
          onkeydown={(event) => {
            if (event.key === "Enter") void keepKey();
          }}
        />
        <Button variant="primary" disabled={steamKey.trim() === ""} onclick={() => void keepKey()}>Keep</Button>
      </div>
      <p class={hint}>Optional. Without one, the search reads Steam's own Workshop page; with one, it asks Steam's Web API instead. Kept by the Overwatch, never shown, logged or sent anywhere but Steam.</p>
    {/if}
  </Panel>
</div>
