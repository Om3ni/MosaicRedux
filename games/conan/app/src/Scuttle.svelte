<!-- The scuttle's confirm, opened from the rail or the stall question (`conan-lifecycle.md`,
     amendment of 2026-11-21, items 1, 3 and 4). It names the exact process, fixed when it opened:
     the request names that one, and the Overwatch refuses it if the server running by then is
     another (`force_target_changed`). -->
<script lang="ts" module>
  export type ScuttleTarget = { pid: number; created: string };
</script>

<script lang="ts">
  import type { OverwatchClient } from "@mosaic/ui/client.ts";
  import Confirm from "@mosaic/ui/components/Confirm.svelte";
  import { run } from "@mosaic/ui/run.ts";

  import type { Methods } from "../../bindings/Methods";
  import type { Snapshot } from "../../bindings/Snapshot";

  type Props = {
    client: OverwatchClient<Methods, Snapshot>;
    target: ScuttleTarget | undefined;
    /** Told the operation, so its outcome can be said when it ends. */
    asked: (opId: string) => void;
    onclose: () => void;
  };

  let { client, target, asked, onclose }: Props = $props();

  async function scuttle() {
    const named = target;
    onclose();
    if (!named) return;
    const answer = await run(() => client.call("scuttle", { pid: named.pid, created: named.created }), { ok: "Scuttle requested" });
    if (answer) asked(answer.op_id);
  }

  const text = $derived(
    target
      ? `This ends the server process ${target.pid} (started ${target.created}) at once, whatever it's doing, a save under way included, so it saves nothing more. It doesn't take back what the server has already written. Afterwards the worlds from before it are listed, to restore one if a clean one exists. The run ends unverified.`
      : "",
  );
</script>

<Confirm open={target !== undefined} title="Scuttle the server?" {text} confirm="Scuttle it" onconfirm={scuttle} oncancel={onclose} />
