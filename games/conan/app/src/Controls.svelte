<!-- The window's controls. Each is greyed only by the Overwatch's `can` flag, with the flag's reason
     on hover (`CLAUDE.md` §6.4); the Overwatch enforces every request regardless. Force asks first,
     naming the exact process it would end (`gui-plumbing.md`, amendment of 2026-11-17, item 3). -->
<script lang="ts">
  import type { OverwatchClient } from "@mosaic/ui/client.ts";
  import Button from "@mosaic/ui/components/Button.svelte";
  import Confirm from "@mosaic/ui/components/Confirm.svelte";
  import { codeWords } from "@mosaic/ui/format.ts";
  import { run } from "@mosaic/ui/run.ts";
  import { buttonGroup, vrule } from "@mosaic/ui/theme/base.css.ts";

  import type { Methods } from "../../bindings/Methods";
  import type { Permission } from "../../bindings/Permission";
  import type { Snapshot } from "../../bindings/Snapshot";

  type Props = {
    client: OverwatchClient<Methods, Snapshot>;
    snapshot: Snapshot;
    /** Told each operation this window asked for, so its outcome can be said when it ends. */
    asked: (opId: string) => void;
  };

  let { client, snapshot, asked }: Props = $props();
  /** The process the force dialog names, fixed when it opens: the request names that one, and
   * the Overwatch refuses it if the server running by then is another (`force_target_changed`). */
  let target = $state<{ pid: number; created: string } | undefined>();

  const why = (permission: Permission) => (permission.allowed ? undefined : codeWords(permission.reason ?? "denied"));

  /** Asks for one of the operations that take nothing, and follows it to its outcome. */
  async function ask(method: "start" | "stop" | "restart", ok: string) {
    const answer = await run(() => client.call(method, {}), { ok });
    if (answer) asked(answer.op_id);
  }

  async function adopt() {
    const server = snapshot.server;
    if (!server) return;
    await run(() => client.call("adopt", { pid: server.pid, created: server.created }), { ok: "Adopted: Mosaic manages this server now" });
  }

  function askForce() {
    const server = snapshot.server;
    target = server ? { pid: server.pid, created: server.created } : undefined;
  }

  async function force() {
    const named = target;
    target = undefined;
    if (!named) return;
    const answer = await run(() => client.call("force_stop", named), { ok: "Force requested" });
    if (answer) asked(answer.op_id);
  }

  const forceText = $derived(
    target
      ? `This ends the server process ${target.pid} (started ${target.created}) at once, without letting it save. The run always ends unverified, and the world is checked at the next start.`
      : "",
  );
</script>

<div class={buttonGroup}>
  {#if snapshot.state === "foreign"}
    <Button variant="primary" disabled={!snapshot.can.adopt.allowed} title={why(snapshot.can.adopt)} onclick={adopt}>Adopt</Button>
    <span class={vrule}></span>
  {/if}
  <Button variant="success" disabled={!snapshot.can.start.allowed} title={why(snapshot.can.start)} onclick={() => ask("start", "Start requested")}>Start</Button>
  <Button disabled={!snapshot.can.restart.allowed} title={why(snapshot.can.restart)} onclick={() => ask("restart", "Restart requested: it starts again once its stop is verified")}>Restart</Button>
  <Button disabled={!snapshot.can.stop.allowed} title={why(snapshot.can.stop)} onclick={() => ask("stop", "Stop requested: the server saves and exits in its own time")}>Stop</Button>
  <span class={vrule}></span>
  <Button variant="danger" disabled={!snapshot.can.force_stop.allowed} title={why(snapshot.can.force_stop)} onclick={askForce}>Force</Button>
</div>

<Confirm open={target !== undefined} title="Force the server to end?" text={forceText} confirm="Force it" onconfirm={force} oncancel={() => (target = undefined)} />
