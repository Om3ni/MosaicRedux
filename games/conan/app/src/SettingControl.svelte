<!-- One setting's control, drawn from its row as the Overwatch gives it (`SheetRow.control`): a box, a
     switch, a list with the catalogue's labels, or a password box with its eye and copy. The same on
     Home and on the Settings screen; only its width differs (`fit`). What's typed goes to the drafts,
     never into a copy of the setting. -->
<script lang="ts">
  import IconButton from "@mosaic/ui/components/IconButton.svelte";
  import Switch from "@mosaic/ui/components/Switch.svelte";
  import { buttonGroup, formInput, formSelect, sheetInput, sheetNumber } from "@mosaic/ui/theme/base.css.ts";

  import type { SheetRow } from "../../bindings/SheetRow";
  import { type Drafts, truth } from "./drafts.svelte.ts";
  import { type Keyring, whichOf } from "./keyring.svelte.ts";

  type Props = {
    row: SheetRow;
    drafts: Drafts;
    keyring: Keyring;
    disabled: boolean;
    /** "sheet": the Settings screen's set widths; "form": Home's full-width boxes. */
    fit: "sheet" | "form";
    /** What an empty password box says when none is set. */
    none?: string;
  };

  let { row, drafts, keyring, disabled, fit, none = "none set" }: Props = $props();

  const control = $derived(row.control);
  const value = $derived(drafts.valueOf(row));
  const which = $derived(whichOf(row.facts.setting));
  const name = $derived(row.label.toLowerCase());
  const textWidth = $derived(fit === "sheet" ? sheetInput : undefined);
  const numberWidth = $derived(fit === "sheet" ? sheetNumber : undefined);
</script>

{#if control.kind === "switch"}
  <Switch label={row.label} {disabled} bind:checked={() => truth(value), (on) => drafts.edit(row, on ? "True" : "False")} />
{:else if control.kind === "choice"}
  <select class={[formSelect, textWidth]} {disabled} {value} aria-label={row.label} onchange={(event) => drafts.edit(row, event.currentTarget.value)}>
    {#if value === ""}<option value="">(not set)</option>{/if}
    {#each control.options as option (option.value)}<option value={option.value}>{option.label}</option>{/each}
    {#if value !== "" && !control.options.some((option) => option.value === value)}<option {value}>{value} (as the file holds it)</option>{/if}
  </select>
{:else if control.kind === "secret"}
  <div class={buttonGroup}>
    <input
      class={[formInput, textWidth]}
      type={which && keyring.unhidden[which] ? "text" : "password"}
      aria-label={row.label}
      autocomplete="off"
      spellcheck="false"
      placeholder={which ? keyring.shown(which, row.facts.set, none) : row.facts.set ? "set" : none}
      disabled={disabled || drafts.emptied(row)}
      {value}
      oninput={(event) => drafts.edit(row, event.currentTarget.value)}
    />
    {#if which}
      <IconButton icon={keyring.unhidden[which] ? "hide" : "show"} label={`${keyring.unhidden[which] ? "Hide" : "Show"} the ${name}`} onclick={() => void keyring.eye(which)} />
      <IconButton icon="copy" label={`Copy the ${name}`} disabled={!row.facts.set} onclick={() => void keyring.copy(which, name)} />
    {/if}
  </div>
{:else if control.kind === "clock"}
  <!-- A time of day as the Overwatch shows it, HH:MM; the box draws it in the system's own clock. -->
  <input class={[formInput, numberWidth]} type="time" aria-label={row.label} {disabled} {value} onchange={(event) => drafts.edit(row, event.currentTarget.value)} />
{:else}
  <input
    class={[formInput, control.kind === "text" ? textWidth : numberWidth]}
    inputmode={control.kind === "text" ? "text" : control.kind === "decimal" ? "decimal" : "numeric"}
    aria-label={row.label}
    placeholder={control.kind === "whole" ? `${control.min} to ${control.max}` : row.facts.value === null ? "not set" : undefined}
    {disabled}
    {value}
    oninput={(event) => drafts.edit(row, event.currentTarget.value)}
  />
{/if}
