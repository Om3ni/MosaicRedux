// The theme contract (`gui-plumbing.md` §6): every token the shared look reads, with no value
// of its own. Each app fills it once, in its own `theme.css.ts`; that file is the one home of
// its colours. Nothing under `ui/` holds a colour (`check-layers`).
import { createThemeContract } from "@vanilla-extract/css";

/** A state colour, with what's drawn on and around it. */
const tone = {
  /** The colour itself: a dot, an icon, a light. */
  base: null,
  /** A soft fill behind text in this tone. */
  glow: null,
  /** A border in this tone. */
  edge: null,
  /** Text on `glow`. */
  onGlow: null,
  /** A pulse ring's colour at its start, and fully faded at its end. */
  pulse: null,
  pulseFaded: null,
};

export const vars = createThemeContract({
  surface: {
    bg: null,
    bg2: null,
    bg3: null,
    bgHover: null,
    border: null,
    borderSoft: null,
    /** A border under the pointer. */
    borderHover: null,
    /** Menus and toasts, raised above the panels. */
    raised: null,
    consoleBg: null,
    /** The dim fill behind a dialog. No `backdrop-filter`: WebView2 flashes white with it. */
    scrim: null,
    scrollThumb: null,
    scrollThumbHover: null,
  },
  text: {
    text: null,
    textDim: null,
    textFaint: null,
    consoleText: null,
  },
  accent: {
    accent: null,
    accent2: null,
    accentDim: null,
    accentGlow: null,
    /** Text on a primary button. */
    onAccent: null,
    /** Text on an accent tint. */
    onAccentGlow: null,
    /** The glow under a primary button. */
    accentShadow: null,
  },
  ok: tone,
  warn: tone,
  danger: tone,
  info: tone,
  font: {
    sans: null,
    mono: null,
  },
  shape: {
    radius: null,
    radiusSm: null,
  },
  effect: {
    /** The header's accent-tinted background. */
    header: null,
    /** The brand emblem's fill and its shadow. */
    emblem: null,
    emblemShadow: null,
    /** Shadows under a menu, a toast and a dialog. */
    menuShadow: null,
    toastShadow: null,
    dialogShadow: null,
  },
});
