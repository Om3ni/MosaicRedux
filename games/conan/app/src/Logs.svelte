<!-- The Logs screen, the original app's console readout (`LogsView.svelte` at `pz-frozen`; `ui-spec.md`,
     amendment of 2026-11-22, the Logs screen): the server console (its own log), its filtered views
     (Errors, Players, Chat, Mods, as Funcom's launcher splits its log: `ui-spec.md`, amendment of
     2026-12-23), and SteamCMD; a live mark while what writes it runs, Clear, and the newest line kept
     in view. The window never reads a file: it asks the Overwatch for the next piece of the source
     shown, about once a second while this screen is open, and only the files the Overwatch names.
     Chat adds ToT Chat below the log's chat, apart: the server never logs it (`scuttlebutt`). -->
<script lang="ts">
  import { onDestroy } from "svelte";

  import type { OverwatchClient } from "@mosaic/ui/client.ts";
  import Button from "@mosaic/ui/components/Button.svelte";
  import { run } from "@mosaic/ui/run.ts";
  import { consoleBar, consoleScreen, consoleTitle, hint, logConsole, logLive, segment, segmentOn, segmented, spacer } from "@mosaic/ui/theme/base.css.ts";

  import type { LogPlace } from "../../bindings/LogPlace";
  import type { LogSource } from "../../bindings/LogSource";
  import type { Methods } from "../../bindings/Methods";
  import type { Snapshot } from "../../bindings/Snapshot";
  import type { TotChat } from "../../bindings/TotChat";
  import { totText } from "./scuttlebutt.ts";

  type Props = { client: OverwatchClient<Methods, Snapshot> };

  let { client }: Props = $props();

  /** How often the shown source is asked for more: a looking clock only (`CLAUDE.md` §2). */
  const EVERY_MS = 1200;
  /** The most text kept in view, as the original kept it: past this, the oldest goes. */
  const KEEP = 200_000;
  const TRIM_TO = 160_000;
  /** Pieces asked for in one go while more is waiting, so a long backlog fills in a few ticks. */
  const PIECES_PER_TICK = 8;
  /** How often ToT Chat is asked for while Chat is shown: a looking clock only. */
  const TOT_EVERY_MS = 3000;

  /** What each source is called, says while empty, and says on hover. */
  const ABOUT: Record<LogSource, { label: string; empty: string; tip: string }> = {
    server: { label: "Server console", empty: "No server output yet: start the server to stream its console here (a live view of ConanSandbox.log).", tip: "The server's own log, live" },
    errors: { label: "Errors", empty: "No errors in this run's log.", tip: "The log's Error lines, from the start of the run" },
    players: { label: "Players", empty: "No one has joined or left in this run's log.", tip: "Players joining and leaving, from the start of the run" },
    chat: { label: "Chat", empty: "No game chat in this run's log.", tip: "The game's chat from the log, and ToT Chat from its own file" },
    mods: { label: "Mods", empty: "No mod lines in this run's log.", tip: "Mods mounting and their checks, from the start of the run" },
    journal: { label: "Journal", empty: "Nothing journaled yet.", tip: "Every decision Mosaic's Overwatch made, and why" },
    steamcmd: { label: "SteamCMD", empty: "Idle: an update or a Workshop download streams SteamCMD's output here.", tip: "SteamCMD's own log" },
  };
  /** The pill's order: the console, its views, then SteamCMD. */
  const ORDER: LogSource[] = ["server", "errors", "players", "chat", "mods", "journal", "steamcmd"];

  let source = $state<LogSource>("server");
  let text = $state("");
  let path = $state("");
  let live = $state(false);
  let place: LogPlace | null = null;
  let reading = false;
  /** A read the Overwatch refused, said once: no more asking until a source is chosen again. */
  let stopped = $state(false);
  let shown = $state<HTMLPreElement | undefined>();
  /** Whether the shown source has been read to its end once: before that, empty means not read yet. */
  let caughtUp = $state(false);
  let tot = $state<TotChat | undefined>();
  let totStopped = $state(false);
  let totShown = $state<HTMLPreElement | undefined>();
  const chosen = $derived(ABOUT[source]);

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
      if (!read.more) {
        caughtUp = true;
        break;
      }
    }
    reading = false;
  }

  let hearing = false;
  async function hearTot() {
    if (hearing || totStopped || source !== "chat") return;
    hearing = true;
    const heard = await run(() => client.call("tot_chat", {}));
    if (heard) tot = heard;
    else totStopped = true;
    hearing = false;
  }

  function show(chosen: LogSource) {
    source = chosen;
    stopped = false;
    caughtUp = false;
    text = "";
    place = null;
    void more();
    if (chosen === "chat") {
      totStopped = false;
      void hearTot();
    }
  }

  // The newest line kept in view.
  $effect(() => {
    void text.length;
    if (shown) shown.scrollTop = shown.scrollHeight;
  });
  $effect(() => {
    void tot;
    if (totShown) totShown.scrollTop = totShown.scrollHeight;
  });

  const ticking = setInterval(() => void more(), EVERY_MS);
  const totTicking = setInterval(() => void hearTot(), TOT_EVERY_MS);
  onDestroy(() => {
    clearInterval(ticking);
    clearInterval(totTicking);
  });
  void more();
</script>

<!-- The original's shape (the user's screenshots, 2026-11-23): no card; the two sources in one pill (Server console first, the user, 2026-11-23)
     and Clear on the bar; the console filling the rest of the window. -->
<div class={consoleScreen}>
  <div class={consoleBar}>
    <div class={segmented}>
      {#each ORDER as each (each)}
        <button type="button" class={[segment, source === each && segmentOn]} title={ABOUT[each].tip} onclick={() => show(each)}>{ABOUT[each].label}{#if source === each && live}<span class={logLive} title="live"></span>{/if}</button>
      {/each}
    </div>
    <span class={spacer}></span>
    {#if source !== "steamcmd" && source !== "journal" && path}<span class={hint} title={path}>{path.split("\\").pop()}</span>{/if}
    <Button size="sm" onclick={() => (text = "")}>Clear</Button>
  </div>
  {#if stopped}<p class={hint}>Reading stopped. Choose the source again to try once more.</p>{/if}
  {#if source === "chat"}<div class={consoleBar}><h3 class={consoleTitle}>Game chat</h3><span class={hint}>from the server log; local and global look the same there</span></div>{/if}
  <pre class={logConsole} bind:this={shown}>{#if text !== ""}{text}{:else if source === "server" || source === "steamcmd" || source === "journal" || caughtUp}{chosen.empty}{:else}Reading the log…{/if}</pre>
  {#if source === "chat"}
    <div class={consoleBar}><h3 class={consoleTitle}>ToT Chat</h3><span class={hint}>from ToT's own file, oldest first; ToT keeps no times; private messages are never shown</span></div>
    {#if totStopped}<p class={hint}>Reading ToT Chat stopped. Choose Chat again to try once more.</p>{/if}
    <pre class={logConsole} bind:this={totShown}>{tot ? totText(tot) : "Reading ToT Chat…"}</pre>
  {/if}
</div>
