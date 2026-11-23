<!-- The RCON screen (`conan-rcon.md`): RCON's standing, then the console. The switch and the password
     live on Home's Network & RCON, as in the original app (the user, 2026-11-22). Every line goes
     to the Overwatch, the one RCON client; this window never connects to the server itself
     (decision 1). What may be sent, and whether a line needs confirming, is the Overwatch's to say:
     the window greys by `can` and asks only when the Overwatch's refusal says to (`CLAUDE.md`
     §6.4). The history is the Overwatch's, read when shown and after each line (decision 4). -->
<script lang="ts">
  import type { OverwatchClient } from "@mosaic/ui/client.ts";
  import Button from "@mosaic/ui/components/Button.svelte";
  import Confirm from "@mosaic/ui/components/Confirm.svelte";
  import { codeWords } from "@mosaic/ui/format.ts";
  import { run } from "@mosaic/ui/run.ts";
  import { buttonGroup, chipRow, consoleBar, consoleChip, consoleScreen, consoleSent, consoleTitle, formPrompt, hint, logConsole, spacer, textInput } from "@mosaic/ui/theme/base.css.ts";

  import type { Methods } from "../../bindings/Methods";
  import type { Permission } from "../../bindings/Permission";
  import type { RconEntry } from "../../bindings/RconEntry";
  import type { RconOutcome } from "../../bindings/RconOutcome";
  import type { Snapshot } from "../../bindings/Snapshot";

  type Props = { client: OverwatchClient<Methods, Snapshot>; snapshot: Snapshot; openLogs: () => void };

  let { client, snapshot, openLogs }: Props = $props();
  /** When Clear was pressed: lines before it aren't shown. The view's only; the journal keeps them all. */
  let clearedAt = $state(0);
  let entries = $state<RconEntry[] | undefined>();
  let line = $state("");
  let sending = $state(false);
  /** A line the Overwatch said acts on the live world: asked about before it's sent confirmed. */
  let toConfirm = $state<string | undefined>();
  /** Where the arrow keys are in the history; undefined while typing a new line. */
  let recalled = $state<number | undefined>();

  const rcon = $derived(snapshot.rcon);
  const why = (permission: Permission) => (permission.allowed ? undefined : codeWords(permission.reason ?? "denied"));
  /** Until the server's own `help` has been read this run: the commands seen answering (decision 5). */
  const FIRST_SHEET = [
    { label: "List players", line: "ListPlayers", about: "Who is on", liveWorld: false },
    { label: "Broadcast", line: "broadcast ", about: "A message to everyone on the server", liveWorld: false },
    { label: "Help", line: "help", about: "Every command the server takes", liveWorld: false },
  ];
  /** The cheat sheet: the server's own `help`, read once a run by the Overwatch (the user,
   * 2026-11-23); a chip fills the line with the command's usage, never sends it. */
  const sheet = $derived(
    snapshot.rcon.sheet.length > 0 ? snapshot.rcon.sheet.map((entry) => ({ label: entry.command, line: entry.fill, about: entry.about, liveWorld: entry.live_world })) : FIRST_SHEET,
  );
  const sent = $derived((entries ?? []).map((entry) => entry.command));
  /** This run's lines only, as the original showed one session (the user, 2026-11-23: "it's persisting
   * stuff far past its necessary run"); none while no server runs. */
  const runSince = $derived(snapshot.server ? Date.parse(snapshot.server.created) : Number.POSITIVE_INFINITY);
  const shownEntries = $derived((entries ?? []).filter((entry) => Date.parse(entry.at) >= Math.max(runSince, clearedAt)));
  const standingBadge = $derived(
    { off: "rcon off", waiting: "server offline", connecting: "connecting", ready: "connected", refused: "password refused", locked_out: "locked out", unreachable: "unreachable", lost: "lost", unreadable: "settings unreadable" }[rcon.standing],
  );

  async function read() {
    const history = await run(() => client.call("rcon_history", {}));
    if (history) {
      entries = history.entries;
    }
  }

  async function send(command: string, confirmed: boolean) {
    sending = true;
    const answer = await run(() => client.call("rcon_command", { command, confirmed }), { asks: { rcon_confirm_live_world: () => (toConfirm = command) } });
    sending = false;
    if (answer) {
      line = "";
      recalled = undefined;
    }
    await read();
  }

  function recall(step: number) {
    if (sent.length === 0) return;
    const at = recalled === undefined ? (step < 0 ? sent.length - 1 : undefined) : recalled + step;
    if (at === undefined || at >= sent.length) {
      recalled = undefined;
      line = "";
      return;
    }
    recalled = Math.max(0, at);
    line = sent[recalled] ?? "";
  }

  function outcomeWords(outcome: RconOutcome): string {
    switch (outcome) {
      case "answered":
        return "";
      case "refused":
        return "⚠ The server refused the password.";
      case "unreachable":
        return "⚠ Nothing answered on RCON's port.";
      case "lost":
        return "⚠ The connection was lost after it was sent: it may have run.";
    }
  }

  const standingWords = $derived.by(() => {
    switch (rcon.standing) {
      case "off":
        return "RCON is off: turn it on in Home's Network & RCON, while the server is stopped.";
      case "waiting":
        return "The server isn't running yet. RCON only connects once it has fully started: watch the boot in the server console.";
      case "connecting":
        return "Connecting to the server's RCON…";
      case "ready":
        return `Connected on port ${rcon.port ?? "?"}.`;
      case "refused":
        return `The server refused the password (${rcon.refusals} of 3 tries).`;
      case "locked_out":
        return "Three wrong passwords in a row: no more tries until the password changes.";
      case "unreachable":
        return "Nothing answered on RCON's port.";
      case "lost":
        return "The connection was lost; the next line connects again.";
      case "unreadable":
        return "Game.ini's RCON keys can't be read.";
    }
  });

  void read();
</script>

<!-- The original's shape (the user's screenshots, 2026-11-22 and 2026-11-23): no card; the title, RCON's
     state and Clear on one bar; a callout while RCON can't be talked to, with a way to the server
     console; the cheat sheet in one quiet row; one plain console, of this run only; the line and Send
     at the foot. -->
<div class={consoleScreen}>
  <div class={consoleBar}>
    <h2 class={consoleTitle}>RCON console</h2>
    <span class={consoleChip}>{standingBadge}</span>
    <span class={spacer}></span>
    <Button size="sm" onclick={() => (clearedAt = Date.now())}>Clear</Button>
  </div>
  {#if rcon.standing !== "ready"}
    <div class={formPrompt}>
      <span>{standingWords}{#if rcon.problem} {rcon.problem}{/if}</span>
      <span class={spacer}></span>
      <Button size="sm" onclick={openLogs}>Open server console</Button>
    </div>
  {/if}
  <div
    class={chipRow}
    onwheel={(event) => {
      // The wheel scrolls the row sideways, as a row has no other way to go.
      if (event.deltaY !== 0 && event.currentTarget.scrollWidth > event.currentTarget.clientWidth) {
        event.currentTarget.scrollLeft += event.deltaY;
        event.preventDefault();
      }
    }}
  >
    {#each sheet as chip (chip.label)}
      <Button size="sm" title={chip.liveWorld ? `${chip.about} (acts on the live world: asks first)` : chip.about} onclick={() => (line = chip.line)}>{chip.liveWorld ? "⚠ " : ""}{chip.label}</Button>
    {/each}
  </div>
  <pre class={logConsole}>{#if shownEntries.length === 0}<span class={hint}>Type a command and press Enter, or pick one from the cheat sheet above.</span>{:else}{#each shownEntries as entry, at (at)}<span class={consoleSent}>&gt; {entry.command}</span>{"\n"}{#if entry.outcome !== "answered"}{outcomeWords(entry.outcome)}{"\n"}{/if}{#if entry.reply && entry.outcome === "answered"}{entry.reply.replace(/\n$/, "")}{entry.cut ? "\n… (cut: longer than 16 KiB)" : ""}{"\n"}{/if}{/each}{/if}</pre>
  <div class={buttonGroup}>
    <input
      class={textInput}
      spellcheck="false"
      aria-label="An RCON line"
      placeholder={snapshot.can.rcon_command.allowed ? "A command, as the server takes it" : "RCON unavailable"}
      disabled={!snapshot.can.rcon_command.allowed || sending}
      bind:value={line}
      onkeydown={(event) => {
        if (event.key === "Enter" && line.trim() !== "") void send(line, false);
        if (event.key === "ArrowUp") recall(-1);
        if (event.key === "ArrowDown") recall(1);
      }}
    />
    <Button variant="primary" disabled={!snapshot.can.rcon_command.allowed || sending || line.trim() === ""} title={why(snapshot.can.rcon_command) ?? "Shutdown and restart aren't sent: Stop and Restart do that, and check the save"} onclick={() => void send(line, false)}>Send</Button>
  </div>
</div>

<Confirm
  open={toConfirm !== undefined}
  title="Send this to the live world?"
  text={`"${toConfirm ?? ""}" acts on the live world, and no snapshot can be taken first. What it changes stays changed.`}
  confirm="Send it"
  onconfirm={() => {
    const command = toConfirm;
    toConfirm = undefined;
    if (command) void send(command, true);
  }}
  oncancel={() => (toConfirm = undefined)}
/>
