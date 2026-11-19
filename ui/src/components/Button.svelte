<!-- A button in the shared look. A window greys one only by the Overwatch's `can` flag, and puts
     the flag's reason in `title`; it never decides on its own (`CLAUDE.md` §6.4). -->
<script lang="ts">
  import type { Snippet } from "svelte";

  import { button, buttonSize, buttonVariant, type ButtonVariant } from "../theme/base.css.ts";

  type Props = {
    variant?: ButtonVariant;
    size?: "md" | "sm";
    disabled?: boolean;
    /** Shown on hover: for a denied control, why the Overwatch denies it. */
    title?: string;
    onclick: () => void;
    /** Takes the focus when it appears: a dialog's safe choice (`ui-spec.md` §5.5). */
    autofocus?: boolean;
    children: Snippet;
  };

  let { variant = "plain", size = "md", disabled = false, title, onclick, autofocus = false, children }: Props = $props();
</script>

<!-- svelte-ignore a11y_autofocus: only a dialog's chosen button asks for it, as the spec says. -->
<button type="button" class={[button, buttonVariant[variant], buttonSize[size]]} {disabled} {title} {onclick} {autofocus}>
  {@render children()}
</button>
