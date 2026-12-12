<!-- After a save the server can't take while it runs: Restart now, or Later (`conan-config.md`, A7
     opening of 2026-11-19). A restart is greyed only by the Overwatch's `can.restart`; the queued edits
     go in between its stop and its start. -->
<script lang="ts">
  import type { OverwatchClient } from "@mosaic/ui/client.ts";
  import Button from "@mosaic/ui/components/Button.svelte";
  import { codeWords } from "@mosaic/ui/format.ts";
  import { run } from "@mosaic/ui/run.ts";
  import { formPrompt, spacer } from "@mosaic/ui/theme/base.css.ts";

  import type { Methods } from "../../bindings/Methods";
  import type { Snapshot } from "../../bindings/Snapshot";

  type Props = { client: OverwatchClient<Methods, Snapshot>; snapshot: Snapshot; onclose: () => void };

  let { client, snapshot, onclose }: Props = $props();

  async function restartNow() {
    onclose();
    await run(() => client.call("restart", {}), { ok: "Restart requested: the changes go in between its stop and its start" });
  }
</script>

<div class={formPrompt}>
  <span>Saved. These changes apply at the next stop, or after a restart.</span>
  <span class={spacer}></span>
  <Button size="sm" onclick={onclose}>Later</Button>
  <Button size="sm" variant="primary" disabled={!snapshot.can.restart.allowed} title={snapshot.can.restart.allowed ? undefined : codeWords(snapshot.can.restart.reason ?? "denied")} onclick={() => void restartNow()}>Restart now</Button>
</div>
