<!-- Home's Network & RCON, in the original app's place: the left column, under Essentials (`ui-spec.md`,
     Home's amendment of 2026-11-19, later; the user, 2026-11-22: "the things that live on PZ's
     launcher on its home page need to be there"). The ports the install starts on, then the RCON
     switch, port and password (`conan-rcon.md`, decision 2). The switch and password are written
     to Game.ini only while the server's files may be written, greyed only by `can.set_rcon`; the
     ports are edited with step A7's Settings. -->
<script lang="ts">
  import type { OverwatchClient } from "@mosaic/ui/client.ts";
  import Button from "@mosaic/ui/components/Button.svelte";
  import InfoCell from "@mosaic/ui/components/InfoCell.svelte";
  import InfoGrid from "@mosaic/ui/components/InfoGrid.svelte";
  import Panel from "@mosaic/ui/components/Panel.svelte";
  import { codeWords } from "@mosaic/ui/format.ts";
  import { run } from "@mosaic/ui/run.ts";
  import { buttonGroup, hint, stack, textInput } from "@mosaic/ui/theme/base.css.ts";

  import type { Methods } from "../../bindings/Methods";
  import type { Snapshot } from "../../bindings/Snapshot";

  type Props = { client: OverwatchClient<Methods, Snapshot>; snapshot: Snapshot };

  let { client, snapshot }: Props = $props();
  let switchOn = $state(false);
  let password = $state("");
  let saving = $state(false);
  let shownPassword = $state<string | null | undefined>();

  const rcon = $derived(snapshot.rcon);
  const ports = $derived(snapshot.reach.settings_ports);
  const allowed = $derived(snapshot.can.set_rcon.allowed);
  const why = $derived(allowed ? undefined : codeWords(snapshot.can.set_rcon.reason ?? "denied"));
  // The switch follows Game.ini whenever Game.ini's value changes, and otherwise keeps what's
  // being chosen.
  const enabledNow = $derived(rcon.enabled === true);
  $effect(() => {
    switchOn = enabledNow;
  });

  async function save() {
    saving = true;
    const changed = password.trim() === "" ? null : password.trim();
    const done = await run(() => client.call("set_rcon", { enabled: switchOn, password: changed }), { ok: switchOn ? "RCON is on: it starts with the server" : "RCON is off" });
    saving = false;
    if (done) {
      password = "";
      shownPassword = undefined;
    }
  }

  async function reveal() {
    const read = await run(() => client.call("passwords", {}));
    if (read) shownPassword = read.rcon;
  }
</script>

<Panel title="Network & RCON">
  <div class={stack}>
    <InfoGrid>
      <InfoCell key="Game port" mono>{ports ? String(ports.game) : "unknown"}</InfoCell>
      <InfoCell key="Query port" mono>{ports ? String(ports.query) : "unknown"}</InfoCell>
      <InfoCell key="RCON port" mono>{rcon.port ? String(rcon.port) : "not set"}</InfoCell>
    </InfoGrid>
    <div class={buttonGroup}>
      <label class={hint}><input type="checkbox" bind:checked={switchOn} disabled={!allowed || saving} /> Enable RCON</label>
      <input
        class={textInput}
        type="password"
        autocomplete="off"
        spellcheck="false"
        aria-label="A new RCON password"
        placeholder={rcon.password_set ? "A new RCON password, or leave empty to keep it" : "An RCON password, needed to turn RCON on"}
        disabled={!allowed || saving}
        bind:value={password}
      />
      <Button variant="primary" disabled={!allowed || saving} title={why ?? "Written to Game.ini; it takes effect at the next start"} onclick={() => void save()}>Save</Button>
      {#if rcon.password_set}<Button onclick={() => void reveal()}>Show</Button>{/if}
    </div>
    {#if shownPassword !== undefined}<p class={hint}>RCON password: <code>{shownPassword ?? "none set"}</code></p>{/if}
    {#if rcon.problem && rcon.standing === "off"}<p class={hint}>{rcon.problem}</p>{/if}
    <p class={hint}>
      {allowed ? "Written to Game.ini, used from the next start." : `Changed only while the server is stopped (${why}).`} The server listens for RCON on every network interface: keep its port closed in your firewall unless you mean to reach it from another machine.
    </p>
  </div>
</Panel>
