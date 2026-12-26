<!-- Home's Quick actions, as the original app has them (`ui-spec.md`, Home's amendment of 2026-11-19,
     later; the user, 2026-11-22): check for mod updates; a broadcast to everyone on the server, and
     the 10, 5 and 1 minute restart warnings, through RCON (`conan-rcon.md`, decision 6). The
     warnings' words are the original's. Broadcasts are greyed only by the Overwatch's
     `can.broadcast`; the schedule's own warnings are the Overwatch's, sent by RCON broadcast too.
     Under them, the Scheduled actions box (A9). Launching the game client waits
     (`conan-dev-workflow.md`, decision 6). -->
<script lang="ts">
  import type { OverwatchClient } from "@mosaic/ui/client.ts";
  import Button from "@mosaic/ui/components/Button.svelte";
  import Icon from "@mosaic/ui/components/Icon.svelte";
  import Panel from "@mosaic/ui/components/Panel.svelte";
  import { codeWords } from "@mosaic/ui/format.ts";
  import { run } from "@mosaic/ui/run.ts";
  import { hint, quickActions, quickLabel, quickRow, textInput } from "@mosaic/ui/theme/base.css.ts";

  import type { Methods } from "../../bindings/Methods";
  import type { Snapshot } from "../../bindings/Snapshot";
  import ScheduledActions from "./ScheduledActions.svelte";

  type Props = { client: OverwatchClient<Methods, Snapshot>; snapshot: Snapshot };

  let { client, snapshot }: Props = $props();
  let message = $state("");
  let sending = $state(false);

  const allowed = $derived(snapshot.can.broadcast.allowed);
  const why = $derived(allowed ? undefined : codeWords(snapshot.can.broadcast.reason ?? "denied"));

  /** The original app's three warnings, word for word. */
  const warnings = [
    { label: "10 min", message: "Server restarting in 10 minutes — wrap it up!" },
    { label: "5 min", message: "Server restarting in 5 minutes." },
    { label: "1 min", message: "Server restarting in 1 minute — log out safely!" },
  ];
  const checking = $derived(snapshot.build.checking_try !== null);

  async function say(text: string, ok: string): Promise<boolean> {
    sending = true;
    const said = await run(() => client.call("broadcast", { message: text }), { ok });
    sending = false;
    return said !== undefined;
  }

  async function send() {
    if (await say(message, "Broadcast sent")) message = "";
  }
</script>

<!-- The original's shape (`ServerPanel.svelte` at `pz-frozen`, the user's screenshot, 2026-11-23),
     titled "Quick and Scheduled Actions" now the schedule has joined it (amendment of 2026-12-25). -->
<Panel title="Quick and Scheduled Actions">
  <div class={quickActions}>
    <Button size="sm" disabled={checking} title={checking ? "A check is under way" : "Asks Steam whether the server or a Workshop mod has an update; nothing is downloaded"} onclick={() => void run(() => client.call("check_updates", {}), { ok: "Checking Steam for server and mod updates" })}><Icon name="restart" />{checking ? "Checking mods…" : "Check for mod updates"}</Button>
    <div class={quickRow}>
      <input
        class={textInput}
        aria-label="Broadcast a message to players"
        placeholder="Broadcast a message to players…"
        disabled={!allowed || sending}
        bind:value={message}
        onkeydown={(event) => {
          if (event.key === "Enter" && message.trim() !== "") void send();
        }}
      />
      <Button size="sm" disabled={!allowed || sending || message.trim() === ""} title={why} onclick={() => void send()}>Send</Button>
    </div>
    <div class={quickRow}>
      <span class={quickLabel}>Restart warning</span>
      {#each warnings as warning (warning.label)}
        <Button size="sm" disabled={!allowed || sending} title={why ?? warning.message} onclick={() => void say(warning.message, `${warning.label} warning broadcast`)}>{warning.label}</Button>
      {/each}
    </div>
    {#if !allowed}<p class={hint}>Broadcasts need RCON enabled and the server running (the mod check works anytime).</p>{/if}
    <ScheduledActions {client} {snapshot} />
  </div>
</Panel>
