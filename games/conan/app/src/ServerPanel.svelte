<!-- Home's Server card, in the original app's shape (`ServerPanel`, pz-frozen, read only; `ui-spec.md`,
     amendment of 2026-11-19, later): its grid, then its connect grid. Every value is the
     Overwatch's. What the original didn't say, this does: where the run came from, and when it runs
     on ports the install isn't set to. The passwords are asked for only when unhidden or copied,
     and stay shown until hidden or the screen is left (user, 2026-11-19). The public address is
     asked of an outside service only when its button is pressed. -->
<script lang="ts">
  import type { OverwatchClient } from "@mosaic/ui/client.ts";
  import Button from "@mosaic/ui/components/Button.svelte";
  import IconButton from "@mosaic/ui/components/IconButton.svelte";
  import InfoCell from "@mosaic/ui/components/InfoCell.svelte";
  import InfoGrid from "@mosaic/ui/components/InfoGrid.svelte";
  import Panel from "@mosaic/ui/components/Panel.svelte";
  import { elapsed, localTime } from "@mosaic/ui/format.ts";
  import { copy, run } from "@mosaic/ui/run.ts";
  import { hint } from "@mosaic/ui/theme/base.css.ts";

  import type { Methods } from "../../bindings/Methods";
  import type { Passwords } from "../../bindings/Passwords";
  import type { Snapshot } from "../../bindings/Snapshot";
  import { branchWords, originWords, stateLook, updateWords } from "./presentation.ts";

  type Props = { client: OverwatchClient<Methods, Snapshot>; snapshot: Snapshot; now: number };
  type Which = "join" | "admin";

  let { client, snapshot, now }: Props = $props();
  let passwords = $state<Passwords | undefined>();
  let shown = $state({ join: false, admin: false });
  let publicAddress = $state<string | undefined>();
  let asking = $state(false);

  const MASK = "••••••••";
  const report = $derived(snapshot.report);
  const status = $derived(report?.status ?? null);
  const reach = $derived(snapshot.reach);
  const server = $derived(snapshot.server);
  const running = $derived(snapshot.state === "running");
  const withPort = (address: string) => (reach.game_port === null ? address : `${address}:${reach.game_port}`);

  const headWords = $derived(snapshot.state === "stopped" ? "not running" : stateLook(snapshot.state).label.toLowerCase());
  const players = $derived.by(() => {
    if (!status) return "—";
    return report?.max_players == null ? String(status.players) : `${status.players} / ${report.max_players}`;
  });
  const mods = $derived.by(() => {
    const { listed, not_mounted: notMounted, problem } = reach.mods;
    if (listed === null) return problem ?? "the mod list can't be read";
    return notMounted.length > 0 && running ? `${listed} (${notMounted.length} not mounted)` : String(listed);
  });
  const build = $derived.by(() => {
    const facts = snapshot.build;
    if (facts.problem) return facts.problem;
    if (facts.installed === null) return "not installed by SteamCMD";
    const branch = facts.branch === null ? "" : ` · ${branchWords(facts.branch)}`;
    return facts.branch_differs ? `${facts.installed}${branch} (installed from ${facts.installed_branch ?? "?"})` : `${facts.installed}${branch}`;
  });
  const updates = $derived(updateWords(snapshot.build, (iso) => localTime(iso)));
  const portsNote = $derived.by(() => {
    const set = reach.settings_ports;
    if (!reach.ports_differ || !server || !set) return null;
    return `This run is on ports ${server.game_port ?? "?"}/${server.query_port ?? "?"}; the install is set to ${set.game}/${set.query}. It was started outside Mosaic's settings.`;
  });

  async function read(): Promise<Passwords | undefined> {
    passwords ??= await run(() => client.call("passwords", {}));
    return passwords;
  }

  async function toggle(which: Which) {
    if (!shown[which] && !(await read())) return;
    shown[which] = !shown[which];
  }

  async function copyPassword(which: Which) {
    const value = (await read())?.[which];
    if (value) await copy(value, which === "join" ? "join password" : "admin password");
  }

  async function lookUp() {
    asking = true;
    const found = await run(() => client.call("public_address", {}));
    asking = false;
    if (found) publicAddress = found.address;
  }

  const passwordText = (which: Which) => {
    if (!shown[which]) return MASK;
    return passwords?.[which] ?? (which === "join" ? "— open —" : "—");
  };
</script>

{#snippet password(which: Which, key: string)}
  <InfoCell {key} mono>
    <span>{passwordText(which)}</span>
    <IconButton icon={shown[which] ? "hide" : "show"} label={`${shown[which] ? "Hide" : "Show"} the ${key.toLowerCase()}`} onclick={() => void toggle(which)} />
    <IconButton icon="copy" label={`Copy the ${key.toLowerCase()}`} disabled={shown[which] && !passwords?.[which]} onclick={() => void copyPassword(which)} />
  </InfoCell>
{/snippet}

<Panel title="Server" badge={report?.name} flush>
  {#snippet aside()}<span class={hint}>{headWords}</span>{/snippet}
  <InfoGrid>
    <InfoCell key="State">{stateLook(snapshot.state).label}</InfoCell>
    <InfoCell key="Uptime" mono>{server && running ? elapsed(server.created, now) : "—"}</InfoCell>
    <InfoCell key="Players" mono>{players}</InfoCell>
    <InfoCell key="FPS" mono>{status ? status.fps_avg.toFixed(0) : "—"}</InfoCell>
    <InfoCell key="Map">{report?.map ?? "—"}</InfoCell>
    <InfoCell key="Active mods" mono>{mods}</InfoCell>
    <InfoCell key="Build" mono>
      <span>{build}</span>
      <IconButton icon="restart" label="Check for updates" disabled={snapshot.build.checking_try !== null} onclick={() => void run(() => client.call("check_updates", {}))} />
    </InfoCell>
    <InfoCell key="Updates">{updates}</InfoCell>
  </InfoGrid>
  <InfoGrid>
    <InfoCell key="Public connect" mono>
      {#if publicAddress}
        <span>{withPort(publicAddress)}</span>
        <IconButton icon="copy" label="Copy the public address" onclick={() => void copy(withPort(publicAddress ?? ""), "public address")} />
      {:else}
        <Button size="sm" disabled={asking} title="Asks api.ipify.org for this machine's public address" onclick={() => void lookUp()}>Look up</Button>
      {/if}
    </InfoCell>
    <InfoCell key="Local connect" mono>
      {#if reach.local_addresses.length === 0}
        {reach.local_problem ?? "no address on a connected network"}
      {:else}
        {#each reach.local_addresses as address (address)}
          <span>{withPort(address)}</span>
          <IconButton icon="copy" label="Copy the local address" onclick={() => void copy(withPort(address), "local address")} />
        {/each}
      {/if}
    </InfoCell>
    {@render password("join", "Join password")}
    {@render password("admin", "Admin password")}
  </InfoGrid>
  {#if server || portsNote}
    <p class={hint} style:padding="10px 14px">
      {#if server}{originWords(server.origin)}{#if status} · FPS {status.fps_min.toFixed(0)}–{status.fps_max.toFixed(0)}, report {elapsed(status.at, now)} old{/if}{/if}
      {#if portsNote}<br />{portsNote}{/if}
    </p>
  {/if}
</Panel>
