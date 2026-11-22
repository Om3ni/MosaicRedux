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
  import Panel from "@mosaic/ui/components/Panel.svelte";
  import Tag, { type TagItem } from "@mosaic/ui/components/Tag.svelte";
  import { codeWords, localTime } from "@mosaic/ui/format.ts";
  import { run } from "@mosaic/ui/run.ts";
  import { buttonGroup, consoleLine, consoleLog, consoleReply, hint, stack, textInput, wide } from "@mosaic/ui/theme/base.css.ts";

  import type { Methods } from "../../bindings/Methods";
  import type { Permission } from "../../bindings/Permission";
  import type { RconEntry } from "../../bindings/RconEntry";
  import type { RconOutcome } from "../../bindings/RconOutcome";
  import type { Snapshot } from "../../bindings/Snapshot";

  type Props = { client: OverwatchClient<Methods, Snapshot>; snapshot: Snapshot };

  let { client, snapshot }: Props = $props();
  let entries = $state<RconEntry[] | undefined>();
  /** Older lines the Overwatch keeps that didn't fit its answer. */
  let older = $state(0);
  let line = $state("");
  let sending = $state(false);
  /** A line the Overwatch said acts on the live world: asked about before it's sent confirmed. */
  let toConfirm = $state<string | undefined>();
  /** Where the arrow keys are in the history; undefined while typing a new line. */
  let recalled = $state<number | undefined>();

  const rcon = $derived(snapshot.rcon);
  const why = (permission: Permission) => (permission.allowed ? undefined : codeWords(permission.reason ?? "denied"));
  /** Commands the evidence run saw answer (decision 5); a chip fills the line, never sends it. */
  const sheet = [
    { label: "List players", line: "ListPlayers" },
    { label: "Broadcast", line: "broadcast " },
    { label: "Help", line: "help" },
  ];
  const sent = $derived((entries ?? []).map((entry) => entry.command));

  async function read() {
    const history = await run(() => client.call("rcon_history", {}));
    if (history) {
      entries = history.entries;
      older = history.older;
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

  function outcomeTag(outcome: RconOutcome): TagItem {
    switch (outcome) {
      case "answered":
        return { text: "answered", tone: "ok", mark: "✓" };
      case "refused":
        return { text: "password refused", tone: "danger", mark: "⚠" };
      case "unreachable":
        return { text: "nothing answered", tone: "warn", mark: "⚠" };
      case "lost":
        return { text: "lost: it may have run", tone: "warn", mark: "⚠" };
    }
  }

  const standingWords = $derived.by(() => {
    switch (rcon.standing) {
      case "off":
        return "RCON is off: turn it on in Home's Network & RCON, while the server is stopped.";
      case "waiting":
        return "The server isn't running yet. RCON only connects once it has fully started.";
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

<div class={[stack, wide]}>
  <Panel title="RCON">
    <div class={stack}>
      <p class={hint}>{standingWords}{#if rcon.problem} {rcon.problem}{/if}</p>
    </div>
  </Panel>

  <Panel title="Console" flush>
    <div class={consoleLog}>
      {#if entries === undefined}
        <p class={hint}>Reading the history…</p>
      {:else if entries.length === 0}
        <p class={hint}>Nothing sent yet.</p>
      {:else}
        {#if older > 0}<p class={hint}>{older} older lines are in the journal, not shown here.</p>{/if}
        {#each entries as entry, at (at)}
          <div class={consoleLine}>
            <span class={hint}>{localTime(entry.at)}{entry.by === "broadcast" ? " · broadcast" : ""}</span>
            <code>{entry.command}</code>
            <Tag item={outcomeTag(entry.outcome)} />
            {#if entry.reply}<pre class={consoleReply}>{entry.reply}{entry.cut ? "\n… (cut: longer than 16 KiB)" : ""}</pre>{/if}
          </div>
        {/each}
      {/if}
    </div>
    {#snippet foot()}
      <div class={stack}>
        <div class={buttonGroup}>
          {#each sheet as chip (chip.label)}
            <Button size="sm" onclick={() => (line = chip.line)}>{chip.label}</Button>
          {/each}
        </div>
        <div class={buttonGroup}>
          <input
            class={textInput}
            spellcheck="false"
            aria-label="An RCON line"
            placeholder="A command, as the server takes it"
            disabled={!snapshot.can.rcon_command.allowed || sending}
            bind:value={line}
            onkeydown={(event) => {
              if (event.key === "Enter" && line.trim() !== "") void send(line, false);
              if (event.key === "ArrowUp") recall(-1);
              if (event.key === "ArrowDown") recall(1);
            }}
          />
          <Button variant="primary" disabled={!snapshot.can.rcon_command.allowed || sending || line.trim() === ""} title={why(snapshot.can.rcon_command)} onclick={() => void send(line, false)}>Send</Button>
        </div>
        <p class={hint}>Shutdown and restart aren't sent: Stop and Restart do that, and check the save. Every line is kept in the journal.</p>
      </div>
    {/snippet}
  </Panel>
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
