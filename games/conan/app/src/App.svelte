<!-- The Conan window: one install at a time, chosen from the installs the Overwatches keep records
     for, shown as its Overwatch reports it. Closing the window, or choosing another install,
     leaves every Overwatch and server as it is (`CLAUDE.md` §3). An Overwatch that can't be reached is
     shown as Unknown, never with its last state (`CLAUDE.md` §11 case 3). -->
<script lang="ts">
  import { onDestroy } from "svelte";

  import { type Connection, OverwatchClient } from "@mosaic/ui/client.ts";
  import Button from "@mosaic/ui/components/Button.svelte";
  import Icon from "@mosaic/ui/components/Icon.svelte";
  import Picker, { type PickerItem } from "@mosaic/ui/components/Picker.svelte";
  import Rail, { type RailAction, type RailEntry } from "@mosaic/ui/components/Rail.svelte";
  import StatusPill from "@mosaic/ui/components/StatusPill.svelte";
  import Toasts from "@mosaic/ui/components/Toasts.svelte";
  import { codeWords, elapsed } from "@mosaic/ui/format.ts";
  import { run } from "@mosaic/ui/run.ts";
  import {
    app,
    brand,
    brandSub,
    brandTitle,
    buttonGroup,
    columns,
    content,
    countdownChip,
    emblem,
    placeholder,
    placeholderTitle,
    shell,
    spacer,
    statusStrip,
    stripCap,
    stripDot,
    stripDotTone,
    stripMono,
    topbar,
    uptimeChip,
    uptimeIcon,
    wide,
  } from "@mosaic/ui/theme/base.css.ts";
  import { toasts } from "@mosaic/ui/toasts.ts";

  import type { Methods } from "../../bindings/Methods";
  import type { Roster } from "../../bindings/Roster";
  import type { Snapshot } from "../../bindings/Snapshot";
  import Controls from "./Controls.svelte";
  import Home from "./Home.svelte";
  import Mods from "./Mods.svelte";
  import { capabilityLook, conflictWords, exitPhrase, stateLook, vitalsStrip } from "./presentation.ts";
  import Logs from "./Logs.svelte";
  import NewServer from "./NewServer.svelte";
  import Rcon from "./Rcon.svelte";
  import Restore from "./Restore.svelte";
  import Scuttle, { type ScuttleTarget } from "./Scuttle.svelte";
  import Settings from "./Settings.svelte";
  import StallQuestion from "./StallQuestion.svelte";
  import { tidings } from "./tidings.ts";
  import { countdownTitle, countdownWords } from "./watchbill.ts";
  import { choose, installs, watch } from "./transport.ts";

  let roster = $state<Roster | undefined>();
  let selected = $state<string | undefined>();
  let client = $state<OverwatchClient<Methods, Snapshot> | undefined>();
  let connection = $state<Connection<Snapshot>>({ status: "connecting" });
  /** A display clock, for "for 3 min": it decides nothing (`CLAUDE.md` §2). */
  let now = $state(Date.now());
  /** The operations this window asked for, whose outcomes it says when they end. */
  const asked = new Set<string>();
  /** The screen shown, the window's own memory (`ui-spec.md` §1.1). Saves and Deploy are not built yet. */
  let screen = $state("home");
  const NOT_BUILT = "not built yet";
  let stopWatching: (() => void) | undefined;

  const ticking = setInterval(() => (now = Date.now()), 1000);
  onDestroy(() => {
    clearInterval(ticking);
    leave();
  });

  const items = $derived<PickerItem[]>(
    (roster?.installs ?? []).map((known) => ({
      id: known.id,
      name: known.name,
      detail: known.presence === "present" ? known.install : `${known.install} (${codeWords(known.presence)})`,
    })),
  );
  const chosen = $derived(roster?.installs.find((known) => known.id === selected));
  const snapshot = $derived(connection.status === "connected" ? connection.snapshot : undefined);
  // The Mods entry counts the edit queued for the next stop (`ui-spec.md` §1.1, the rail badge).
  const screens: RailEntry[] = $derived([
    { id: "home", label: "Home", icon: "home" },
    { id: "mods", label: "Mods", icon: "mods", badge: snapshot?.mod_list.pending ? 1 : undefined },
    { id: "saves", label: "Saves", icon: "saves", unavailable: NOT_BUILT },
    { id: "logs", label: "Logs", icon: "logs" },
    { id: "rcon", label: "RCON", icon: "rcon" },
    // Blinks while a queued edit met the server's own change at the stop and waits for a choice.
    { id: "settings", label: "Settings", icon: "settings", alert: conflictWords(snapshot?.setting_conflicts ?? 0) },
    { id: "deploy", label: "Deploy", icon: "deploy", unavailable: NOT_BUILT },
  ]);
  /** The process the scuttle confirm names, fixed when it opens. */
  let scuttling = $state<ScuttleTarget | undefined>();
  let settingUp = $state(false);
  // The install this window just laid: its download is asked for once its Overwatch says it
  // waits for it (`build-plan.md`, amendment of 2026-12-24, decided point 1).
  let justLaid = $state<string | undefined>();
  function askToScuttle() {
    const server = snapshot?.server;
    scuttling = server ? { pid: server.pid, created: server.created } : undefined;
  }
  // Scuttle at the rail's foot (`conan-lifecycle.md`, amendment of 2026-11-21, item 3): greyed only
  // by the Overwatch's flag.
  const railActions: RailAction[] = $derived([
    {
      id: "scuttle",
      label: "Scuttle",
      icon: "hazard",
      unavailable: snapshot ? (snapshot.can.scuttle.allowed ? undefined : codeWords(snapshot.can.scuttle.reason ?? "denied")) : "Overwatch not reachable",
      title: "End the server at once, so it saves nothing more: asks first",
      onclick: askToScuttle,
    },
  ]);
  const look = $derived(snapshot ? stateLook(snapshot.state) : stateLook("unknown"));
  const meta = $derived.by(() => {
    if (!snapshot) return connection.status === "connecting" ? "reaching the Overwatch" : "Overwatch not reachable";
    // Stopped says just that, as the original did (the user, 2026-11-23); how it ended is on hover.
    if (snapshot.state === "stopped") return undefined;
    if (snapshot.reason) return codeWords(snapshot.reason);
    // Running says just that: how long is the uptime chip beside it, as the original drew it.
    return snapshot.state === "running" ? undefined : `for ${elapsed(snapshot.since, now)}`;
  });
  const uptime = $derived(snapshot?.state === "running" && snapshot.server ? elapsed(snapshot.server.created, now) : undefined);

  function leave() {
    stopWatching?.();
    stopWatching = undefined;
    client?.close();
    client = undefined;
    asked.clear();
  }

  async function refresh(choose?: string) {
    const read = await run(installs);
    if (!read) return;
    roster = read;
    const next = choose ?? selected ?? read.installs.find((known) => known.presence === "present")?.id;
    if (next !== undefined && next !== selected) await select(next);
  }

  async function select(id: string) {
    leave();
    selected = id;
    connection = { status: "connecting" };
    const watched = await run(() => watch(id));
    if (!watched || selected !== id) {
      watched?.stop();
      return;
    }
    stopWatching = watched.stop;
    const opened = new OverwatchClient<Methods, Snapshot>(watched.transport);
    opened.subscribe((latest) => (connection = latest));
    // An operation this window asked for is said when it ends, once; the others (a restart's
    // own stop and start, another client's) are the Overwatch's to report.
    opened.onEvent((event, data) => {
      if (event !== "op_done") return;
      const told = tidings(data);
      if (told && asked.delete(told.opId)) toasts.say(told.tone, told.text);
    });
    client = opened;
    // The update check at window open (`conan-automation.md`, amendment of 2026-10-25): it joins
    // one already running, and its outcome arrives in the snapshot.
    void run(() => opened.call("check_updates", {}));
  }

  async function add() {
    const added = await run(() => choose("install"), { ok: "Install added: its Overwatch is running" });
    if (added) await refresh(added);
  }

  async function laid(id: string) {
    settingUp = false;
    justLaid = id;
    await refresh(id);
  }

  $effect(() => {
    if (!client || !snapshot || justLaid === undefined || selected !== justLaid || snapshot.state !== "not_installed") return;
    const asking = client;
    justLaid = undefined;
    if (snapshot.can.provision.allowed) void run(() => asking.call("provision", {}), { ok: "Downloading the server" });
  });

  void refresh();
</script>

<div class={app}>
  <header class={topbar}>
    <div class={brand}>
      <div class={emblem} aria-hidden="true">M</div>
      <div>
        <div class={brandTitle}>Mosaic</div>
        <div class={brandSub} title={`Built from commit ${__MOSAIC_COMMIT__}`}>Conan Exiles · v{__MOSAIC_VERSION__}</div>
      </div>
    </div>
    <Picker items={items} {selected} empty="No install yet" onselect={(id) => void select(id)} add={{ label: "Add an install…", onadd: () => void add() }} />
    <StatusPill tone={look.tone} label={look.label} {meta} title={snapshot?.state === "stopped" && snapshot.last_exit ? exitPhrase(snapshot.last_exit.class) : undefined} pulsing={look.pulsing && snapshot !== undefined} />
    {#if uptime}<span class={uptimeChip} title="Server uptime"><Icon name="clock" class={uptimeIcon} />{uptime}</span>{/if}
    <!-- The restart countdown, the Overwatch's, beside the pill as the frozen app drew it, with Abort
         greyed only by `can.abort_countdown` (amendment of 2026-12-25). -->
    {#if client && snapshot?.schedule.countdown}
      {@const countdown = snapshot.schedule.countdown}
      {@const aborting = client}
      <span class={countdownChip} title={countdownTitle(countdown)}>
        <Icon name="restart" />Restart in {countdownWords(countdown.ends_at, now)}
        <Button size="sm" disabled={!snapshot.can.abort_countdown.allowed} onclick={() => void run(() => aborting.call("abort_countdown", {}), { ok: "Restart aborted" })}>Abort</Button>
      </span>
    {/if}
    <span class={spacer}></span>
    {#if client && snapshot}
      <Controls {client} {snapshot} asked={(opId) => asked.add(opId)} starting={() => (screen = "logs")} />
    {/if}
  </header>

  <div class={shell}>
  <Rail entries={screens} current={screen} onselect={(id) => (screen = id)} actions={railActions} />
  <div class={content}>
  {#if snapshot}<StallQuestion stall={snapshot.stall} onscuttle={askToScuttle} />{/if}
  {#if snapshot}
    <main class={columns}>
      {#if client && screen === "home" && snapshot.state === "stopped" && snapshot.last_exit?.restore_offer === "open"}
        {#key snapshot.last_exit.observed}
          <div class={wide}><Restore {client} {snapshot} /></div>
        {/key}
      {/if}
      {#if client && screen === "mods"}<Mods {client} {snapshot} />{:else if client && screen === "rcon"}<Rcon {client} {snapshot} openLogs={() => (screen = "logs")} />{:else if client && screen === "logs"}<Logs {client} />{:else if client && screen === "settings"}<Settings {client} {snapshot} />{:else if client && chosen}<Home {client} {snapshot} {now} install={chosen.id} newServer={() => (settingUp = true)} />{/if}
    </main>
  {:else if roster && roster.installs.length === 0}
    <main class={placeholder}>
      <div class={placeholderTitle}>No install yet</div>
      <p>Choose a Conan Exiles dedicated server folder. Mosaic starts its Overwatch, which watches it from then on.</p>
      <div class={buttonGroup}>
        <Button variant="primary" onclick={() => void add()}>Add an install…</Button>
        <Button onclick={() => (settingUp = true)}>Set up a new server…</Button>
      </div>
    </main>
  {:else if connection.status === "unreachable"}
    <main class={placeholder}>
      <div class={placeholderTitle}>Overwatch not reachable</div>
      <p>{connection.error.message}</p>
      <p>The server's state isn't known while its Overwatch can't be reached. Closing this window changes nothing for the server.</p>
      {#if selected}
        {@const again = selected}
        <Button onclick={() => void select(again)}>Try again</Button>
      {/if}
    </main>
  {:else}
    <main class={placeholder}>
      <div class={placeholderTitle}>Reaching the Overwatch…</div>
    </main>
  {/if}
  </div>
  </div>

  <footer class={statusStrip}>
    {#if chosen}<span class={stripMono}>{chosen.install}</span>{/if}
    {#if snapshot?.metrics}{#each vitalsStrip(snapshot.metrics) as vital, index (index)}<span class={stripMono}>{vital}</span>{/each}{/if}
    <span class={spacer}></span>
    {#if snapshot}
      <span>capabilities:</span>
      {#each snapshot.capabilities as capability (capability.name)}
        {@const lit = capabilityLook(capability)}
        <span class={stripCap} title={capability.detail ?? undefined}><span class={[stripDot, stripDotTone[lit.tone]]}></span>{lit.label}</span>
      {/each}
    {/if}
    {#if connection.status === "connected"}<span>Overwatch {connection.overwatchVersion}</span>{/if}
  </footer>
</div>

<Toasts />
<NewServer open={settingUp} onadded={(id) => void laid(id)} onclose={() => (settingUp = false)} />
{#if client}
  <Scuttle {client} target={scuttling} asked={(opId) => asked.add(opId)} onclose={() => (scuttling = undefined)} />
{/if}
