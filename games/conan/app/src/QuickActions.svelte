<!-- Home's Quick actions, as the original app has them (`ui-spec.md`, Home's amendment of 2026-11-19,
     later; the user, 2026-11-22): check for mod updates; a broadcast to everyone on the server, and
     the 10, 5 and 1 minute restart warnings, through RCON (`conan-rcon.md`, decision 6). The
     warnings' words are the original's. Broadcasts are greyed only by the Overwatch's
     `can.broadcast`; schedules' own warnings (A9) use the same call. Launching the game client waits
     (`conan-dev-workflow.md`, decision 6). -->
<script lang="ts">
  import type { OverwatchClient } from "@mosaic/ui/client.ts";
  import Button from "@mosaic/ui/components/Button.svelte";
  import Panel from "@mosaic/ui/components/Panel.svelte";
  import { codeWords } from "@mosaic/ui/format.ts";
  import { run } from "@mosaic/ui/run.ts";
  import { buttonGroup, hint, textInput } from "@mosaic/ui/theme/base.css.ts";

  import type { Methods } from "../../bindings/Methods";
  import type { Snapshot } from "../../bindings/Snapshot";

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

  async function check() {
    await run(() => client.call("check_updates", {}), { ok: "Checking Steam for server and mod updates" });
  }
</script>

<Panel title="Quick actions">
  <div class={buttonGroup}>
    <Button disabled={checking} title={checking ? "A check is under way" : "Asks Steam whether the server or a Workshop mod has an update; nothing is downloaded"} onclick={() => void check()}>Check for mod updates</Button>
  </div>
  <div class={buttonGroup}>
    <input
      class={textInput}
      aria-label="A message to everyone on the server"
      placeholder="A message to everyone on the server"
      disabled={!allowed || sending}
      bind:value={message}
      onkeydown={(event) => {
        if (event.key === "Enter" && message.trim() !== "") void send();
      }}
    />
    <Button disabled={!allowed || sending || message.trim() === ""} title={why} onclick={() => void send()}>Broadcast</Button>
  </div>
  <div class={buttonGroup}>
    <span class={hint}>Restart warning</span>
    {#each warnings as warning (warning.label)}
      <Button size="sm" disabled={!allowed || sending} title={why ?? warning.message} onclick={() => void say(warning.message, `${warning.label} warning broadcast`)}>{warning.label}</Button>
    {/each}
  </div>
  {#if !allowed}<p class={hint}>Broadcast needs RCON on and the server running ({why}).</p>{/if}
</Panel>
