<!-- The Conan window: one install at a time, chosen from the installs the Overwatches keep records
     for, shown as its Overwatch reports it. Closing the window, or choosing another install,
     leaves every Overwatch and server as it is (`CLAUDE.md` §3). An Overwatch that can't be reached is
     shown as Unknown, never with its last state (`CLAUDE.md` §11 case 3). -->
<script lang="ts">
  import { onDestroy } from "svelte";

  import { type Connection, OverwatchClient } from "@mosaic/ui/client.ts";
  import Button from "@mosaic/ui/components/Button.svelte";
  import Picker, { type PickerItem } from "@mosaic/ui/components/Picker.svelte";
  import StatusPill from "@mosaic/ui/components/StatusPill.svelte";
  import Toasts from "@mosaic/ui/components/Toasts.svelte";
  import { codeWords, elapsed } from "@mosaic/ui/format.ts";
  import { run } from "@mosaic/ui/run.ts";
  import {
    app,
    brand,
    brandSub,
    brandTitle,
    columns,
    emblem,
    placeholder,
    placeholderTitle,
    spacer,
    statusStrip,
    stripMono,
    topbar,
  } from "@mosaic/ui/theme/base.css.ts";
  import { toasts } from "@mosaic/ui/toasts.ts";

  import type { Methods } from "../../bindings/Methods";
  import type { Roster } from "../../bindings/Roster";
  import type { Snapshot } from "../../bindings/Snapshot";
  import Controls from "./Controls.svelte";
  import { exitPhrase, stateLook } from "./presentation.ts";
  import Report from "./Report.svelte";
  import Restore from "./Restore.svelte";
  import { tidings } from "./tidings.ts";
  import { addInstall, installs, watch } from "./transport.ts";

  let roster = $state<Roster | undefined>();
  let selected = $state<string | undefined>();
  let client = $state<OverwatchClient<Methods, Snapshot> | undefined>();
  let connection = $state<Connection<Snapshot>>({ status: "connecting" });
  /** A display clock, for "for 3 min": it decides nothing (`CLAUDE.md` §2). */
  let now = $state(Date.now());
  /** The operations this window asked for, whose outcomes it says when they end. */
  const asked = new Set<string>();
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
  const look = $derived(snapshot ? stateLook(snapshot.state) : stateLook("unknown"));
  const meta = $derived.by(() => {
    if (!snapshot) return connection.status === "connecting" ? "reaching the Overwatch" : "Overwatch not reachable";
    if (snapshot.state === "stopped" && snapshot.last_exit) return exitPhrase(snapshot.last_exit.class);
    return snapshot.reason ? codeWords(snapshot.reason) : `for ${elapsed(snapshot.since, now)}`;
  });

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
  }

  async function add() {
    const added = await run(addInstall, { ok: "Install added: its Overwatch is running" });
    if (added) await refresh(added);
  }

  void refresh();
</script>

<div class={app}>
  <header class={topbar}>
    <div class={brand}>
      <div class={emblem} aria-hidden="true">M</div>
      <div>
        <div class={brandTitle}>Mosaic</div>
        <div class={brandSub}>Conan Exiles</div>
      </div>
    </div>
    <Picker items={items} {selected} empty="No install yet" onselect={(id) => void select(id)} add={{ label: "Add an install…", onadd: () => void add() }} />
    <StatusPill tone={look.tone} label={look.label} {meta} pulsing={look.pulsing && snapshot !== undefined} />
    <span class={spacer}></span>
    {#if client && snapshot}
      <Controls {client} {snapshot} asked={(opId) => asked.add(opId)} />
    {/if}
  </header>

  {#if snapshot}
    <main class={columns}>
      <Report {snapshot} {now} />
    </main>
    {#if client && snapshot.state === "stopped" && snapshot.last_exit?.restore_offer === "open"}
      {#key snapshot.last_exit.observed}
        <main class={columns}><Restore {client} {snapshot} /></main>
      {/key}
    {/if}
  {:else if roster && roster.installs.length === 0}
    <main class={placeholder}>
      <div class={placeholderTitle}>No install yet</div>
      <p>Choose a Conan Exiles dedicated server folder. Mosaic starts its Overwatch, which watches it from then on.</p>
      <Button variant="primary" onclick={() => void add()}>Add an install…</Button>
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

  <footer class={statusStrip}>
    {#if chosen}<span class={stripMono}>{chosen.install}</span>{/if}
    <span class={spacer}></span>
    {#if connection.status === "connected"}<span>Overwatch {connection.overwatchVersion}</span>{/if}
  </footer>
</div>

<Toasts />
