<!-- Home's settings card, in the original app's shape (`SettingsForm.svelte` at `pz-frozen`; `ui-spec.md`,
     amendments of 2026-11-19, 2026-11-22 and 2026-12-02): Essentials, then Network & RCON, each card
     with its own Save in its head, so a small change is saved where it's made (the user, 2026-12-02).
     Every setting here is a row of the Overwatch's catalogue, the same the Settings screen draws
     (`snapshot.essentials.rows`): its label, its description, its list and its value come from there,
     and what's typed is a draft beside it, never a copy of its own (the user, 2026-12-02). Whether a
     save is written now or waits for the next stop is the Overwatch's; the window greys by `can`.
     The ports aren't settings of the server's files but Mosaic's launch arguments (`set_launch`). -->
<script lang="ts">
  import type { OverwatchClient } from "@mosaic/ui/client.ts";
  import Button from "@mosaic/ui/components/Button.svelte";
  import Panel from "@mosaic/ui/components/Panel.svelte";
  import { codeWords } from "@mosaic/ui/format.ts";
  import { run } from "@mosaic/ui/run.ts";
  import {
    formField,
    formGrid,
    formInput,
    formLabel,
    formNote,
    formNoteWarn,
    formSection,
    hint,
    toggleRow,
    toggleTitle,
  } from "@mosaic/ui/theme/base.css.ts";

  import type { Methods } from "../../bindings/Methods";
  import type { Setting } from "../../bindings/Setting";
  import type { SheetRow } from "../../bindings/SheetRow";
  import type { Snapshot } from "../../bindings/Snapshot";
  import { Drafts, truth } from "./drafts.svelte.ts";
  import { Keyring } from "./keyring.svelte.ts";
  import RestartOffer from "./RestartOffer.svelte";
  import SettingControl from "./SettingControl.svelte";
  import SettingStanding from "./SettingStanding.svelte";

  type Props = { client: OverwatchClient<Methods, Snapshot>; snapshot: Snapshot };

  let { client, snapshot }: Props = $props();

  /** Which card each setting is saved from. */
  type Card = "essentials" | "network";
  const NETWORK: Setting[] = ["rcon_enabled", "rcon_port", "rcon_password"];
  const cardOf = (setting: Setting): Card => (NETWORK.includes(setting) ? "network" : "essentials");

  /** RCON's switch and password are saved through `set_rcon`, which refuses RCON on with no password. */
  const THROUGH_RCON: Setting[] = ["rcon_enabled", "rcon_password"];

  const essentials = $derived(snapshot.essentials);
  const rowOf = (setting: Setting): SheetRow | undefined => essentials.rows.find((row) => row.facts.setting === setting);

  const drafts = new Drafts();
  const keyring = new Keyring(() => client);
  // The ports, Mosaic's own launch arguments: refilled whenever they change, never while typing.
  let gamePort = $state("");
  let queryPort = $state("");
  let saving = $state<Card | undefined>();
  let restartPrompt = $state(false);

  const ports = $derived(snapshot.reach.settings_ports);
  $effect(() => {
    gamePort = ports ? String(ports.game) : "";
    queryPort = ports ? String(ports.query) : "";
  });

  const allowed = $derived(snapshot.can.set_settings.allowed);
  const rconAllowed = $derived(snapshot.can.set_rcon.allowed);
  const why = $derived(allowed ? undefined : codeWords(snapshot.can.set_settings.reason ?? "denied"));
  const portsChanged = $derived(ports !== null && (gamePort !== String(ports.game) || queryPort !== String(ports.query)));
  const dirty = $derived<Record<Card, boolean>>({
    essentials: drafts.any((setting) => cardOf(setting) === "essentials"),
    network: drafts.any((setting) => cardOf(setting) === "network") || portsChanged,
  });
  const rconRow = $derived(rowOf("rcon_enabled"));
  const passwordRow = $derived(rowOf("rcon_password"));
  const rconOn = $derived(rconRow ? truth(drafts.valueOf(rconRow)) : false);
  const joinRow = $derived(rowOf("join_password"));

  /** Saves one card's changes; the other card's stay as typed. */
  async function save(card: Card) {
    saving = card;
    let queued = false;
    let ok = true;
    const mine = (setting: Setting) => cardOf(setting) === card;
    const changes = drafts.changes((setting) => mine(setting) && !THROUGH_RCON.includes(setting));
    if (changes.length > 0) {
      const saved = await run(() => client.call("set_settings", { changes }));
      ok = saved !== undefined;
      queued ||= (saved?.queued.length ?? 0) > 0;
    }
    if (ok && card === "network" && THROUGH_RCON.some((setting) => drafts.has(setting))) {
      const password = drafts.changes((setting) => setting === "rcon_password")[0]?.value ?? null;
      const saved = await run(() => client.call("set_rcon", { enabled: rconOn, password }));
      ok = saved !== undefined;
      queued ||= saved?.queued ?? false;
    }
    const portsSaved = card === "network" && portsChanged;
    if (ok && portsSaved) {
      const saved = await run(() => client.call("set_launch", { game_port: Number(gamePort), query_port: Number(queryPort) }));
      ok = saved !== undefined;
    }
    saving = undefined;
    if (!ok) return;
    drafts.clear(mine);
    keyring.forget();
    // Ports and max players are used from the next start: a restart is offered too while it runs.
    restartPrompt = queued || ((portsSaved || changes.some((change) => change.setting === "max_players")) && snapshot.state === "running");
  }
</script>

<!-- One setting, one to a row: the catalogue's label, its control, its description, where it stands. -->
{#snippet field(setting: Setting, disabled: boolean, none?: string)}
  {@const row = rowOf(setting)}
  {#if row}
    <div class={formField}>
      <span class={formLabel}>{row.label}</span>
      <SettingControl {row} {drafts} {keyring} {disabled} fit="form" {none} />
      {#if row.help}<span class={formNote}>{row.help}</span>{/if}
      <SettingStanding {client} facts={row.facts} applies={essentials.applies} />
    </div>
  {/if}
{/snippet}

<!-- A card's Save, in its head: greyed by the Overwatch's flag, and while nothing in it has changed. -->
{#snippet saveButton(card: Card)}
  {#if dirty[card]}<span class={formNoteWarn}>● Unsaved</span>{/if}
  <Button size="sm" variant="primary" disabled={!dirty[card] || saving !== undefined || !allowed} title={why} onclick={() => void save(card)}>{saving === card ? "Saving…" : "Save"}</Button>
{/snippet}
{#snippet essentialsSave()}{@render saveButton("essentials")}{/snippet}
{#snippet networkSave()}{@render saveButton("network")}{/snippet}

{#if restartPrompt}<RestartOffer {client} {snapshot} onclose={() => (restartPrompt = false)} />{/if}

<!-- The original's shape (`pz-frozen`, the user's screenshot, 2026-11-23): Essentials one field to a
     row, each with its line of description; Network & RCON its own card; Save under both. -->
<Panel title="Essentials" aside={essentialsSave}>
  <div class={formSection}>
    {@render field("server_name", !allowed || saving !== undefined)}
    {#if joinRow}
      <div class={formField}>
        <span class={formLabel}>{joinRow.label}</span>
        <SettingControl row={joinRow} {drafts} {keyring} disabled={!allowed || saving !== undefined} fit="form" none="none: the server is open" />
        {#if joinRow.facts.set}
          <label class={formNote}><input type="checkbox" checked={drafts.emptied(joinRow)} disabled={!allowed || saving !== undefined} onchange={(event) => drafts.empty(joinRow, event.currentTarget.checked)} /> Remove it, for an open server.</label>
        {:else if joinRow.help}
          <span class={formNote}>{joinRow.help}</span>
        {/if}
        {#if essentials.second_join_password}<span class={formNoteWarn}>⚠ A second join password is set in ServerSettings.ini; which one the server uses isn't known.</span>{/if}
        <SettingStanding {client} facts={joinRow.facts} applies={essentials.applies} />
      </div>
    {/if}
    {@render field("max_players", !allowed || saving !== undefined)}
    {@render field("region", !allowed || saving !== undefined)}
    {@render field("admin_password", !allowed || saving !== undefined)}
    {@render field("pvp", !allowed || saving !== undefined)}
  </div>
</Panel>

<Panel title="Network & RCON" icon="network" aside={networkSave}>
  <div class={formSection}>
    <div class={formGrid}>
      <label class={formField}>
        <span class={formLabel}>Game port</span>
        <input class={formInput} inputmode="numeric" disabled={!allowed || saving !== undefined} bind:value={gamePort} />
        <span class={formNote}>UDP · players connect here (-Port)</span>
      </label>
      <label class={formField}>
        <span class={formLabel}>Query port</span>
        <input class={formInput} inputmode="numeric" disabled={!allowed || saving !== undefined} bind:value={queryPort} />
        <span class={formNote}>UDP · server-browser visibility (-QueryPort)</span>
      </label>
    </div>
    {#if rconRow}
      <div class={toggleRow}>
        <div>
          <div class={toggleTitle}>{rconRow.label}</div>
          {#if rconRow.help}<div class={formNote}>{rconRow.help}</div>{/if}
          <SettingStanding {client} facts={rconRow.facts} applies={essentials.applies} />
        </div>
        <SettingControl row={rconRow} {drafts} {keyring} disabled={!rconAllowed || saving !== undefined} fit="form" />
      </div>
    {/if}
    <div class={formGrid}>
      {@render field("rcon_port", !allowed || saving !== undefined)}
      {#if passwordRow}
        {@const password = passwordRow}
        <div class={formField}>
          <span class={formLabel}>{password.label}</span>
          <SettingControl row={password} {drafts} {keyring} disabled={!rconAllowed || saving !== undefined} fit="form" />
          {#if rconOn && !password.facts.set && !drafts.has("rcon_password")}
            <span class={formNoteWarn}>Required to enable RCON</span>
          {:else if password.help}
            <span class={formNote}>{password.help}</span>
          {/if}
          <SettingStanding {client} facts={password.facts} applies={essentials.applies} />
        </div>
      {/if}
    </div>
    <p class={hint}>
      Game and query ports apply as launch arguments; <b>RCON</b> is written to Game.ini [RconPlugin] and takes effect on the next <b>Start</b> or <b>Restart</b>. RCON listens on every network interface: keep its port closed in your firewall unless you mean to reach it from another machine.
    </p>
  </div>
</Panel>

{#if essentials.problem}<p class={hint}>⚠ {essentials.problem}</p>{/if}
<p class={hint}>{essentials.applies === "now" ? "Saves are written to the server's files at once." : "The server is running: saves wait for its next stop."}</p>
