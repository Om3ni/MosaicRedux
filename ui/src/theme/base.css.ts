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
/** The state's word: uppercase, as PZ's pill has it ("STOPPED"; `ui-spec.md` §11 item 7). */
export const pillLabel = style({ textTransform: "uppercase" });
/** The pill's pending segment, after its meta (`ui-spec.md` §4, U2): in `info`, whatever the state's tone. */
export const pillPending = style({ color: vars.info.base, fontWeight: 600, fontSize: "11px", marginLeft: "4px" });
/** How long the server has run, beside the pill (the original's `.uptime`). */
export const uptimeChip = style({
  display: "inline-flex",
  alignItems: "center",
  gap: "6px",
  height: "30px",
  padding: "0 11px",
  borderRadius: "999px",
  border: `1px solid ${vars.surface.border}`,
  background: vars.surface.bg3,
  color: vars.text.textDim,
  fontFamily: vars.font.mono,
  fontSize: "12.5px",
  fontWeight: 550,
});
export const uptimeIcon = style({ color: vars.text.textFaint });
/** A restart counting down, beside the pill: the uptime chip's shape in the warn tone, its Abort inside. */
export const countdownChip = style([uptimeChip, { borderColor: vars.warn.edge, color: vars.warn.base, paddingRight: "4px" }]);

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
export type ButtonVariant = "plain" | "primary" | "success" | "danger" | "hazard";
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
  /** A destructive control drawn in the danger tone at rest, not only on hover: Wipe world. The same tone as a
   * danger switch. */
  hazard: {
    color: vars.danger.base,
    borderColor: vars.danger.edge,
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
export const panelTitle = style({ margin: 0, display: "flex", alignItems: "center", gap: "9px", fontSize: "14px", fontWeight: 650, letterSpacing: ".2px" });
/** A collapsible panel's head: the whole head is its button. */
export const panelHeadToggle = style({ width: "100%", background: "none", border: "none", color: "inherit", font: "inherit", textAlign: "left", cursor: "pointer" });
export const panelChevron = style({ color: vars.text.textFaint, flex: "0 0 auto", transition: "transform .16s" });
export const panelChevronOpen = style([panelChevron, { transform: "rotate(90deg)" }]);
/** A panel title's icon, in the accent (the original's `.fsection > h3 svg`). */
export const panelIcon = style({ color: vars.accent.accent, flex: "0 0 auto" });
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

// ---- the frame: the rail beside the content (`ui-spec.md` §1, §1.1) --------------------

/** Below the header: the rail, then the content. */
export const shell = style({ flex: "1 1 auto", minHeight: 0, display: "flex" });
/** The content beside the rail: one screen at a time. */
export const content = style({ flex: "1 1 auto", minWidth: 0, minHeight: 0, display: "flex", flexDirection: "column" });
/** A panel that needs the whole width of the columns: a long list, a state panel (§1, §9). */
export const wide = style({ gridColumn: "1 / -1" });

export const rail = style({
  flex: "0 0 auto",
  width: "90px",
  background: vars.surface.bg2,
  borderRight: `1px solid ${vars.surface.border}`,
  padding: "12px 8px",
  display: "flex",
  flexDirection: "column",
  gap: "5px",
});
export const railItem = style({
  appearance: "none",
  width: "100%",
  border: 0,
  background: "none",
  font: "inherit",
  display: "flex",
  flexDirection: "column",
  alignItems: "center",
  gap: "6px",
  padding: "12px 4px",
  borderRadius: vars.shape.radiusSm,
  color: vars.text.textFaint,
  cursor: "pointer",
  transition: "background .14s, color .14s",
  position: "relative",
  selectors: {
    "&:hover:not(:disabled)": { background: vars.surface.bg3, color: vars.text.textDim },
    "&:focus-visible": { outline: "none", background: vars.surface.bg3, color: vars.text.textDim, boxShadow: `0 0 0 2px ${vars.accent.accentGlow} inset` },
    "&:disabled": { opacity: 0.42, cursor: "not-allowed" },
  },
});
/** The screen shown now: an accent tint, and a bar at the rail's left edge. */
export const railItemCurrent = style({
  background: vars.accent.accentGlow,
  color: vars.accent.onAccentGlow,
  selectors: {
    "&::before": {
      content: '""',
      position: "absolute",
      left: "-8px",
      top: "14px",
      bottom: "14px",
      width: "3px",
      borderRadius: "3px",
      background: vars.accent.accent,
    },
  },
});
/** A question across the top of the content, on every screen, about something that ends a
 * process: in `danger` (`ui-spec.md`, amendment of 2026-11-21). */
export const banner = style({
  display: "flex",
  alignItems: "center",
  gap: "12px",
  margin: "12px 16px 0",
  padding: "10px 14px",
  borderRadius: vars.shape.radiusSm,
  background: vars.danger.glow,
  border: `1px solid ${vars.danger.edge}`,
  color: vars.danger.onGlow,
  fontSize: "13px",
});
export const bannerIcon = style({ width: "20px", height: "20px", flex: "0 0 auto" });
export const bannerText = style({ flex: "1 1 auto", minWidth: 0, overflowWrap: "anywhere" });
/** An action at the rail's foot that ends something: in `danger`, with an edge, so it never reads
 * as a screen. */
export const railAction = style({
  color: vars.danger.base,
  border: `1px solid ${vars.danger.edge}`,
  selectors: {
    "&:hover:not(:disabled)": { background: vars.danger.glow, color: vars.danger.onGlow },
    "&:focus-visible": { outline: "none", background: vars.danger.glow, color: vars.danger.onGlow, boxShadow: `0 0 0 2px ${vars.danger.edge} inset` },
  },
});
export const railIcon = style({ width: "21px", height: "21px" });
export const railLabel = style({ fontSize: "11px", fontWeight: 560, textAlign: "center", lineHeight: 1.15 });
/** A count on a rail entry, at its top right (PZ's `.nbadge`): pending changes, in `info`. */
export const railBadge = style({
  position: "absolute",
  top: "8px",
  right: "14px",
  minWidth: "16px",
  height: "16px",
  padding: "0 4px",
  borderRadius: "8px",
  background: vars.info.base,
  color: vars.surface.bg,
  fontSize: "10px",
  fontWeight: 700,
  display: "grid",
  placeItems: "center",
});

// ---- tags (`ui-spec.md` §7) ------------------------------------------------------------

export const tag = style({
  display: "inline-flex",
  alignItems: "center",
  gap: "4px",
  padding: "2px 7px",
  borderRadius: "5px",
  fontSize: "10.5px",
  fontWeight: 600,
  whiteSpace: "nowrap",
});
const litTag = (tone: Lit) => ({ background: vars[tone].glow, color: vars[tone].onGlow });
/** A tag's tone; `kind` is the accent tint, uppercase, for what a thing is ("WORKSHOP"). */
export const tagTone = styleVariants({
  ok: litTag("ok"),
  info: litTag("info"),
  warn: litTag("warn"),
  danger: litTag("danger"),
  kind: { background: vars.accent.accentGlow, color: vars.accent.onAccentGlow, textTransform: "uppercase", letterSpacing: ".4px" },
});

// ---- rolls: lists with an action per row (`ui-spec.md` §7) ----------------------------

export const roll = style({ display: "flex", flexDirection: "column" });
export const rollRow = style({
  display: "flex",
  alignItems: "center",
  gap: "12px",
  padding: "10px 14px",
  borderBottom: `1px solid ${vars.surface.borderSoft}`,
  selectors: {
    "&:last-child": { borderBottom: 0 },
    "&:hover": { background: vars.surface.bgHover },
  },
});
/** A row whose warning bites: PZ's 2 px left edge (`.mod.missing`). */
export const rollRowBiting = style({ borderLeft: `2px solid ${vars.warn.base}` });
export const rollBody = style({ flex: "1 1 auto", minWidth: 0, display: "flex", flexDirection: "column", gap: "3px" });
export const rollHead = style({ display: "flex", alignItems: "center", gap: "7px", flexWrap: "wrap" });
export const rollName = style({ fontSize: "13.5px", fontWeight: 600, overflowWrap: "anywhere" });
export const rollDetail = style({ fontSize: "10.5px", color: vars.text.textFaint, fontFamily: vars.font.mono, overflowWrap: "anywhere" });
/** A detail that opens what it names: a plain button drawn as the text, underlined on hover. */
export const rollDetailLink = style({
  appearance: "none",
  border: 0,
  background: "none",
  padding: 0,
  textAlign: "left",
  cursor: "pointer",
  selectors: {
    "&:hover": { color: vars.text.textDim, textDecoration: "underline" },
    "&:focus-visible": { outline: "none", color: vars.text.textDim, textDecoration: "underline" },
  },
});
export const rollActions = style({ flex: "0 0 auto", display: "flex", alignItems: "center", gap: "8px" });
/** What sits before a row's body: its position, a handle. */
export const rollLead = style({ flex: "0 0 auto", display: "flex", alignItems: "center", gap: "8px" });
/** A row being dragged to a new place, and the row it would land on. */
export const rollRowDragging = style({ opacity: 0.45 });
export const rollRowDropTarget = style({ boxShadow: `inset 0 2px 0 ${vars.accent.accent}` });
/** A picture on a list's row, 75 × 75 (the user, 2026-11-21: half the 150 of decision 13). */
export const picture = style({
  flex: "0 0 auto",
  width: "75px",
  height: "75px",
  borderRadius: "8px",
  objectFit: "cover",
  background: vars.surface.bg3,
  border: `1px solid ${vars.surface.border}`,
});
/** Where a picture isn't known: the same square, with the mod icon in its middle. */
export const picturePlaceholder = style([picture, { display: "grid", placeItems: "center", color: vars.text.textFaint }]);
/** A picture that opens its item's page: a plain button around it. */
export const pictureLink = style({
  appearance: "none",
  border: 0,
  background: "none",
  padding: 0,
  borderRadius: "8px",
  cursor: "pointer",
  lineHeight: 0,
  selectors: {
    "&:hover": { boxShadow: `0 0 0 2px ${vars.accent.accentGlow}` },
    "&:focus-visible": { outline: "none", boxShadow: `0 0 0 2px ${vars.accent.accent}` },
  },
});
/** A picture in a search grid: the full 150 × 150, to browse by. */
export const searchPicture = style([picture, { width: "150px", height: "150px" }]);
export const searchPicturePlaceholder = style([picturePlaceholder, { width: "150px", height: "150px" }]);
/** A panel's title that opens something: drawn as the title, underlined on hover. */
export const panelTitleLink = style({
  appearance: "none",
  border: 0,
  background: "none",
  padding: 0,
  font: "inherit",
  color: "inherit",
  cursor: "pointer",
  selectors: {
    "&:hover": { textDecoration: "underline" },
    "&:focus-visible": { outline: "none", textDecoration: "underline" },
  },
});
/** Lines typed in place, one per line, in mono: a list edited as text. */
export const textArea = style({
  display: "block",
  width: "100%",
  minHeight: "220px",
  padding: "10px 12px",
  borderRadius: "6px",
  border: `1px solid ${vars.surface.border}`,
  background: vars.surface.bg,
  color: vars.text.text,
  fontFamily: vars.font.mono,
  fontSize: "11.5px",
  lineHeight: 1.5,
  resize: "vertical",
  whiteSpace: "pre",
  selectors: {
    "&:focus": { outline: "none", borderColor: vars.accent.accent, boxShadow: `0 0 0 3px ${vars.accent.accentGlow}` },
    "&:disabled": { opacity: 0.5 },
  },
});
/** A console's log: each line sent and its answer, newest last, scrolling inside its panel. */
export const consoleLog = style({ display: "flex", flexDirection: "column", gap: "10px", padding: "12px 14px", maxHeight: "420px", overflowY: "auto" });
export const consoleLine = style({ display: "flex", flexWrap: "wrap", alignItems: "baseline", gap: "8px", fontSize: "12px", color: vars.text.text });
/** An answer as the server sent it: mono, its own line breaks kept. */
export const consoleReply = style({
  flex: "1 0 100%",
  margin: 0,
  padding: "8px 10px",
  borderRadius: "6px",
  background: vars.surface.bg,
  border: `1px solid ${vars.surface.border}`,
  fontFamily: vars.font.mono,
  fontSize: "11.5px",
  whiteSpace: "pre-wrap",
  overflowWrap: "anywhere",
  color: vars.text.textDim,
});
// ---- a settings form (the original app's Home form, `ui-spec.md` amendment of 2026-11-22) ----

/** A form's fields, one under another (the original's `.fbody`). */
export const formSection = style({ display: "flex", flexDirection: "column", gap: "14px" });
/** Two fields side by side, as the original's `.grid2`. */
export const formGrid = style({ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "15px" });
/** A field: its label above, its control, its description under it (the original's `.field`). */
export const formField = style({ display: "flex", flexDirection: "column", gap: "6px", minWidth: 0 });
export const formLabel = style({ fontSize: "12px", fontWeight: 600, color: vars.text.textDim });
export const formNote = style({ fontSize: "11px", color: vars.text.textFaint });
/** A note under a field that warns: queued, in conflict. */
export const formNoteWarn = style({ fontSize: "11px", color: vars.warn.base });
/** A form's text box and list, the original's height and size. */
const formControl = {
  height: "38px",
  padding: "0 12px",
  borderRadius: vars.shape.radiusSm,
  border: `1px solid ${vars.surface.border}`,
  background: vars.surface.bg,
  color: vars.text.text,
  fontFamily: "inherit",
  fontSize: "13.5px",
  minWidth: 0,
  selectors: {
    "&:focus": { outline: "none", borderColor: vars.accent.accent, boxShadow: `0 0 0 3px ${vars.accent.accentGlow}` },
    "&:disabled": { opacity: 0.5 },
  },
} as const;
export const formInput = style(formControl);
export const formSelect = style(formControl);
/** A switch's row: its words on the left, the switch on the right (the original's `.inline-toggle`). */
export const toggleRow = style({ display: "flex", alignItems: "center", justifyContent: "space-between", gap: "12px" });
export const toggleTitle = style({ fontSize: "13px", fontWeight: 560, color: vars.text.text });
/** A switch: a checkbox drawn as a track and a thumb (the original's `.switch`). */
export const switchBox = style({ position: "relative", display: "inline-block", width: "42px", height: "24px", flex: "0 0 auto", cursor: "pointer" });
export const switchInput = style({ position: "absolute", opacity: 0, width: 0, height: 0, margin: 0 });
export const switchTrack = style({
  position: "absolute",
  inset: 0,
  background: vars.surface.bg3,
  border: `1px solid ${vars.surface.border}`,
  borderRadius: "999px",
  transition: ".16s",
  selectors: {
    [`${switchInput}:checked + &`]: { background: vars.accent.accentGlow, borderColor: vars.accent.accent },
    [`${switchInput}:focus-visible + &`]: { boxShadow: `0 0 0 3px ${vars.accent.accentGlow}` },
    [`${switchInput}:disabled + &`]: { opacity: 0.5, cursor: "default" },
  },
});
export const switchThumb = style({
  position: "absolute",
  top: "3px",
  left: "3px",
  width: "16px",
  height: "16px",
  borderRadius: "50%",
  background: vars.text.textFaint,
  transition: ".16s",
  selectors: { [`${switchInput}:checked + ${switchTrack} > &`]: { background: vars.accent.accent, transform: "translateX(18px)" } },
});
/** A danger switch: the danger tone where a switch is otherwise the accent, on and off. */
export const switchDanger = style({});
globalStyle(`${switchDanger} > ${switchTrack}`, { borderColor: vars.danger.edge });
globalStyle(`${switchDanger} > ${switchInput}:checked + ${switchTrack}`, { background: vars.danger.glow, borderColor: vars.danger.base });
globalStyle(`${switchDanger} > ${switchInput}:focus-visible + ${switchTrack}`, { boxShadow: `0 0 0 3px ${vars.danger.glow}` });
globalStyle(`${switchDanger} ${switchThumb}`, { background: vars.danger.edge });
globalStyle(`${switchDanger} > ${switchInput}:checked + ${switchTrack} > ${switchThumb}`, { background: vars.danger.base });
/** The form's foot: its Save, whether anything is unsaved, a pointer elsewhere. */
export const formBar = style({ display: "flex", alignItems: "center", flexWrap: "wrap", gap: "10px" });
/** After a save that waits for the next stop: what it means, then Later and Restart now. */
export const formPrompt = style({
  display: "flex",
  alignItems: "center",
  flexWrap: "wrap",
  gap: "10px",
  padding: "8px 12px",
  borderRadius: "6px",
  background: vars.surface.bg3,
  border: `1px solid ${vars.surface.border}`,
  fontSize: "12px",
  color: vars.text.text,
});
/** Home's quick actions, one under another, each button the card's width (the original's `.quickactions`). */
export const quickActions = style({ display: "flex", flexDirection: "column", gap: "10px" });
export const quickRow = style({ display: "flex", alignItems: "center", gap: "8px" });
export const quickLabel = style({ fontSize: "11px", textTransform: "uppercase", letterSpacing: ".6px", color: vars.text.textFaint, fontWeight: 600, marginRight: "2px" });
// ---- a console screen, as the original app's Logs and RCON screens are drawn: no card, a bar
// ---- across the top, the console filling the rest of the window (the user's screenshots, 2026-11-23)

/** The whole content area, top to bottom: the bar, the console, a foot. */
export const consoleScreen = style({
  gridColumn: "1 / -1",
  display: "flex",
  flexDirection: "column",
  gap: "10px",
  height: "calc(100vh - 130px)",
  minHeight: "320px",
});
/** The bar across the top: what's shown, then its actions at the right. */
export const consoleBar = style({ flex: "0 0 auto", display: "flex", alignItems: "center", gap: "10px", minWidth: 0 });
export const consoleTitle = style({ margin: 0, fontSize: "14px", fontWeight: 650, color: vars.text.text });
/** A state beside the title, quiet: "server offline", "connected". */
export const consoleChip = style({
  display: "inline-flex",
  alignItems: "center",
  gap: "6px",
  padding: "3px 10px",
  borderRadius: "999px",
  background: vars.surface.bg3,
  border: `1px solid ${vars.surface.border}`,
  fontSize: "12px",
  color: vars.text.textDim,
});
/** Two sources side by side in one pill, the chosen one lit. */
export const segmented = style({ display: "inline-flex", padding: "3px", borderRadius: "8px", background: vars.surface.bg2, border: `1px solid ${vars.surface.border}` });
export const segment = style({
  appearance: "none",
  border: 0,
  background: "none",
  padding: "5px 12px",
  borderRadius: "6px",
  font: "inherit",
  fontSize: "12.5px",
  fontWeight: 560,
  color: vars.text.textDim,
  cursor: "pointer",
  display: "inline-flex",
  alignItems: "center",
  selectors: { "&:hover": { color: vars.text.text } },
});
export const segmentOn = style({ background: vars.accent.accentGlow, color: vars.accent.onAccentGlow });
/** A log or a console as it's written: mono, its own line breaks, filling what's left and scrolling. */
export const logConsole = style({
  flex: "1 1 auto",
  minHeight: 0,
  margin: 0,
  padding: "12px 14px",
  overflow: "auto",
  borderRadius: "8px",
  border: `1px solid ${vars.surface.border}`,
  background: vars.surface.bg,
  fontFamily: vars.font.mono,
  fontSize: "11.5px",
  lineHeight: 1.5,
  whiteSpace: "pre-wrap",
  overflowWrap: "anywhere",
  color: vars.text.textDim,
});
/** Chips in one row that scrolls sideways rather than wrapping into a wall. */
export const chipRow = style({ flex: "0 0 auto", display: "flex", gap: "6px", overflowX: "auto", paddingBottom: "4px" });
// Its scrollbar is the theme's, and slim. (`scrollbar-width` would make Chromium ignore the theme's
// `::-webkit-scrollbar` and draw its own light bar: the user's screenshot, 2026-11-23.)
globalStyle(`${chipRow}::-webkit-scrollbar`, { height: "6px" });
/** A line sent, in a console: brighter than what answered it. */
export const consoleSent = style({ color: vars.text.text });
/** The live mark beside a log source while what writes it runs. */
export const logLive = style({ display: "inline-block", width: "7px", height: "7px", marginLeft: "6px", borderRadius: "50%", background: vars.ok.base });
/** A line of text typed in place: a Workshop link or id. */
export const textInput = style({
  flex: "1 1 auto",
  minWidth: 0,
  height: "30px",
  padding: "0 11px",
  borderRadius: "6px",
  border: `1px solid ${vars.surface.border}`,
  background: vars.surface.bg,
  color: vars.text.text,
  fontSize: "12.5px",
  selectors: {
    "&:focus": { outline: "none", borderColor: vars.accent.accent, boxShadow: `0 0 0 3px ${vars.accent.accentGlow}` },
    "&:disabled": { opacity: 0.5 },
  },
});
/** A time of day typed in place, `HH:MM`: the text input's look at a time's width. */
export const timeInput = style([textInput, { flex: "0 0 auto", width: "104px", fontFamily: vars.font.mono }]);
/** A row of the Scheduled actions box: its label a fixed width, then its fields. */
export const scheduleLabel = style({ flex: "0 0 64px", fontSize: "12px", color: vars.text.textDim });

/** Search results as tiles, as many to a row as fit. */
export const searchGrid = style({ display: "grid", gridTemplateColumns: "repeat(auto-fill, minmax(170px, 1fr))", gap: "12px", marginTop: "12px" });
export const searchTile = style({
  display: "flex",
  flexDirection: "column",
  alignItems: "center",
  gap: "6px",
  padding: "10px",
  borderRadius: "8px",
  border: `1px solid ${vars.surface.borderSoft}`,
  background: vars.surface.bg2,
  cursor: "grab",
  minWidth: 0,
});
export const searchTitle = style({ fontSize: "12.5px", fontWeight: 600, textAlign: "center", overflowWrap: "anywhere" });
/** A panel that takes a dropped link, while one is held over it. */
export const dropping = style({ outline: `2px dashed ${vars.accent.accent}`, outlineOffset: "-6px" });
/** A small number typed in place: a row's position (PZ's position box). */
export const numberInput = style({
  width: "46px",
  height: "26px",
  padding: "0 6px",
  borderRadius: "6px",
  border: `1px solid ${vars.surface.border}`,
  background: vars.surface.bg,
  color: vars.text.text,
  fontFamily: vars.font.mono,
  fontSize: "12.5px",
  textAlign: "center",
  selectors: {
    "&:focus": { outline: "none", borderColor: vars.accent.accent, boxShadow: `0 0 0 3px ${vars.accent.accentGlow}` },
    "&:disabled": { opacity: 0.5 },
  },
});

// ---- the status strip's capabilities (`ui-spec.md` §1) ---------------------------------

export const stripCap = style({ display: "inline-flex", alignItems: "center", gap: "6px" });
export const stripDot = style({ width: "7px", height: "7px", borderRadius: "50%", background: vars.text.textFaint });
export const stripDotTone = styleVariants({
  ok: { background: vars.ok.base },
  warn: { background: vars.warn.base },
  danger: { background: vars.danger.base },
  info: { background: vars.info.base },
  quiet: {},
});

// ---- the info grid: named values in cells, two to a row (PZ's `.infogrid`, `.connectgrid`) ----

export const infoGrid = style({ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "1px", background: vars.surface.borderSoft });
export const infoCell = style({ background: vars.surface.bg2, padding: "12px 14px", minWidth: 0 });
export const infoKey = style({ fontSize: "10.5px", textTransform: "uppercase", letterSpacing: ".7px", color: vars.text.textFaint, fontWeight: 600 });
export const infoValue = style({ fontSize: "14px", marginTop: "3px", fontWeight: 550, display: "flex", alignItems: "center", gap: "8px", minWidth: 0, flexWrap: "wrap" });
export const infoValueMono = style({ fontFamily: vars.font.mono, fontSize: "13px" });
/** A small square icon button beside a value: copy, unhide (PZ's `.copybtn`). */
export const iconButton = style({
  flex: "0 0 auto",
  width: "24px",
  height: "24px",
  display: "grid",
  placeItems: "center",
  borderRadius: "6px",
  border: `1px solid ${vars.surface.border}`,
  background: vars.surface.bg3,
  color: vars.text.textDim,
  cursor: "pointer",
  padding: 0,
  selectors: {
    "&:hover": { background: vars.surface.bgHover, color: vars.text.text },
    "&:disabled": { opacity: 0.42, cursor: "not-allowed" },
  },
});
export const iconButtonGlyph = style({ width: "12px", height: "12px" });

// ---- a settings sheet, as the original app's Settings screen is drawn (the user's screenshots,
// ---- 2026-11-23): a head with search and Save, tabs with counts, rows of label and control, and a
// ---- pane beside them saying what the chosen setting is

/** The whole content area, top to bottom, as a console screen fills it. */
export const sheetScreen = style({ gridColumn: "1 / -1", display: "flex", flexDirection: "column", height: "calc(100vh - 130px)", minHeight: "320px", border: `1px solid ${vars.surface.border}`, borderRadius: vars.shape.radius, background: vars.surface.bg2, overflow: "hidden" });
export const sheetHead = style({ flex: "0 0 auto", display: "flex", alignItems: "center", gap: "12px", padding: "14px 18px", borderBottom: `1px solid ${vars.surface.border}` });
export const sheetTitle = style({ margin: 0, fontSize: "18px", fontWeight: 700, color: vars.text.text });
/** The game's name beside the title, as the original drew it. */
export const sheetChip = style({ padding: "3px 10px", borderRadius: "999px", border: `1px solid ${vars.surface.border}`, fontSize: "11.5px", fontWeight: 600, color: vars.text.textDim });
/** The search, a pill with its glass inside, as the original's. */
export const sheetSearchBox = style({ position: "relative", display: "inline-flex", alignItems: "center" });
export const sheetSearchIcon = style({ position: "absolute", left: "11px", width: "15px", height: "15px", color: vars.text.textFaint, pointerEvents: "none" });
export const sheetSearch = style({ width: "230px", height: "36px", padding: "0 14px 0 33px", borderRadius: "999px", border: `1px solid ${vars.surface.border}`, background: vars.surface.bg2, color: vars.text.text, fontSize: "13px", selectors: { "&:focus": { outline: "none", borderColor: vars.accent.accent, boxShadow: `0 0 0 3px ${vars.accent.accentGlow}` } } });
export const sheetTabs = style({ flex: "0 0 auto", display: "flex", alignItems: "stretch", gap: "4px", padding: "0 12px", borderBottom: `1px solid ${vars.surface.border}`, overflowX: "auto" });
export const sheetTab = style({ appearance: "none", border: 0, borderBottom: "2px solid transparent", background: "none", padding: "11px 12px", font: "inherit", fontSize: "13px", fontWeight: 600, color: vars.text.textDim, cursor: "pointer", whiteSpace: "nowrap", display: "inline-flex", alignItems: "center", gap: "8px", selectors: { "&:hover": { color: vars.text.text } } });
export const sheetTabOn = style({ color: vars.text.text, borderBottomColor: vars.accent.accent });
export const sheetTabCount = style({ fontSize: "10.5px", fontFamily: vars.font.mono, color: vars.text.textFaint, fontWeight: 500 });
/** A tab's glyph, the original's, before its name. */
export const sheetTabGlyph = style({ fontSize: "12px", lineHeight: 1 });
export const sheetBody = style({ flex: "1 1 auto", minHeight: 0, display: "grid", gridTemplateColumns: "minmax(0, 1fr) 280px" });
export const sheetList = style({ minHeight: 0, overflowY: "auto", padding: "16px 22px 40px" });
export const sheetGroup = style({ margin: "18px 0 4px", fontSize: "11px", fontWeight: 700, letterSpacing: ".07em", textTransform: "uppercase", color: vars.warn.base, opacity: 0.85 });
export const sheetRow = style({ display: "grid", gridTemplateColumns: "minmax(200px, 260px) minmax(0, 1fr)", alignItems: "center", gap: "18px", padding: "9px 12px", borderRadius: vars.shape.radiusSm, cursor: "default", selectors: { "&:hover": { background: vars.surface.bg2 } } });
export const sheetLabel = style({ fontSize: "13.5px", fontWeight: 550, color: vars.text.text });
export const sheetKey = style({ display: "block", fontSize: "11px", fontFamily: vars.font.mono, color: vars.text.textFaint, marginTop: "2px" });
export const sheetControl = style({ display: "flex", flexDirection: "column", alignItems: "flex-start", gap: "5px", minWidth: 0 });
/** A control's box in a sheet row: the form's, a set width. */
export const sheetInput = style({ minWidth: "200px" });
/** A number's box: narrower, as the original's. */
export const sheetNumber = style({ minWidth: "120px", maxWidth: "160px" });
export const sheetPane = style({ minHeight: 0, overflowY: "auto", borderLeft: `1px solid ${vars.surface.border}`, padding: "18px" });
export const sheetPaneTitle = style({ margin: 0, fontSize: "13.5px", fontWeight: 700, color: vars.text.text });
export const sheetPaneHelp = style({ fontSize: "13px", lineHeight: 1.55, color: vars.text.textDim, margin: "14px 0", paddingBottom: "14px", borderBottom: `1px solid ${vars.surface.border}` });
export const sheetPaneMeta = style({ fontSize: "12px", color: vars.text.textFaint, marginTop: "6px" });
export const sheetPaneMetaName = style({ fontWeight: 700, color: vars.text.textDim });
export const sheetFoot = style({ flex: "0 0 auto", display: "flex", alignItems: "center", gap: "10px", padding: "8px 18px", borderTop: `1px solid ${vars.surface.border}` });

// ---- The raw view (A7.2b; the original's Raw files tab, `RawFiles.svelte` at `pz-frozen`): a file
// ---- picker, the file's path and a find in the head, the file as text, Save and Reload under it

/** The tab that opens the raw view: last in the bar, set apart to the right in the info tone. */
export const sheetTabRaw = style({ marginLeft: "auto", color: vars.info.base });
export const sheetTabRawOn = style({ borderBottomColor: vars.info.base });
export const rawView = style({ flex: "1 1 auto", minHeight: 0, display: "flex", flexDirection: "column" });
export const rawTop = style({ flex: "0 0 auto", display: "flex", alignItems: "center", gap: "12px", padding: "12px 18px", borderBottom: `1px solid ${vars.surface.border}` });
export const rawPick = style({ display: "flex", gap: "2px", background: vars.surface.bg, border: `1px solid ${vars.surface.border}`, borderRadius: "9px", padding: "3px" });
export const rawPickFile = style({
  appearance: "none",
  border: 0,
  background: "none",
  color: vars.text.textDim,
  padding: "6px 13px",
  borderRadius: "6px",
  cursor: "pointer",
  font: "inherit",
  fontSize: "12.5px",
  fontFamily: vars.font.mono,
  selectors: { "&:disabled": { opacity: 0.4, cursor: "not-allowed" } },
});
export const rawPickOn = style({ background: vars.surface.bg3, color: vars.text.text });
export const rawLock = style({ fontSize: "11.5px", color: vars.text.textFaint, fontStyle: "italic" });
export const rawPath = style({ fontSize: "11.5px", fontFamily: vars.font.mono, color: vars.text.textFaint, whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis", maxWidth: "340px" });
export const rawFind = style({ position: "relative", display: "flex", alignItems: "center", gap: "8px" });
export const rawFindIcon = style({ position: "absolute", left: "10px", width: "14px", height: "14px", color: vars.text.textFaint, pointerEvents: "none" });
export const rawFindInput = style({
  width: "210px",
  padding: "7px 11px 7px 30px",
  borderRadius: "8px",
  border: `1px solid ${vars.surface.border}`,
  background: vars.surface.bg,
  color: vars.text.text,
  font: "inherit",
  fontSize: "12.5px",
  fontFamily: vars.font.mono,
  selectors: { "&:focus": { outline: "none", borderColor: vars.accent.accent, boxShadow: `0 0 0 3px ${vars.accent.accentGlow}` } },
});
export const rawCount = style({ fontSize: "11.5px", color: vars.text.textFaint, whiteSpace: "nowrap" });
/** What stands above the text: the server running, and the edits queued for this file's keys. */
export const rawNotes = style({ flex: "0 0 auto", display: "flex", flexDirection: "column", gap: "8px", padding: "10px 18px", borderBottom: `1px solid ${vars.surface.border}`, maxHeight: "30%", overflowY: "auto" });
export const rawQueued = style({ display: "flex", flexWrap: "wrap", alignItems: "baseline", gap: "8px", fontSize: "12.5px", color: vars.text.text });
/** The file itself: mono, unwrapped, filling what's left. */
export const rawEdit = style({
  flex: "1 1 auto",
  minHeight: 0,
  resize: "none",
  border: 0,
  outline: "none",
  background: vars.surface.bg,
  color: vars.text.text,
  padding: "14px 18px",
  fontFamily: vars.font.mono,
  fontSize: "12.5px",
  lineHeight: "18px",
  whiteSpace: "pre",
  tabSize: 4,
  selectors: { "&::selection": { background: vars.accent.accentGlow, color: vars.accent.onAccentGlow } },
});
export const rawBar = style({ flex: "0 0 auto", display: "flex", alignItems: "center", gap: "12px", padding: "11px 18px", borderTop: `1px solid ${vars.surface.border}` });

// ---- An hours grid (A7.2c; the original's `ScheduleField.svelte` at `pz-frozen`, and the user's
// ---- screenshot of 2026-12-02): its label with "weekly · server-local time", then a framed table of
// ---- Day, Active, Start, End

export const hoursBlock = style({ padding: "9px 12px", borderRadius: vars.shape.radiusSm, selectors: { "&:hover": { background: vars.surface.bg2 } } });
export const hoursLabel = style({ fontSize: "13.5px", fontWeight: 550, color: vars.text.text, marginBottom: "8px" });
export const hoursNote = style({ marginLeft: "9px", fontSize: "11px", fontWeight: 400, fontFamily: vars.font.mono, color: vars.text.textFaint });
export const hoursTable = style({ display: "inline-flex", flexDirection: "column", gap: "3px", background: vars.surface.bg, border: `1px solid ${vars.surface.border}`, borderRadius: "9px", padding: "10px 12px" });
export const hoursRow = style({ display: "grid", gridTemplateColumns: "96px 52px 140px 140px 16px", alignItems: "center", gap: "10px" });
export const hoursHead = style({ fontSize: "11px", textTransform: "uppercase", letterSpacing: ".06em", color: vars.text.textFaint, paddingBottom: "3px" });
export const hoursDay = style({ fontSize: "13px", fontWeight: 550, color: vars.text.text });
/** A day whose Active switch is off: its name faint, its times dimmed, as the original's. */
export const hoursOff = style({ opacity: 0.55 });
export const hoursStandings = style({ display: "flex", flexDirection: "column", gap: "6px", marginTop: "8px" });

// ---- A decision waiting (the user's request of 2026-12-22): the rail entry of the screen that holds it
// ---- blinks, then the tab inside it, until the user decides. Steady under reduced motion.

const beckon = keyframes({ "0%, 100%": { background: vars.warn.glow, color: vars.warn.onGlow }, "50%": { background: "transparent" } });
const beckoning = {
  animation: `${beckon} 1.2s ease-in-out infinite`,
  "@media": { "(prefers-reduced-motion: reduce)": { animation: "none", background: vars.warn.glow, color: vars.warn.onGlow } },
} as const;
/** A rail entry whose screen holds a decision waiting for the user. */
export const railItemAlert = style(beckoning);
/** A Settings tab holding a conflict waiting for the user. */
export const sheetTabAlert = style({ ...beckoning, borderRadius: vars.shape.radiusSm });
