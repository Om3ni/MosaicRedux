<!-- The Settings screen, step A7.2a (`docs/design/conan-settings-screen.md`, LOCKED 2026-12-01): every
     setting of the server's files in the original's tabs and groups, a search across them, and a
     side pane with the chosen setting's description. Labels, descriptions, kinds, ranges and list
     names are the Overwatch's catalogue (`articles`); the window draws what the sheet says and
     computes nothing about a value: checks, ranges and whether a save is written now or queued for
     the next stop are the Overwatch's, and Save greys only by its `can`. A secret's value is never
     sent: its box is blank, and left blank it isn't changed. The Raw files tab, last and apart as the
     original's, shows the four inis as text (`RawFiles`, step A7.2b). -->
<script lang="ts">
  import { onDestroy } from "svelte";

  import type { OverwatchClient } from "@mosaic/ui/client.ts";
  import Button from "@mosaic/ui/components/Button.svelte";
  import Icon from "@mosaic/ui/components/Icon.svelte";
  import { codeWords } from "@mosaic/ui/format.ts";
  import { run } from "@mosaic/ui/run.ts";
  import {
    formNoteWarn,
    hint,
    sheetBody,
    sheetChip,
    sheetControl,
    sheetFoot,
    sheetGroup,
    sheetHead,
    sheetKey,
    sheetLabel,
    sheetList,
    sheetPane,
    sheetPaneHelp,
    sheetPaneMeta,
    sheetPaneMetaName,
    sheetPaneTitle,
    sheetRow,
    sheetScreen,
    sheetSearch,
    sheetSearchBox,
    sheetSearchIcon,
    sheetTab,
    sheetTabCount,
    sheetTabGlyph,
    sheetTabAlert,
    sheetTabOn,
    sheetTabRaw,
    sheetTabRawOn,
    sheetTabs,
    sheetTitle,
    spacer,
  } from "@mosaic/ui/theme/base.css.ts";

  import type { Methods } from "../../bindings/Methods";
  import type { SettingsSheet } from "../../bindings/SettingsSheet";
  import type { SheetRow } from "../../bindings/SheetRow";
  import type { Snapshot } from "../../bindings/Snapshot";
  import type { Tab } from "../../bindings/Tab";
  import { Drafts } from "./drafts.svelte.ts";
  import HoursGrid from "./HoursGrid.svelte";
  import { Keyring } from "./keyring.svelte.ts";
  import { conflictWords } from "./presentation.ts";
  import RawFiles from "./RawFiles.svelte";
  import RestartOffer from "./RestartOffer.svelte";
  import SettingControl from "./SettingControl.svelte";
  import SettingStanding from "./SettingStanding.svelte";

  type Props = { client: OverwatchClient<Methods, Snapshot>; snapshot: Snapshot };

  let { client, snapshot }: Props = $props();

  /** The original's tab names; the order is the Overwatch's (`counts`). */
  const TAB_NAMES: Record<Tab, string> = {
    general: "General",
    administration: "Administration",
    combat: "Combat",
    pvp: "PVP",
    progression: "Progression",
    survival: "Survival",
    crafting: "Crafting",
    building: "Building",
    other: "Other",
  };
  /** The original's glyph before each tab's name (`SettingsView.svelte` at `pz-frozen`, `ICONS`); Other's is its "•". */
  const TAB_GLYPHS: Record<Tab, string> = {
    general: "⚙",
    administration: "🛡",
    combat: "⚔",
    pvp: "🔥",
    progression: "📈",
    survival: "🌡",
    crafting: "🔨",
    building: "🏛",
    other: "•",
  };
  /** How often the sheet is read again while shown: the server rewrites its files in-game. A
   * display clock: it decides nothing (`CLAUDE.md` §2). */
  const EVERY_MS = 5000;
  /** How long typing in the search waits before it asks. */
  const SEARCH_WAIT_MS = 250;

  let tab = $state<Tab>("general");
  /** The Raw files tab is open: the sheet's tabs, search and Save step aside. */
  let raw = $state(false);
  let find = $state("");
  let sheet = $state<SettingsSheet | undefined>();
  /** A read that failed stops the timer; choosing a tab or typing asks once more. */
  let stopped = $state(false);
  /** The setting the side pane describes: the one last hovered or focused, as the original's. */
  let chosen = $state<SheetRow | undefined>();
  /** What's typed or picked and not saved: kept across tabs and searches until saved. */
  const drafts = new Drafts();
  let saving = $state(false);
  let restartPrompt = $state(false);
  const keyring = new Keyring(() => client);
  let asked = 0;

  const searching = $derived(find.trim() !== "");
  const allowed = $derived(snapshot.can.set_settings.allowed);
  const why = $derived(allowed ? undefined : codeWords(snapshot.can.set_settings.reason ?? "denied"));
  const dirty = $derived(drafts.count);

  async function ask() {
    const mine = ++asked;
    const params = { tab, find: searching ? find.trim() : null };
    const read = await run(() => client.call("settings_sheet", params));
    if (mine !== asked) return;
    stopped = read === undefined;
    if (!read) return;
    sheet = read;
    if (chosen) chosen = read.rows.find((row) => row.facts.setting === chosen?.facts.setting) ?? chosen;
  }

  function show(next: Tab) {
    raw = false;
    tab = next;
    find = "";
    void ask();
  }

  let waiting: ReturnType<typeof setTimeout> | undefined;
  function typed() {
    clearTimeout(waiting);
    waiting = setTimeout(() => void ask(), SEARCH_WAIT_MS);
  }

  const ticking = setInterval(() => {
    if (!stopped && !raw) void ask();
  }, EVERY_MS);
  onDestroy(() => {
    clearInterval(ticking);
    clearTimeout(waiting);
  });
  void ask();

  /** What a heading holds: a setting's row, or an hours grid's cells drawn as one table. */
  type Item = { row: SheetRow } | { grid: string; rows: SheetRow[] };

  /** The rows under their headings: a tab's groups, or, for a search, each tab and group found. An
   * hours grid's cells, which come together, are gathered into one item. */
  const grouped = $derived.by(() => {
    const out: { heading: string; items: Item[] }[] = [];
    for (const row of sheet?.rows ?? []) {
      const heading = searching ? `${TAB_GLYPHS[row.tab]} ${[TAB_NAMES[row.tab], row.group].filter(Boolean).join(" › ")}` : (row.group ?? "");
      let group = out.at(-1);
      if (!group || group.heading !== heading) {
        group = { heading, items: [] };
        out.push(group);
      }
      const last = group.items.at(-1);
      if (row.cell && last && "grid" in last && last.grid === row.cell.grid) last.rows.push(row);
      else group.items.push(row.cell ? { grid: row.cell.grid, rows: [row] } : { row });
    }
    return out;
  });

  async function save() {
    saving = true;
    const changes = drafts.changes();
    const saved = await run(() => client.call("set_settings", { changes }));
    saving = false;
    if (!saved) return;
    drafts.clear();
    keyring.forget();
    restartPrompt = saved.queued.length > 0;
    await ask();
  }

  function discard() {
    drafts.clear();
  }
</script>

{#snippet control(row: SheetRow)}
  {@const off = !allowed || saving}
  <SettingControl {row} {drafts} {keyring} disabled={off} fit="sheet" />
  {#if drafts.has(row.facts.setting)}<span class={formNoteWarn}>● Not saved</span>{/if}
  <SettingStanding {client} facts={row.facts} applies={sheet?.applies ?? "at_next_stop"} settled={() => void ask()} />
{/snippet}

<!-- The original's shape (the user's screenshots, 2026-11-23): a title, the game's chip, the search
     and Save settings in the head; the tabs with their counts; titled groups of rows, each a label
     with its key under it and the control beside it; the chosen setting described on the right. -->
<section class={sheetScreen}>
  <header class={sheetHead}>
    <h2 class={sheetTitle}>Settings</h2>
    <span class={sheetChip}>Conan Exiles</span>
    {#if !raw}
      <label class={sheetSearchBox}>
        <Icon name="search" class={sheetSearchIcon} />
        <input class={sheetSearch} type="search" placeholder="Search settings…" aria-label="Search settings" bind:value={find} oninput={typed} />
      </label>
    {/if}
    <span class={spacer}></span>
    {#if !raw}
      <Button variant="primary" disabled={dirty === 0 || saving || !allowed} title={why} onclick={() => void save()}>{saving ? "Saving…" : "Save settings"}</Button>
    {/if}
  </header>

  <nav class={sheetTabs} aria-label="Setting tabs">
    {#each sheet?.counts ?? [] as count (count.tab)}
      <button
        type="button"
        class={[sheetTab, !raw && !searching && tab === count.tab && sheetTabOn, count.conflicts > 0 && sheetTabAlert]}
        title={conflictWords(count.conflicts)}
        onclick={() => show(count.tab)}
      >
        <span class={sheetTabGlyph} aria-hidden="true">{TAB_GLYPHS[count.tab]}</span>{TAB_NAMES[count.tab]}<span class={sheetTabCount}>{count.count}</span>
      </button>
    {/each}
    <button type="button" class={[sheetTab, sheetTabRaw, raw && sheetTabRawOn, (sheet?.raw_conflicts ?? 0) > 0 && sheetTabAlert]} title={conflictWords(sheet?.raw_conflicts ?? 0)} onclick={() => (raw = true)}>
      <span class={sheetTabGlyph} aria-hidden="true">📄</span>Raw files
    </button>
  </nav>

  {#if raw}
    <RawFiles {client} {snapshot} />
  {:else}
    <div class={sheetBody}>
      <div class={sheetList}>
        {#if sheet?.problem}<p class={hint}>⚠ {sheet.problem}</p>{/if}
        {#if stopped}<p class={hint}>Reading the settings stopped. Choose a tab to try once more.</p>{/if}
        {#if sheet && sheet.rows.length === 0}
          <p class={hint}>{searching ? `Nothing matches "${find.trim()}".` : "No settings in this tab."}</p>
        {/if}
        {#each grouped as group, at (`${group.heading}-${at}`)}
          {#if group.heading !== ""}<h3 class={sheetGroup}>{group.heading}</h3>{/if}
          {#each group.items as item ("grid" in item ? item.grid : item.row.facts.setting)}
            {#if "grid" in item}
              <HoursGrid
                {client}
                rows={item.rows}
                {drafts}
                {keyring}
                disabled={!allowed || saving}
                applies={sheet?.applies ?? "at_next_stop"}
                settled={() => void ask()}
                choose={(row) => (chosen = row)}
              />
            {:else}
              {@const row = item.row}
              <!-- svelte-ignore a11y_no_static_element_interactions -->
              <div class={sheetRow} onmouseenter={() => (chosen = row)} onfocusin={() => (chosen = row)}>
                <div>
                  <div class={sheetLabel}>{row.label}</div>
                  <div class={sheetKey}>{row.key}</div>
                </div>
                <div class={sheetControl}>{@render control(row)}</div>
              </div>
            {/if}
          {/each}
        {/each}
        {#if sheet?.more}<p class={hint}>More settings match than are shown: narrow the search.</p>{/if}
      </div>

      <aside class={sheetPane}>
        {#if chosen}
          <h3 class={sheetPaneTitle}>{chosen.cell?.grid_label ?? chosen.label}</h3>
          <div class={sheetKey}>{chosen.key}</div>
          <p class={sheetPaneHelp}>{chosen.help ?? "No description: this key isn't in Mosaic's catalogue, so it's shown by its name."}</p>
          <div class={sheetPaneMeta}><b class={sheetPaneMetaName}>Category:</b> {[TAB_NAMES[chosen.tab], chosen.group].filter(Boolean).join(" · ")}</div>
          <div class={sheetPaneMeta}><b class={sheetPaneMetaName}>Kept in:</b> {chosen.file}</div>
        {:else}
          <p class={hint}>Hover or focus a setting to see what it does.</p>
        {/if}
      </aside>
    </div>

    {#if restartPrompt}<RestartOffer {client} {snapshot} onclose={() => (restartPrompt = false)} />{/if}
    <footer class={sheetFoot}>
      {#if dirty > 0}
        <span class={formNoteWarn}>● {dirty} unsaved {dirty === 1 ? "change" : "changes"}</span>
        <Button size="sm" disabled={saving} onclick={discard}>Discard</Button>
      {/if}
      <span class={spacer}></span>
      {#if sheet}<span class={hint}>{sheet.applies === "now" ? "Written to the server's files at once." : "The server is running: saves wait for its next stop."}</span>{/if}
    </footer>
  {/if}
</section>
