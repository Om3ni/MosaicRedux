<!-- The raw view, step A7.2b (`conan-config.md`, the amendment of 2026-11-18): one of the server's
     four inis as text, in the original's shape (`RawFiles.svelte` at `pz-frozen`): the file picker,
     locked while there are unsaved changes, the file's path and a find with Next in the head; the
     text; Save, "● Unsaved changes" and Reload under it. Which files there are, the text, the masked
     passwords and the edits queued for the file's keys are the Overwatch's. A save sends back the text
     shown and the text as edited, and the Overwatch turns them into the edits a field makes, or refuses
     the line that isn't one; whether they're written now or queued for the next stop is its own.
     The original's "Adopt existing ini…" isn't carried over (A7.2b plan, 2026-12-02). -->
<script lang="ts">
  import type { OverwatchClient } from "@mosaic/ui/client.ts";
  import Button from "@mosaic/ui/components/Button.svelte";
  import Icon from "@mosaic/ui/components/Icon.svelte";
  import { codeWords } from "@mosaic/ui/format.ts";
  import { run } from "@mosaic/ui/run.ts";
  import {
    formNoteWarn,
    hint,
    rawBar,
    rawCount,
    rawEdit,
    rawFind,
    rawFindIcon,
    rawFindInput,
    rawLock,
    rawNotes,
    rawPath,
    rawPick,
    rawPickFile,
    rawPickOn,
    rawQueued,
    rawTop,
    rawView,
    sheetKey,
    spacer,
  } from "@mosaic/ui/theme/base.css.ts";
  import { toasts } from "@mosaic/ui/toasts.ts";

  import type { Methods } from "../../bindings/Methods";
  import type { RawFile } from "../../bindings/RawFile";
  import type { Snapshot } from "../../bindings/Snapshot";
  import RestartOffer from "./RestartOffer.svelte";
  import SettingStanding from "./SettingStanding.svelte";

  type Props = { client: OverwatchClient<Methods, Snapshot>; snapshot: Snapshot };

  let { client, snapshot }: Props = $props();

  /** The file as the Overwatch last gave it: its name, path, the queued edits. */
  let raw = $state<RawFile | undefined>();
  /** The text the edits are made on: kept as given until the next load, so a save names what was shown. */
  let sent = $state("");
  let text = $state("");
  let loading = $state(false);
  let saving = $state(false);
  let restartPrompt = $state(false);
  let find = $state("");
  let editor = $state<HTMLTextAreaElement | undefined>();
  /** The last query found: a new one searches from the top, a repeat finds the next. */
  let lastQuery = "";

  /** A text box gives its value with LF line endings whatever it was given (the original's CRLF lesson). */
  const lf = (value: string) => value.replace(/\r\n/g, "\n");
  const dirty = $derived(raw !== undefined && lf(text) !== lf(sent));
  const allowed = $derived(snapshot.can.set_settings.allowed);
  const why = $derived(allowed ? undefined : codeWords(snapshot.can.set_settings.reason ?? "denied"));
  const matches = $derived.by(() => {
    const query = find.trim().toLowerCase();
    if (!query) return 0;
    const hay = lf(text).toLowerCase();
    let count = 0;
    for (let at = hay.indexOf(query); at !== -1; at = hay.indexOf(query, at + query.length)) count++;
    return count;
  });

  /** Reads `file` (the Overwatch's first when none is named). With `keep`, what's typed stays and
   * only the queued edits are read again. */
  async function load(file: string | null, keep = false) {
    loading = true;
    const read = await run(() => client.call("raw_file", { file }));
    loading = false;
    if (!read) return;
    raw = read;
    if (keep && dirty) return;
    sent = read.text;
    text = read.text;
  }
  void load(null);

  function pick(file: string) {
    if (file === raw?.file || dirty) return;
    find = "";
    void load(file);
  }

  async function save() {
    if (!raw || !dirty) return;
    const file = raw.file;
    // Written back with the file's own line ending, so the Overwatch reads the lines as they were shown.
    const edited = sent.includes("\r\n") ? lf(text).replace(/\n/g, "\r\n") : lf(text);
    saving = true;
    const saved = await run(() => client.call("save_raw_file", { file, sent, text: edited }));
    saving = false;
    if (!saved) return;
    const queued = saved.queued.length > 0;
    toasts.say("ok", queued ? "Saved: queued for the next stop" : "Saved");
    restartPrompt = queued;
    await load(file);
  }

  // Selects a match and scrolls it into the middle of the editor: the original's, indexing the text
  // box's own LF value, never the CRLF text it was given.
  function reveal(at: number, length: number) {
    if (!editor) return;
    editor.focus();
    editor.setSelectionRange(at, at + length);
    const value = editor.value;
    const style = getComputedStyle(editor);
    const lineHeight = parseFloat(style.lineHeight) || 18;
    const line = value.slice(0, at).split("\n").length - 1;
    const lineStart = value.lastIndexOf("\n", at - 1) + 1;
    // The text before the match on its line, measured in the editor's own font.
    const mirror = document.createElement("span");
    mirror.style.position = "absolute";
    mirror.style.visibility = "hidden";
    mirror.style.whiteSpace = "pre";
    mirror.style.font = style.font;
    mirror.style.tabSize = style.tabSize;
    mirror.textContent = value.slice(lineStart, at);
    document.body.appendChild(mirror);
    const column = mirror.getBoundingClientRect().width;
    mirror.remove();
    editor.scrollTop = Math.max(0, (parseFloat(style.paddingTop) || 0) + line * lineHeight + lineHeight / 2 - editor.clientHeight / 2);
    editor.scrollLeft = Math.max(0, (parseFloat(style.paddingLeft) || 0) + column - editor.clientWidth / 2);
  }

  function findNext() {
    const query = find.trim();
    if (!editor || !query) return;
    const needle = query.toLowerCase();
    const hay = editor.value.toLowerCase();
    const from = query === lastQuery ? editor.selectionEnd : 0;
    lastQuery = query;
    let at = hay.indexOf(needle, from);
    if (at < 0 && from > 0) at = hay.indexOf(needle, 0);
    if (at < 0) {
      toasts.say("info", "No matches");
      return;
    }
    reveal(at, needle.length);
  }
</script>

<div class={rawView}>
  <div class={rawTop}>
    <div class={rawPick}>
      {#each raw?.files ?? [] as file (file)}
        <button type="button" class={[rawPickFile, raw?.file === file && rawPickOn]} disabled={dirty && raw?.file !== file} onclick={() => pick(file)}>{file}</button>
      {/each}
    </div>
    {#if dirty}<span class={rawLock}>save or reload to switch files</span>{/if}
    <span class={rawPath} title={raw?.path}>{raw?.path ?? ""}</span>
    <span class={spacer}></span>
    <div class={rawFind}>
      <Icon name="search" class={rawFindIcon} />
      <input
        class={rawFindInput}
        placeholder="Find in file…"
        aria-label="Find in file"
        bind:value={find}
        onkeydown={(event) => {
          if (event.key === "Enter") {
            event.preventDefault();
            findNext();
          }
        }}
      />
      {#if find.trim()}<span class={rawCount}>{matches} {matches === 1 ? "match" : "matches"}</span>{/if}
      <Button size="sm" disabled={!find.trim()} onclick={findNext}>Next</Button>
    </div>
  </div>

  {#if raw && (raw.applies !== "now" || raw.queued.length > 0 || raw.problem)}
    <div class={rawNotes}>
      {#if raw.problem}<span class={formNoteWarn}>⚠ {raw.problem}</span>{/if}
      {#if raw.applies !== "now"}
        <span class={formNoteWarn}>The server is running and owns this file: a save now is queued key by key and applied at its next stop. A key the server changes in-game meanwhile asks which to keep.</span>
      {/if}
      {#each raw.queued as row (row.facts.setting)}
        <div class={rawQueued}>
          <span>{row.label}</span><span class={sheetKey}>{row.key}</span>
          <SettingStanding {client} facts={row.facts} applies={raw.applies} settled={() => void load(raw?.file ?? null, true)} />
        </div>
      {/each}
    </div>
  {/if}

  <textarea bind:this={editor} class={rawEdit} bind:value={text} spellcheck="false" autocomplete="off" wrap="off" aria-label={raw?.file ?? "File"} placeholder={loading ? "Loading…" : "(empty file)"}></textarea>

  {#if restartPrompt}<RestartOffer {client} {snapshot} onclose={() => (restartPrompt = false)} />{/if}
  <div class={rawBar}>
    <Button variant="primary" disabled={!dirty || saving || !allowed} title={why} onclick={() => void save()}>{saving ? "Saving…" : "Save"}</Button>
    {#if dirty}<span class={formNoteWarn}>● Unsaved changes</span>{/if}
    <span class={spacer}></span>
    <span class={hint}>Only a key's value can change here, or a key be added or taken out; passwords show masked and are kept unless typed anew.</span>
    <Button size="sm" disabled={loading || saving} onclick={() => void load(raw?.file ?? null)}>{loading ? "Loading…" : "Reload"}</Button>
  </div>
</div>
