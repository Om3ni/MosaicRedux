<!-- The window's controls, in the original's order (the user, 2026-11-23): Start · Stop · Restart, then
     Update apart and lit. Each is greyed only by the Overwatch's `can` flag, with the flag's reason
     on hover (`CLAUDE.md` §6.4); the Overwatch enforces every request regardless. Scuttle isn't
     here: it sits at the foot of the rail (`conan-lifecycle.md`, amendment of 2026-11-21). -->
<script lang="ts">
  import type { OverwatchClient } from "@mosaic/ui/client.ts";
  import Button from "@mosaic/ui/components/Button.svelte";
  import Icon from "@mosaic/ui/components/Icon.svelte";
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
    /** A start or a restart was taken: the window shows its console, as the original did. */
    starting: () => void;
  };

  let { client, snapshot, asked, starting }: Props = $props();
  const why = (permission: Permission) => (permission.allowed ? undefined : codeWords(permission.reason ?? "denied"));

  /** Asks for one of the operations that take nothing, and follows it to its outcome. */
  async function ask(method: "start" | "stop" | "restart" | "update", ok: string) {
    const answer = await run(() => client.call(method, {}), { ok });
    if (answer) asked(answer.op_id);
    if (answer && (method === "start" || method === "restart")) starting();
  }

  async function adopt() {
    const server = snapshot.server;
    if (!server) return;
    await run(() => client.call("adopt", { pid: server.pid, created: server.created }), { ok: "Adopted: Mosaic manages this server now" });
  }

</script>

<div class={buttonGroup}>
  {#if snapshot.state === "foreign"}
    <Button variant="primary" disabled={!snapshot.can.adopt.allowed} title={why(snapshot.can.adopt)} onclick={adopt}>Adopt</Button>
    <span class={vrule}></span>
  {/if}
  <Button variant="success" disabled={!snapshot.can.start.allowed} title={why(snapshot.can.start)} onclick={() => ask("start", "Start requested")}><Icon name="start" />Start</Button>
  <Button disabled={!snapshot.can.stop.allowed} title={why(snapshot.can.stop)} onclick={() => ask("stop", "Stop requested: the server saves and exits in its own time")}><Icon name="stop" />Stop</Button>
  <Button disabled={!snapshot.can.restart.allowed} title={why(snapshot.can.restart)} onclick={() => ask("restart", "Restart requested: it starts again once its stop is verified")}><Icon name="restart" />Restart</Button>
  <span class={vrule}></span>
  <Button variant="primary" disabled={!snapshot.can.update.allowed} title={why(snapshot.can.update) ?? "Update the server and its Workshop mods, without starting it"} onclick={() => ask("update", "Update requested: checking Steam first")}><Icon name="update" />Update</Button>
</div>
