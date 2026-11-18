// The shared look (`gui-plumbing.md` §5–6): the old Mosaic `app.css`, rule for rule, with every
// colour read from the theme contract. Only what a window needs so far is here (slice 5.1);
// the rest of the old file arrives with the screens that use it.
import { globalStyle, keyframes, style, styleVariants } from "@vanilla-extract/css";

import { vars } from "./contract.css.ts";
import type { Tone } from "./tones.ts";

// ---- the page --------------------------------------------------------------------------

globalStyle("*", { boxSizing: "border-box" });
globalStyle("html, body", { height: "100%" });
globalStyle("body", {
  margin: 0,
  fontFamily: vars.font.sans,
  color: vars.text.text,
  background: vars.surface.bg,
  fontSize: "14px",
  lineHeight: 1.45,
  WebkitFontSmoothing: "antialiased",
  overflow: "hidden",
});
globalStyle("::selection", { background: vars.accent.accentGlow });
globalStyle("*::-webkit-scrollbar", { width: "10px", height: "10px" });
globalStyle("*::-webkit-scrollbar-track", { background: "transparent" });
globalStyle("*::-webkit-scrollbar-thumb", {
  background: vars.surface.scrollThumb,
  borderRadius: "6px",
  border: `2px solid ${vars.surface.bg2}`,
});
globalStyle("*::-webkit-scrollbar-thumb:hover", { background: vars.surface.scrollThumbHover });

export const app = style({ display: "flex", flexDirection: "column", height: "100vh" });
export const spacer = style({ flex: "1 1 auto" });
export const hint = style({ fontSize: "11px", color: vars.text.textFaint });

/** The page below the header: a wide column and a narrow one, scrolling together. */
export const columns = style({
  flex: "1 1 auto",
  minHeight: 0,
  overflowY: "auto",
  display: "grid",
  gridTemplateColumns: "minmax(0, 1.5fr) minmax(0, 1fr)",
  gap: "14px",
  padding: "14px",
  alignItems: "start",
});
/** Panels one above another. */
export const stack = style({ display: "flex", flexDirection: "column", gap: "14px", minWidth: 0 });

/** The thin strip along the window's foot. */
export const statusStrip = style({
  flex: "0 0 auto",
  display: "flex",
  alignItems: "center",
  gap: "14px",
  padding: "6px 16px",
  height: "30px",
  fontSize: "11.5px",
  color: vars.text.textFaint,
  background: vars.surface.bg2,
  borderTop: `1px solid ${vars.surface.border}`,
});
export const stripMono = style({ fontFamily: vars.font.mono });

// ---- the header ------------------------------------------------------------------------

export const topbar = style({
  flex: "0 0 auto",
  display: "flex",
  alignItems: "center",
  gap: "18px",
  padding: "0 18px",
  height: "62px",
  background: vars.effect.header,
  borderBottom: `1px solid ${vars.surface.border}`,
  zIndex: 30,
});
export const brand = style({ display: "flex", alignItems: "center", gap: "11px", width: "210px", flex: "0 0 auto" });
export const emblem = style({
  width: "34px",
  height: "34px",
  borderRadius: "9px",
  display: "grid",
  placeItems: "center",
  background: vars.effect.emblem,
  boxShadow: vars.effect.emblemShadow,
  color: vars.accent.onAccent,
});
export const brandTitle = style({ fontWeight: 650, letterSpacing: ".2px", fontSize: "15px" });
export const brandSub = style({ fontSize: "11px", color: vars.text.textFaint, marginTop: "-2px", whiteSpace: "nowrap" });

// ---- the status pill -------------------------------------------------------------------

type Lit = Exclude<Tone, "quiet">;

const pulse = (tone: Lit) =>
  keyframes({
    "0%": { boxShadow: `0 0 0 0 ${vars[tone].pulse}` },
    "70%": { boxShadow: `0 0 0 7px ${vars[tone].pulseFaded}` },
    "100%": { boxShadow: `0 0 0 0 ${vars[tone].pulseFaded}` },
  });
const pulses = { ok: pulse("ok"), warn: pulse("warn"), danger: pulse("danger"), info: pulse("info") };
/** How fast each tone's dot pulses: running is calm, starting is quick. */
const beat: Record<Lit, string> = { ok: "1.8s", warn: "1.4s", danger: "1.4s", info: "1s" };

export const pill = style({
  display: "inline-flex",
  alignItems: "center",
  gap: "9px",
  padding: "7px 14px 7px 11px",
  borderRadius: "999px",
  fontWeight: 600,
  fontSize: "12.5px",
  letterSpacing: ".3px",
  border: `1px solid ${vars.surface.border}`,
  background: vars.surface.bg3,
  userSelect: "none",
  flex: "0 0 auto",
  whiteSpace: "nowrap",
});
const litPill = (tone: Lit) => ({ color: vars[tone].onGlow, borderColor: vars[tone].edge, background: vars[tone].glow });
export const pillTone = styleVariants({
  ok: litPill("ok"),
  warn: litPill("warn"),
  danger: litPill("danger"),
  info: litPill("info"),
  quiet: { color: vars.text.textDim },
});
export const pillDot = style({ width: "9px", height: "9px", borderRadius: "50%", background: vars.text.textFaint });
const litDot = (tone: Lit) => ({ background: vars[tone].base });
export const pillDotTone = styleVariants({
  ok: litDot("ok"),
  warn: litDot("warn"),
  danger: litDot("danger"),
  info: litDot("info"),
  quiet: {},
});
const pulsing = (tone: Lit) => ({ animation: `${pulses[tone]} ${beat[tone]} infinite` });
/** A dot that pulses: something is happening now. */
export const pillDotPulse = styleVariants({
  ok: pulsing("ok"),
  warn: pulsing("warn"),
  danger: pulsing("danger"),
  info: pulsing("info"),
  quiet: {},
});
export const pillMeta = style({ color: vars.text.textFaint, fontWeight: 500, fontSize: "11px", marginLeft: "4px" });

// ---- buttons ---------------------------------------------------------------------------

export const button = style({
  display: "inline-flex",
  alignItems: "center",
  gap: "7px",
  height: "36px",
  padding: "0 14px",
  borderRadius: vars.shape.radiusSm,
  border: `1px solid ${vars.surface.border}`,
  background: vars.surface.bg3,
  color: vars.text.text,
  fontFamily: "inherit",
  fontSize: "13px",
  fontWeight: 550,
  cursor: "pointer",
  transition: "background .14s, border-color .14s, transform .05s, opacity .14s",
  whiteSpace: "nowrap",
  selectors: {
    "&:hover": { background: vars.surface.bgHover, borderColor: vars.surface.borderHover },
    "&:active": { transform: "translateY(1px)" },
    "&:disabled": { opacity: 0.42, cursor: "not-allowed" },
  },
});
export type ButtonVariant = "plain" | "primary" | "success" | "danger";
export const buttonVariant = styleVariants({
  plain: {},
  primary: {
    background: `linear-gradient(180deg, ${vars.accent.accent}, ${vars.accent.accent2})`,
    borderColor: vars.accent.accentDim,
    color: vars.accent.onAccent,
    fontWeight: 650,
    boxShadow: `0 3px 12px ${vars.accent.accentShadow}`,
    selectors: {
      "&:hover": {
        background: `linear-gradient(180deg, ${vars.accent.accent}, ${vars.accent.accent2})`,
        borderColor: vars.accent.accentDim,
        filter: "brightness(1.06)",
      },
    },
  },
  success: {
    color: vars.ok.onGlow,
    borderColor: vars.ok.edge,
    selectors: { "&:hover": { background: vars.ok.glow, borderColor: vars.ok.edge } },
  },
  danger: {
    selectors: { "&:hover": { background: vars.danger.glow, borderColor: vars.danger.edge, color: vars.danger.onGlow } },
  },
});
export const buttonSize = styleVariants({
  md: {},
  sm: { height: "30px", padding: "0 10px", fontSize: "12.5px" },
});
export const buttonGroup = style({ display: "inline-flex", gap: "8px", alignItems: "center", flex: "0 0 auto" });
export const vrule = style({ width: "1px", height: "28px", background: vars.surface.border, margin: "0 4px" });

// ---- panels ----------------------------------------------------------------------------

export const panel = style({
  background: vars.surface.bg2,
  border: `1px solid ${vars.surface.border}`,
  borderRadius: vars.shape.radius,
  display: "flex",
  flexDirection: "column",
  minHeight: 0,
  overflow: "hidden",
});
export const panelHead = style({
  flex: "0 0 auto",
  display: "flex",
  alignItems: "center",
  gap: "10px",
  padding: "12px 14px",
  borderBottom: `1px solid ${vars.surface.borderSoft}`,
});
export const panelTitle = style({ margin: 0, fontSize: "14px", fontWeight: 650, letterSpacing: ".2px" });
export const badge = style({
  fontFamily: vars.font.mono,
  fontSize: "12px",
  fontWeight: 600,
  padding: "2px 8px",
  borderRadius: "7px",
  background: vars.surface.bg3,
  color: vars.text.textDim,
  border: `1px solid ${vars.surface.border}`,
});
export const muted = style({ color: vars.text.textFaint, fontSize: "12.5px" });
export const panelBody = style({ padding: "12px 14px", display: "flex", flexDirection: "column", gap: "10px" });
export const panelFoot = style({
  flex: "0 0 auto",
  display: "flex",
  flexWrap: "wrap",
  alignItems: "center",
  gap: "10px",
  padding: "10px 14px",
  borderTop: `1px solid ${vars.surface.borderSoft}`,
});

// ---- facts: a grid of named values -----------------------------------------------------

export const facts = style({ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "1px", background: vars.surface.borderSoft, margin: 0 });
export const fact = style({
  background: vars.surface.bg2,
  padding: "12px 14px",
  minWidth: 0,
  // A last fact alone on its row takes the whole row, rather than leave half of it empty.
  selectors: { "&:last-child:nth-child(odd)": { gridColumn: "1 / -1" } },
});
export const factKey = style({
  fontSize: "10.5px",
  textTransform: "uppercase",
  letterSpacing: ".7px",
  color: vars.text.textFaint,
  fontWeight: 600,
});
export const factValue = style({ fontSize: "14px", margin: "3px 0 0", fontWeight: 550, overflowWrap: "anywhere" });
export const factValueMono = style({ fontFamily: vars.font.mono, fontSize: "13px" });

// ---- empty and waiting states ----------------------------------------------------------

export const placeholder = style({
  flex: "1 1 auto",
  display: "flex",
  flexDirection: "column",
  alignItems: "center",
  justifyContent: "center",
  gap: "8px",
  color: vars.text.textFaint,
  textAlign: "center",
  padding: "40px",
});
export const placeholderTitle = style({ fontSize: "16px", color: vars.text.textDim, fontWeight: 600 });

// ---- the picker: one of several, with a menu -------------------------------------------

export const picker = style({
  position: "relative",
  display: "flex",
  alignItems: "center",
  gap: "10px",
  height: "40px",
  padding: "0 11px",
  borderRadius: vars.shape.radiusSm,
  border: `1px solid ${vars.surface.border}`,
  background: vars.surface.bg3,
  color: vars.text.text,
  fontFamily: "inherit",
  cursor: "pointer",
  minWidth: "188px",
  maxWidth: "360px",
  width: "100%",
  textAlign: "left",
  selectors: {
    "&:hover": { borderColor: vars.surface.borderHover, background: vars.surface.bgHover },
    "&:focus-visible": { outline: "none", borderColor: vars.accent.accent, boxShadow: `0 0 0 3px ${vars.accent.accentGlow}` },
  },
});
export const pickerInfo = style({ lineHeight: 1.18, minWidth: 0, overflow: "hidden" });
const oneLine = { display: "block", whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" } as const;
export const pickerName = style({ ...oneLine, fontSize: "12.5px", fontWeight: 650 });
export const pickerDetail = style({ ...oneLine, fontSize: "10.5px", color: vars.text.textFaint });
export const pickerCaret = style({ width: "14px", height: "14px", color: vars.text.textFaint, marginLeft: "auto", flex: "0 0 auto" });
export const pickerWrap = style({ position: "relative", flex: "0 1 360px", minWidth: "188px" });
export const menu = style({
  position: "absolute",
  top: "46px",
  left: 0,
  minWidth: "300px",
  background: vars.surface.raised,
  border: `1px solid ${vars.surface.border}`,
  borderRadius: vars.shape.radius,
  boxShadow: vars.effect.menuShadow,
  padding: "6px",
  zIndex: 50,
});
export const menuItem = style({
  display: "flex",
  width: "100%",
  alignItems: "center",
  gap: "11px",
  padding: "9px 10px",
  borderRadius: vars.shape.radiusSm,
  border: "none",
  background: "transparent",
  color: vars.text.text,
  fontFamily: "inherit",
  textAlign: "left",
  cursor: "pointer",
  selectors: {
    "&:hover": { background: vars.surface.bg3 },
    "&:focus-visible": { outline: "none", background: vars.surface.bg3, boxShadow: `0 0 0 2px ${vars.accent.accentGlow} inset` },
  },
});
export const menuItemInfo = style({ minWidth: 0 });
export const menuName = style({ display: "block", fontSize: "13px", fontWeight: 560 });
export const menuDetail = style({ display: "block", fontSize: "10.5px", color: vars.text.textFaint, fontFamily: vars.font.mono, overflowWrap: "anywhere" });
export const menuCheck = style({ marginLeft: "auto", color: vars.accent.accent, width: "16px", height: "16px", flex: "0 0 auto" });
export const menuAdd = style({ color: vars.accent.accent, borderTop: `1px solid ${vars.surface.borderSoft}`, marginTop: "4px" });

// ---- dialogs ---------------------------------------------------------------------------

export const scrim = style({ position: "fixed", inset: 0, background: vars.surface.scrim, display: "grid", placeItems: "center", zIndex: 80 });
export const dialog = style({
  width: "min(440px, 92vw)",
  background: vars.surface.bg2,
  border: `1px solid ${vars.surface.border}`,
  borderRadius: vars.shape.radius,
  boxShadow: vars.effect.dialogShadow,
  padding: "18px",
});
export const dialogHead = style({ display: "flex", alignItems: "center", gap: "10px", marginBottom: "10px" });
export const dialogTitle = style({ margin: 0, fontSize: "15px" });
export const dialogText = style({ margin: "0 0 16px", fontSize: "13px", color: vars.text.textDim, lineHeight: 1.5 });
export const dialogFoot = style({ display: "flex", alignItems: "center", gap: "9px" });

// ---- toasts ----------------------------------------------------------------------------

const slideIn = keyframes({ from: { opacity: 0, transform: "translateX(20px)" } });

export const toasts = style({ position: "fixed", right: "16px", bottom: "40px", display: "flex", flexDirection: "column", gap: "9px", zIndex: 60 });
export const toast = style({
  display: "flex",
  alignItems: "center",
  gap: "10px",
  minWidth: "230px",
  maxWidth: "380px",
  padding: "11px 13px",
  borderRadius: vars.shape.radiusSm,
  background: vars.surface.raised,
  border: `1px solid ${vars.surface.border}`,
  boxShadow: vars.effect.toastShadow,
  animation: `${slideIn} .22s ease`,
  fontSize: "13px",
  color: vars.text.text,
});
export const toastTone = styleVariants({
  ok: { borderColor: vars.ok.edge },
  info: {},
  warn: { borderColor: vars.warn.edge },
  danger: { borderColor: vars.danger.edge },
});
export const toastIcon = style({ width: "18px", height: "18px", flex: "0 0 auto" });
export const toastIconTone = styleVariants({
  ok: { color: vars.ok.base },
  info: { color: vars.accent.accent },
  warn: { color: vars.warn.base },
  danger: { color: vars.danger.base },
});
export const toastText = style({ flex: "1 1 auto", minWidth: 0, overflowWrap: "anywhere" });
export const toastClose = style({
  flex: "0 0 auto",
  border: "none",
  background: "transparent",
  color: vars.text.textFaint,
  cursor: "pointer",
  fontFamily: "inherit",
  fontSize: "12px",
  padding: "2px 4px",
  borderRadius: "6px",
  selectors: { "&:hover": { color: vars.text.text, background: vars.surface.bg3 } },
});
