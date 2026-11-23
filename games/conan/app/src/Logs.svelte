<!-- The Logs screen, the original app's console readout (`LogsView.svelte` at `pz-frozen`; `ui-spec.md`,
     amendment of 2026-11-22, the Logs screen): two sources, the server console (its own log) and
     SteamCMD, a live mark while what writes it runs, Clear, and the newest line kept in view. The
     window never reads a file: it asks the Overwatch for the next piece of the source shown, about
     once a second while this screen is open, and only the files the Overwatch names. -->
<script lang="ts">
  import { onDestroy } from "svelte";

  import type { OverwatchClient } from "@mosaic/ui/client.ts";
  import Button from "@mosaic/ui/components/Button.svelte";
  import { run } from "@mosaic/ui/run.ts";
  import { consoleBar, consoleScreen, hint, logConsole, logLive, segment, segmentOn, segmented, spacer } from "@mosaic/ui/theme/base.css.ts";

  import type { LogPlace } from "../../bindings/LogPlace";
  import type { LogSource } from "../../bindings/LogSource";
  import type { Methods } from "../../bindings/Methods";
  import type { Snapshot } from "../../bindings/Snapshot";

  type Props = { client: OverwatchClient<Methods, Snapshot> };

  let { client }: Props = $props();

  /** How often the shown source is asked for more: a looking clock only (`CLAUDE.md` §2). */
  const EVERY_MS = 1200;
  /** The most text kept in view, as the original kept it: past this, the oldest goes. */
  const KEEP = 200_000;
  const TRIM_TO = 160_000;
  /** Pieces asked for in one go while more is waiting, so a long backlog fills in a few ticks. */
  const PIECES_PER_TICK = 8;

  let source = $state<LogSource>("server");
  let text = $state("");
  let path = $state("");
  let live = $state(false);
  let place: LogPlace | null = null;
  let reading = false;
  /** A read the Overwatch refused, said once: no more asking until a source is chosen again. */
  let stopped = $state(false);
  let shown = $state<HTMLPreElement | undefined>();

  async function more() {
    if (reading || stopped) return;
    reading = true;
    const asked = source;
    for (let piece = 0; piece < PIECES_PER_TICK; piece++) {
      const read = await run(() => client.call("read_log", { source: asked, from: place }));
      if (!read) {
        stopped = true;
        break;
      }
      if (asked !== source) break;
      if (read.restarted) text = "";
      path = read.path;
      live = read.live;
      place = read.place;
      if (read.text !== "") {
        text += read.text;
        if (text.length > KEEP) text = text.slice(text.length - TRIM_TO);
      }
      if (!read.more) break;
    }
    reading = false;
  }

  function show(chosen: LogSource) {
    source = chosen;
    stopped = false;
    text = "";
    place = null;
    void more();
  }

  // The newest line kept in view.
  $effect(() => {
    void text.length;
    if (shown) shown.scrollTop = shown.scrollHeight;
  });

  const ticking = setInterval(() => void more(), EVERY_MS);
  onDestroy(() => clearInterval(ticking));
  void more();
</script>

<!-- The original's shape (the user's screenshots, 2026-11-23): no card; the two sources in one pill (Server console first, the user, 2026-11-23)
     and Clear on the bar; the console filling the rest of the window. -->
<div class={consoleScreen}>
  <div class={consoleBar}>
    <div class={segmented}>
      <button type="button" class={[segment, source === "server" && segmentOn]} onclick={() => show("server")}>Server console{#if source === "server" && live}<span class={logLive} title="live"></span>{/if}</button>
      <button type="button" class={[segment, source === "steamcmd" && segmentOn]} onclick={() => show("steamcmd")}>SteamCMD{#if source === "steamcmd" && live}<span class={logLive} title="live"></span>{/if}</button>
    </div>
    <span class={spacer}></span>
    {#if source === "server" && path}<span class={hint} title={path}>{path.split("\\").pop()}</span>{/if}
    <Button size="sm" onclick={() => (text = "")}>Clear</Button>
  </div>
  {#if stopped}<p class={hint}>Reading stopped. Choose the source again to try once more.</p>{/if}
  <pre class={logConsole} bind:this={shown}>{#if text !== ""}{text}{:else if source === "server"}No server output yet: start the server to stream its console here (a live view of ConanSandbox.log).{:else}Idle: an update or a Workshop download streams SteamCMD's output here.{/if}</pre>
</div>
