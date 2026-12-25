<!-- Home's "Setup & paths" box, in the old launcher's shape (`build-plan.md`, amendment of
     2026-12-24): where every part of the install is, as the Overwatch looked, its branch, and
     Wipe world. The paths are read from the Overwatch when shown and after a wipe, never kept.
     Wipe is the Overwatch's: the world goes into a slot first, so nothing is deleted, greyed only
     by `can.wipe`, which the Overwatch enforces whatever this window shows. -->
<script lang="ts">
  import type { OverwatchClient } from "@mosaic/ui/client.ts";
  import Button from "@mosaic/ui/components/Button.svelte";
  import Confirm from "@mosaic/ui/components/Confirm.svelte";
  import Panel from "@mosaic/ui/components/Panel.svelte";
  import Roll from "@mosaic/ui/components/Roll.svelte";
  import RollRow from "@mosaic/ui/components/RollRow.svelte";
  import Switch from "@mosaic/ui/components/Switch.svelte";
  import { codeWords } from "@mosaic/ui/format.ts";
  import { run } from "@mosaic/ui/run.ts";
  import { buttonGroup, hint } from "@mosaic/ui/theme/base.css.ts";

  import type { BearingFacts } from "../../bindings/BearingFacts";
  import type { Methods } from "../../bindings/Methods";
  import type { Snapshot } from "../../bindings/Snapshot";
  import { bearingTag, branchWords, mountPathWords, wipeWords } from "./presentation.ts";
  import { choose, showPlace } from "./transport.ts";

  /** `install`: the roster's id for this install, by which the shell finds a place to show. */
  type Props = { client: OverwatchClient<Methods, Snapshot>; snapshot: Snapshot; install: string; newServer: () => void };

  let { client, snapshot, install, newServer }: Props = $props();
  let places = $state<BearingFacts[] | undefined>();
  let unread = $state(false);
  let asking = $state(false);
  let alsoBackups = $state(false);
  let mounting = $state<string | undefined>();
  // Closed at first, as the old launcher's box: it's read rarely (`ui-spec.md`, collapsible panel).
  let open = $state(false);

  const wipe = $derived(snapshot.can.wipe);
  const mount = $derived(snapshot.can.mount);
  const branch = $derived(snapshot.build.branch === null ? "not known" : branchWords(snapshot.build.branch));
  const noWorld = $derived(places?.find((place) => place.name === "World")?.found === "absent");

  async function read() {
    const read = await run(() => client.call("bearings", {}));
    unread = read === undefined;
    places = read?.places ?? [];
  }

  async function wipeNow() {
    asking = false;
    const wiped = await run(() => client.call("wipe", { delete_rolling_backups: alsoBackups, accept_damaged_world: false }), { ok: "The world is in its slot; a fresh one is made at the next start" });
    if (wiped) {
      alsoBackups = false;
      await read();
    }
  }

  async function pickWorld() {
    const path = await run(() => choose("world"));
    if (path) mounting = path;
  }

  async function mountNow() {
    const path = mounting;
    mounting = undefined;
    if (!path) return;
    // The confirm said its build isn't known; that's what accept_other_build agrees to.
    const mounted = await run(() => client.call("mount", { slot: null, conan_backup: null, archived: null, path, accept_other_build: true, accept_damaged_source: false, accept_damaged_world: false }), { ok: "The world is in place; the one it replaced is in a slot" });
    if (mounted) await read();
  }

  // Read when opened, and again at each opening: the paths are never kept.
  // Read again whenever the box opens, another install is shown, or this one changes state: a
  // download, a start or a wipe moves what's on disk, and a list read before it would go stale.
  $effect(() => {
    void client;
    void snapshot.state;
    if (open) void read();
  });
</script>

<Panel title="Setup & paths" icon="folder" flush collapsible bind:open closedNote={snapshot.install}>
  <div style:padding="12px 14px 4px" class={buttonGroup}>
    <span class={hint}>{snapshot.install} · branch: {branch}</span>
    <Button size="sm" onclick={() => void read()}>Read again</Button>
    <Button size="sm" onclick={newServer}>Set up a new server…</Button>
  </div>
  {#if unread}
    <p class={hint} style:padding="0 14px 12px">The install's paths couldn't be read; Read again tries once more.</p>
  {:else}
    <Roll items={places} key={(place) => place.name} reading="Looking at the install…" empty="The Overwatch named no paths.">
      {#snippet entry(place)}
        <RollRow name={place.name} tags={[bearingTag(place)]} detail={place.path} hintText={place.problem ?? undefined} opendetail={{ title: "Show it in its folder", onopen: () => void run(() => showPlace(install, place.name)) }} />
      {/snippet}
    </Roll>
  {/if}
  {#if noWorld}
    <p class={hint} style:padding="8px 14px 0">No world: a fresh one is made at the next start, with the map and the settings in Essentials.</p>
  {/if}
  <div style:padding="12px 14px 0">
    <p class={hint}>Mount a world from a path: a world file from another install or brought from elsewhere goes in as this one's world; this one's goes into a slot first.</p>
    <Button disabled={!mount.allowed} title={mount.allowed ? undefined : codeWords(mount.reason ?? "denied")} onclick={() => void pickWorld()}>Mount a world from a path…</Button>
  </div>
  <div style:padding="12px 14px">
    <p class={hint}>Wipe world: the world is moved into a slot, so it can be mounted again; a fresh world is made at the next start.</p>
    <div class={buttonGroup}>
      <Switch bind:checked={alsoBackups} label="Also delete Conan's rolling backups" disabled={!wipe.allowed} tone="danger" />
      <span class={hint}>Also delete Conan's rolling backups</span>
      <Button variant="hazard" disabled={!wipe.allowed} title={wipe.allowed ? undefined : codeWords(wipe.reason ?? "denied")} onclick={() => (asking = true)}>Wipe world…</Button>
    </div>
  </div>
</Panel>

<Confirm open={mounting !== undefined} title="Mount this world?" text={mountPathWords(mounting ?? "")} confirm="Mount it" tone="primary" onconfirm={() => void mountNow()} oncancel={() => (mounting = undefined)} />
<Confirm open={asking} title="Wipe the world?" text={wipeWords(alsoBackups)} confirm="Wipe it" onconfirm={() => void wipeNow()} oncancel={() => (asking = false)} />
