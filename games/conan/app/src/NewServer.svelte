<!-- Set up a new server (`build-plan.md`, amendment of 2026-12-24, decided points 1 to 3): the
     branch, Enhanced by default, then an empty folder chosen in Windows' own dialog. The shell
     starts an Overwatch that lays the folder and refuses one that isn't empty; the download is
     then asked of that Overwatch. Escape cancels. -->
<script lang="ts">
  import Button from "@mosaic/ui/components/Button.svelte";
  import { run } from "@mosaic/ui/run.ts";
  import { buttonGroup, dialog, dialogFoot, dialogHead, dialogText, dialogTitle, scrim } from "@mosaic/ui/theme/base.css.ts";

  import { newInstall } from "./transport.ts";

  type Props = { open: boolean; onadded: (id: string) => void; onclose: () => void };

  let { open, onadded, onclose }: Props = $props();
  let branch = $state<"enhanced" | "legacy">("enhanced");
  let busy = $state(false);
  const id = $props.id();

  async function choose() {
    busy = true;
    const added = await run(() => newInstall(branch), { ok: "The folder is laid; its Overwatch downloads the server next" });
    busy = false;
    if (added) onadded(added);
  }
</script>

<svelte:window onkeydown={(event) => open && !busy && event.key === "Escape" && onclose()} />

{#if open}
  <div class={scrim}>
    <div class={dialog} role="dialog" aria-modal="true" aria-labelledby="{id}-title">
      <div class={dialogHead}><h2 class={dialogTitle} id="{id}-title">Set up a new server</h2></div>
      <p class={dialogText}>Mosaic's own SteamCMD downloads the Conan Exiles dedicated server into an empty folder you choose. A folder that holds anything is refused. Your game client is Enhanced unless you've switched it.</p>
      <div class={buttonGroup} style:margin-bottom="16px">
        <Button variant={branch === "enhanced" ? "primary" : "plain"} onclick={() => (branch = "enhanced")}>Enhanced</Button>
        <Button variant={branch === "legacy" ? "primary" : "plain"} onclick={() => (branch = "legacy")}>Legacy</Button>
      </div>
      <div class={dialogFoot}>
        <Button variant="primary" disabled={busy} onclick={() => void choose()}>Choose an empty folder…</Button>
        <Button disabled={busy} onclick={onclose} autofocus>Cancel</Button>
      </div>
    </div>
  </div>
{/if}
