<!-- Home's settings card, in the original app's shape (`SettingsForm.svelte` at `pz-frozen`; `ui-spec.md`,
     amendments of 2026-11-19 and 2026-11-22): Essentials, then Network & RCON, one Save. What each
     value is, and whether a save is written now or waits for the next stop, is the Overwatch's
     (`conan-config.md`, A7 openings); the window only shows it, and greys by `can`. Where the
     original wrote while the server ran and offered a restart, a save here is queued and the same
     Restart now / Later is offered: the server discards file edits made after it boots. Secrets are
     never in the snapshot: a password field is blank, and left blank it isn't changed. -->
<script lang="ts">
  import type { OverwatchClient } from "@mosaic/ui/client.ts";
  import Button from "@mosaic/ui/components/Button.svelte";
  import IconButton from "@mosaic/ui/components/IconButton.svelte";
  import Panel from "@mosaic/ui/components/Panel.svelte";
  import Switch from "@mosaic/ui/components/Switch.svelte";
  import { codeWords, localTime } from "@mosaic/ui/format.ts";
  import { copy, run } from "@mosaic/ui/run.ts";
  import {
    buttonGroup,
    formBar,
    formField,
    formGrid,
    formInput,
    formLabel,
    formNote,
    formNoteWarn,
    formPrompt,
    formSection,
    formSelect,
    hint,
    spacer,
    toggleRow,
    toggleTitle,
  } from "@mosaic/ui/theme/base.css.ts";

  import type { Methods } from "../../bindings/Methods";
  import type { Setting } from "../../bindings/Setting";
  import type { SettingFacts } from "../../bindings/SettingFacts";
  import type { Snapshot } from "../../bindings/Snapshot";

  type Props = { client: OverwatchClient<Methods, Snapshot>; snapshot: Snapshot };

  let { client, snapshot }: Props = $props();

  /** Funcom's launcher's regions (`docs/evidence/conan-essentials-2026-11-19.md` row 4), labelled
   * with their code as the original labelled them. */
  const REGIONS = ["0 — Europe", "1 — North America", "2 — Asia", "3 — Australia", "4 — South America", "5 — Japan"];

  const essentials = $derived(snapshot.essentials);
  const facts = (setting: Setting): SettingFacts | undefined => essentials.fields.find((field) => field.setting === setting);
  const fileValue = (setting: Setting) => facts(setting)?.value ?? "";

  // The form's own copy, refilled whenever what the files hold changes, never while typing.
  let name = $state("");
  let region = $state("");
  let pvp = $state(false);
  let rconOn = $state(false);
  let rconPort = $state("");
  let gamePort = $state("");
  let queryPort = $state("");
  let maxPlayers = $state("");
  let joinPassword = $state("");
  let adminPassword = $state("");
  let rconPassword = $state("");
  let openServer = $state(false);
  let saving = $state(false);
  let restartPrompt = $state(false);
  type Which = "join" | "admin" | "rcon";
  /** The passwords as the files hold them, read through the Overwatch only when an eye is opened. */
  let held = $state<Record<Which, string | null> | undefined>();
  /** Which password fields show their text: what's typed, and the one set now. */
  let unhidden = $state<Record<Which, boolean>>({ join: false, admin: false, rcon: false });

  const ports = $derived(snapshot.reach.settings_ports);
  const loaded = $derived(
    JSON.stringify([fileValue("server_name"), fileValue("region"), fileValue("pvp"), fileValue("rcon_enabled"), fileValue("rcon_port"), ports, essentials.max_players]),
  );
  $effect(() => {
    void loaded;
    name = fileValue("server_name");
    region = fileValue("region");
    pvp = fileValue("pvp").toLowerCase() === "true";
    rconOn = fileValue("rcon_enabled").toLowerCase() === "true";
    rconPort = fileValue("rcon_port");
    gamePort = ports ? String(ports.game) : "";
    queryPort = ports ? String(ports.query) : "";
    maxPlayers = essentials.max_players === null ? "" : String(essentials.max_players);
  });

  const allowed = $derived(snapshot.can.set_settings.allowed);
  const why = $derived(allowed ? undefined : codeWords(snapshot.can.set_settings.reason ?? "denied"));
  const essentialsChanges = $derived.by(() => {
    const changes: { setting: Setting; value: string }[] = [];
    if (name !== fileValue("server_name")) changes.push({ setting: "server_name", value: name });
    if (region !== fileValue("region")) changes.push({ setting: "region", value: region });
    if (pvp !== (fileValue("pvp").toLowerCase() === "true")) changes.push({ setting: "pvp", value: pvp ? "True" : "False" });
    if (openServer) changes.push({ setting: "join_password", value: "" });
    else if (joinPassword !== "") changes.push({ setting: "join_password", value: joinPassword });
    if (adminPassword !== "") changes.push({ setting: "admin_password", value: adminPassword });
    if (rconPort !== fileValue("rcon_port")) changes.push({ setting: "rcon_port", value: rconPort });
    return changes;
  });
  const rconChanged = $derived(rconOn !== (fileValue("rcon_enabled").toLowerCase() === "true") || rconPassword !== "");
  const launchChanged = $derived(
    (ports !== null && (gamePort !== String(ports.game) || queryPort !== String(ports.query))) || maxPlayers !== (essentials.max_players === null ? "" : String(essentials.max_players)),
  );
  const dirty = $derived(essentialsChanges.length > 0 || rconChanged || launchChanged);

  async function save() {
    saving = true;
    let queued = false;
    let ok = true;
    if (essentialsChanges.length > 0) {
      const saved = await run(() => client.call("set_settings", { changes: essentialsChanges }));
      ok = saved !== undefined;
      queued ||= (saved?.queued.length ?? 0) > 0;
    }
    if (ok && rconChanged) {
      const saved = await run(() => client.call("set_rcon", { enabled: rconOn, password: rconPassword === "" ? null : rconPassword }));
      ok = saved !== undefined;
      queued ||= saved?.queued ?? false;
    }
    if (ok && launchChanged) {
      const players = maxPlayers.trim() === "" ? null : Number(maxPlayers);
      const saved = await run(() => client.call("set_launch", { game_port: Number(gamePort), query_port: Number(queryPort), max_players: players }));
      ok = saved !== undefined;
    }
    saving = false;
    if (!ok) return;
    joinPassword = "";
    adminPassword = "";
    rconPassword = "";
    openServer = false;
    held = undefined;
    unhidden = { join: false, admin: false, rcon: false };
    // The ports and max players are used from the next start: offered too while it runs.
    restartPrompt = queued || (launchChanged && snapshot.state === "running");
  }

  async function restartNow() {
    restartPrompt = false;
    await run(() => client.call("restart", {}), { ok: "Restart requested: the changes go in between its stop and its start" });
  }

  const MASK = "••••••••••••";
  /** What an empty password box shows: the set password, masked, or in the clear while its eye is open. */
  function shownIn(which: Which, set: boolean, none: string): string {
    if (!set) return none;
    return unhidden[which] && held ? (held[which] ?? none) : MASK;
  }

  /** The passwords as the files hold them, asked of the Overwatch only when an eye or a copy needs them. */
  async function read(): Promise<Record<Which, string | null> | undefined> {
    held ??= await run(() => client.call("passwords", {}));
    return held;
  }

  async function copyPassword(which: Which, name: string) {
    const value = (await read())?.[which];
    if (value) await copy(value, name);
  }

  async function eye(which: Which) {
    if (unhidden[which]) {
      unhidden[which] = false;
      return;
    }
    if (!(await read())) return;
    unhidden[which] = true;
  }

  async function keep(setting: Setting, which: "yours" | "file") {
    await run(() => client.call("resolve_setting", { setting, keep: which }), { ok: which === "yours" ? "Yours is written" : "The file's is kept" });
  }
</script>

{#snippet eyeButton(which: Which, name: string, set: boolean)}
  <IconButton icon={unhidden[which] ? "hide" : "show"} label={`${unhidden[which] ? "Hide" : "Show"} the ${name}`} onclick={() => void eye(which)} />
  <IconButton icon="copy" label={`Copy the ${name}`} disabled={!set} onclick={() => void copyPassword(which, name)} />
{/snippet}

{#snippet status(setting: Setting)}
  {@const field = facts(setting)}
  {#if field?.problem}<span class={formNoteWarn}>⚠ {field.problem}</span>{/if}
  {#if field?.conflict}
    <span class={formNoteWarn}>
      ⚠ Changed in the file since yours was queued{field.conflict.file !== null || field.conflict.yours !== null ? `: the file has "${field.conflict.file ?? ""}", yours is "${field.conflict.yours ?? ""}"` : ""}.
    </span>
    <div class={buttonGroup}>
      <Button size="sm" disabled={essentials.applies !== "now"} title={essentials.applies === "now" ? undefined : "Written only while the server is stopped"} onclick={() => void keep(setting, "yours")}>Keep mine</Button>
      <Button size="sm" onclick={() => void keep(setting, "file")}>Keep the file's</Button>
    </div>
  {:else if field?.pending}
    <span class={formNoteWarn}>
      Queued{field.pending.value !== null ? `: "${field.pending.value}"` : ""}, since {localTime(field.pending.queued_at)}; applies at the next stop.
      <Button size="sm" onclick={() => void keep(setting, "file")}>Drop it</Button>
    </span>
  {/if}
{/snippet}

<!-- The original's shape (`pz-frozen`, the user's screenshot, 2026-11-23): Essentials one field to a
     row, each with its line of description; Network & RCON its own card; Save under both. -->
<Panel title="Essentials">
  <div class={formSection}>
    <label class={formField}>
      <span class={formLabel}>Server name</span>
      <input class={formInput} disabled={!allowed || saving} bind:value={name} />
      <span class={formNote}>Shown in the in-game server browser.</span>
      {@render status("server_name")}
    </label>
    <div class={formField}>
      <span class={formLabel}>Join password</span>
      <div class={buttonGroup}>
        <input class={formInput} type={unhidden.join ? "text" : "password"} aria-label="Join password" autocomplete="off" spellcheck="false" placeholder={shownIn("join", facts("join_password")?.set ?? false, "none: the server is open")} disabled={!allowed || saving || openServer} bind:value={joinPassword} />
        {@render eyeButton("join", "join password", facts("join_password")?.set ?? false)}
      </div>
      {#if facts("join_password")?.set}
        <label class={formNote}><input type="checkbox" bind:checked={openServer} disabled={!allowed || saving} /> Remove it, for an open server.</label>
      {:else}
        <span class={formNote}>Leave blank for an open server.</span>
      {/if}
      {#if essentials.second_join_password}<span class={formNoteWarn}>⚠ A second join password is set in ServerSettings.ini; which one the server uses isn't known.</span>{/if}
      {@render status("join_password")}
    </div>
    <label class={formField}>
      <span class={formLabel}>Max players</span>
      <input class={formInput} inputmode="numeric" placeholder="the server's default" disabled={!allowed || saving} bind:value={maxPlayers} />
      <span class={formNote}>Slot count, 1 to 200: applied as a launch argument (-MaxPlayers) at the next start.</span>
    </label>
    <label class={formField}>
      <span class={formLabel}>Region</span>
      <select class={formSelect} disabled={!allowed || saving} bind:value={region}>
        {#each REGIONS as label, at (label)}<option value={String(at)}>{label}</option>{/each}
        {#if region !== "" && !REGIONS[Number(region)]}<option value={region}>{region} (as the file holds it)</option>{/if}
      </select>
      <span class={formNote}>Funcom region code. The browser can show a stale region for a while after a change: check it after a full restart.</span>
      {@render status("region")}
    </label>
    <div class={formField}>
      <span class={formLabel}>Admin password</span>
      <div class={buttonGroup}>
        <input class={formInput} type={unhidden.admin ? "text" : "password"} aria-label="Admin password" autocomplete="off" spellcheck="false" placeholder={shownIn("admin", facts("admin_password")?.set ?? false, "none set")} disabled={!allowed || saving} bind:value={adminPassword} />
        {@render eyeButton("admin", "admin password", facts("admin_password")?.set ?? false)}
      </div>
      <span class={formNote}>Grants admin rights in-game (Make Me Admin).</span>
      {@render status("admin_password")}
    </div>
    <div class={formField}>
      <span class={formLabel}>PvP enabled</span>
      <Switch label="PvP enabled" disabled={!allowed || saving} bind:checked={pvp} />
      <span class={formNote}>Allow players to damage each other.</span>
      {@render status("pvp")}
    </div>
  </div>
</Panel>

<Panel title="Network & RCON" icon="network">
  <div class={formSection}>
    <div class={formGrid}>
      <label class={formField}>
        <span class={formLabel}>Game port</span>
        <input class={formInput} inputmode="numeric" disabled={!allowed || saving} bind:value={gamePort} />
        <span class={formNote}>UDP · players connect here (-Port)</span>
      </label>
      <label class={formField}>
        <span class={formLabel}>Query port</span>
        <input class={formInput} inputmode="numeric" disabled={!allowed || saving} bind:value={queryPort} />
        <span class={formNote}>UDP · server-browser visibility (-QueryPort)</span>
      </label>
    </div>
    <div class={toggleRow}>
      <div>
        <div class={toggleTitle}>Enable RCON</div>
        <div class={formNote}>Used by the RCON tab, broadcasts and restart warnings</div>
      </div>
      <Switch label="Enable RCON" disabled={!snapshot.can.set_rcon.allowed || saving} bind:checked={rconOn} />
    </div>
    <div class={formGrid}>
      <label class={formField}>
        <span class={formLabel}>RCON port</span>
        <input class={formInput} inputmode="numeric" disabled={!allowed || saving} bind:value={rconPort} />
        {@render status("rcon_port")}
      </label>
      <div class={formField}>
        <span class={formLabel}>RCON password</span>
        <div class={buttonGroup}>
          <input class={formInput} type={unhidden.rcon ? "text" : "password"} autocomplete="off" spellcheck="false" aria-label="RCON password" placeholder={shownIn("rcon", snapshot.rcon.password_set, "none set")} disabled={!snapshot.can.set_rcon.allowed || saving} bind:value={rconPassword} />
          {@render eyeButton("rcon", "RCON password", snapshot.rcon.password_set)}
        </div>
        {#if rconOn && !snapshot.rcon.password_set && rconPassword === ""}
          <span class={formNoteWarn}>Required to enable RCON</span>
        {:else}
          <span class={formNote}>Needed to connect; written to Game.ini</span>
        {/if}
        {@render status("rcon_password")}
        {@render status("rcon_enabled")}
      </div>
    </div>
    <p class={hint}>
      Game and query ports apply as launch arguments; <b>RCON</b> is written to Game.ini [RconPlugin] and takes effect on the next <b>Start</b> or <b>Restart</b>. RCON listens on every network interface: keep its port closed in your firewall unless you mean to reach it from another machine.
    </p>
  </div>
</Panel>

{#if essentials.problem}<p class={hint}>⚠ {essentials.problem}</p>{/if}
{#if restartPrompt}
  <div class={formPrompt}>
    <span>Saved. These changes apply at the next stop, or after a restart.</span>
    <span class={spacer}></span>
    <Button size="sm" onclick={() => (restartPrompt = false)}>Later</Button>
    <Button size="sm" variant="primary" disabled={!snapshot.can.restart.allowed} title={snapshot.can.restart.allowed ? undefined : codeWords(snapshot.can.restart.reason ?? "denied")} onclick={() => void restartNow()}>Restart now</Button>
  </div>
{/if}
<div class={formBar}>
  <Button variant="primary" disabled={!dirty || saving || !allowed} title={why} onclick={() => void save()}>{saving ? "Saving…" : "Save settings"}</Button>
  {#if dirty}<span class={formNoteWarn}>● Unsaved changes</span>{/if}
  <span class={spacer}></span>
  <span class={hint}>{essentials.applies === "now" ? "Written to the server's files at once." : "The server is running: saves wait for its next stop."}</span>
</div>
