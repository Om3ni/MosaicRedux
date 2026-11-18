// Conan's colouring of the shared look (`gui-plumbing.md` §6): the old Mosaic `app.css` values,
// unchanged, filling the theme contract. This is the one home of Conan's colours; nothing else
// in the window names one.
import { createGlobalTheme } from "@vanilla-extract/css";

import { vars } from "@mosaic/ui/theme/contract.css.ts";

const ember = "255,122,69";
const green = "63,185,80";
const amber = "227,179,65";
const red = "240,86,63";
const blue = "74,158,255";

/** A state colour with its tints, from the old file's values. */
function tone(base: string, rgb: string, glow: number, edge: number, onGlow: string) {
  return {
    base,
    glow: `rgba(${rgb},${glow})`,
    edge: `rgba(${rgb},${edge})`,
    onGlow,
    pulse: `rgba(${rgb},.5)`,
    pulseFaded: `rgba(${rgb},0)`,
  };
}

createGlobalTheme(":root", vars, {
  surface: {
    bg: "#0e1014",
    bg2: "#14171d",
    bg3: "#1b1f27",
    bgHover: "#20252e",
    border: "#272d38",
    borderSoft: "#1e232c",
    borderHover: "#36404e",
    raised: "#1c212a",
    consoleBg: "#0a0c0f",
    scrim: "rgba(8,10,13,.9)",
    scrollThumb: "#2a313d",
    scrollThumbHover: "#38414f",
  },
  text: {
    text: "#e7e9ee",
    textDim: "#9aa3b2",
    textFaint: "#626b7a",
    consoleText: "#c7ccd4",
  },
  accent: {
    accent: "#ff7a45",
    accent2: "#e8602a",
    accentDim: "#c2511f",
    accentGlow: `rgba(${ember},.16)`,
    onAccent: "#1c0f07",
    onAccentGlow: "#ffd0b8",
    accentShadow: "rgba(232,96,42,.28)",
  },
  ok: tone("#3fb950", green, 0.16, 0.4, "#b6f0bf"),
  warn: tone("#e3b341", amber, 0.14, 0.45, "#f4d98a"),
  danger: tone("#f0563f", red, 0.12, 0.4, "#ffb3a6"),
  info: tone("#4a9eff", blue, 0.12, 0.4, "#bcdcff"),
  font: {
    sans: `"Inter", system-ui, -apple-system, "Segoe UI", Roboto, sans-serif`,
    mono: `ui-monospace, "JetBrains Mono", "Cascadia Code", "SF Mono", Consolas, monospace`,
  },
  shape: {
    radius: "12px",
    radiusSm: "9px",
  },
  effect: {
    header: `radial-gradient(120% 180% at 0% 0%, rgba(${ember},.10), transparent 55%), linear-gradient(180deg, #161a21, #121519)`,
    emblem: "linear-gradient(150deg, #ff7a45, #c2511f)",
    emblemShadow: "0 4px 14px rgba(232,96,42,.35), inset 0 1px 0 rgba(255,255,255,.25)",
    menuShadow: "0 16px 40px rgba(0,0,0,.5)",
    toastShadow: "0 10px 30px rgba(0,0,0,.45)",
    dialogShadow: "0 24px 60px rgba(0,0,0,.55)",
  },
});
