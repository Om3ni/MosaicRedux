<!-- The window's controls. Each is greyed only by the Overwatch's `can` flag, with the flag's reason
     on hover (`CLAUDE.md` §6.4); the Overwatch enforces every request regardless. Force and Scuttle
     ask first, naming the exact process they would end (`gui-plumbing.md`, amendment of 2026-11-17,
     item 3; `conan-lifecycle.md`, amendments of 2026-11-18, Scuttle). -->
<script lang="ts">
  import type { OverwatchClient } from "@mosaic/ui/client.ts";
  import Button from "@mosaic/ui/components/Button.svelte";
  import Confirm from "@mosaic/ui/components/Confirm.svelte";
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
  };

  let { client, snapshot, asked }: Props = $props();
  /** The process the force or scuttle dialog names, fixed when it opens: the request names that
   * one, and the Overwatch refuses it if the server running by then is another
   * (`force_target_changed`). */
  let target = $state<{ pid: number; created: string; scuttle: boolean } | undefined>();

  const why = (permission: Permission) => (permission.allowed ? undefined : codeWords(permission.reason ?? "denied"));

  /** Asks for one of the operations that take nothing, and follows it to its outcome. */
  async function ask(method: "start" | "stop" | "restart" | "update", ok: string) {
    const answer = await run(() => client.call(method, {}), { ok });
    if (answer) asked(answer.op_id);
  }

  async function adopt() {
    const server = snapshot.server;
    if (!server) return;
    await run(() => client.call("adopt", { pid: server.pid, created: server.created }), { ok: "Adopted: Mosaic manages this server now" });
  }

  function askToEnd(scuttle: boolean) {
    const server = snapshot.server;
    target = server ? { pid: server.pid, created: server.created, scuttle } : undefined;
  }

  async function end() {
    const named = target;
    target = undefined;
    if (!named) return;
    const process = { pid: named.pid, created: named.created };
    const answer = named.scuttle
      ? await run(() => client.call("scuttle", process), { ok: "Scuttle requested" })
      : await run(() => client.call("force_stop", process), { ok: "Force requested" });
    if (answer) asked(answer.op_id);
  }

  const endText = $derived.by(() => {
    if (!target) return "";
    const named = `the server process ${target.pid} (started ${target.created})`;
    return target.scuttle
      ? `This ends ${named} at once, whatever it's doing, a save under way included, so it saves nothing more. It doesn't take back what the server has already written. Afterwards the worlds from before it are listed, to restore one if a clean one exists. The run ends unverified.`
      : `This ends ${named} at once, without letting it save. The run always ends unverified, and the world is checked at the next start.`;
  });
</script>

<div class={buttonGroup}>
  {#if snapshot.state === "foreign"}
    <Button variant="primary" disabled={!snapshot.can.adopt.allowed} title={why(snapshot.can.adopt)} onclick={adopt}>Adopt</Button>
    <span class={vrule}></span>
  {/if}
  <Button variant="success" disabled={!snapshot.can.start.allowed} title={why(snapshot.can.start)} onclick={() => ask("start", "Start requested")}><Icon name="start" />Start</Button>
  <Button disabled={!snapshot.can.restart.allowed} title={why(snapshot.can.restart)} onclick={() => ask("restart", "Restart requested: it starts again once its stop is verified")}><Icon name="restart" />Restart</Button>
  <Button disabled={!snapshot.can.update.allowed} title={why(snapshot.can.update) ?? "Update the server and its Workshop mods, without starting it"} onclick={() => ask("update", "Update requested: checking Steam first")}><Icon name="update" />Update</Button>
  <Button disabled={!snapshot.can.stop.allowed} title={why(snapshot.can.stop)} onclick={() => ask("stop", "Stop requested: the server saves and exits in its own time")}><Icon name="stop" />Stop</Button>
  <span class={vrule}></span>
  <Button variant="danger" disabled={!snapshot.can.force_stop.allowed} title={why(snapshot.can.force_stop)} onclick={() => askToEnd(false)}>Force</Button>
  <Button variant="danger" disabled={!snapshot.can.scuttle.allowed} title={why(snapshot.can.scuttle)} onclick={() => askToEnd(true)}>Scuttle</Button>
</div>

<Confirm
  open={target !== undefined}
  title={target?.scuttle ? "Scuttle the server?" : "Force the server to end?"}
  text={endText}
  confirm={target?.scuttle ? "Scuttle it" : "Force it"}
  onconfirm={end}
  oncancel={() => (target = undefined)}
/>
