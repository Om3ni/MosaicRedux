# The shared look for windows and panels (LOCKED 2026-11-19)

Drafted 2026-11-18 from what the Conan window already has (`games/conan/app/src`), the shared
look in `ui/src`, and screenshots of the frozen PZ app's Home, Mods, Backups, Logs, RCON and
Settings screens (user, 2026-11-18), which are the reference look and the parity target
(`gui-plumbing.md` §6: "the current Mosaic look" is shared by every game's GUI), and that app's
source (`C:\VSCodeProjects\conan-server-launcher`, `pz-frozen`, read only): `src/app.css` and
its Sidebar, ModManager, BackupsView, Settings and RichTextEditor components, so that panels built in parallel (the mod list first, then the console, the
server panel, settings, saves and the deploy tab) look and behave as one window. It applies to
every game's window and to the few controls the Hub has. ❓ marks a decision for the user, with a
recommendation. Everything not marked ❓ is either already in the code or follows from a rule that
binds it, and is cited.

It builds on `gui-plumbing.md` (LOCKED; §0, §5, §6 and its amendments) and changes none of it.
Where this doc names a new `ui/` component, it's a proposal that the slice needing it first builds,
under the name agreed here.

## 0. The rules this doc can't bend

1. **The window computes nothing about the server** (`CLAUDE.md` §6.4, `gui-plumbing.md` §0).
   Every state, warning, pending change and permission a panel shows comes from the Overwatch's
   snapshot or a method's answer. A panel that wants a fact it doesn't have asks for the
   Overwatch to report it; it never derives it (for example, "other build" is reported per row,
   never worked out by comparing two build strings in TypeScript).
2. **A control is greyed only by its `can` flag,** with the flag's reason in words on hover
   (`codeWords(reason)`, `Controls.svelte`). That holds for every per-row action too: a row's
   action reads the same flag as the panel's (`can.mount` for a restore row). A greyed control
   is not a guarantee; the Overwatch enforces every request.
3. **No colour under `ui/`** (`CLAUDE.md` §5, `check-layers`). Shared styling reads the theme
   contract (`ui/src/theme/contract.css.ts`); each app's `theme.css.ts` is the one home of its
   colours. A new colour need is a new contract token, filled by every app's theme in the same
   slice. Components never take a colour as a prop; they take a tone.
4. **No `backdrop-filter`, anywhere** (`CLAUDE.md` §9: WebView2 flashes white). Overlays use the
   near-opaque `surface.scrim`.
5. **Words for codes come from the Overwatch.** An error shows its `message` as-is; a code with
   no message (a `can` reason, a state reason) goes through `codeWords`. No second table of
   English in TypeScript (`ui/src/format.ts`).
6. **No success before it's confirmed** (`CLAUDE.md`, "Is the status true?"). A long operation's
   click says "requested"; its end is said once, at `op_done`, in the outcome's own tone
   (`tidings.ts`).
7. **Never promise an undo or a guarantee** (user). §5 below turns this into wording rules.

## 1. The window's frame

Already built (`App.svelte`, `ui/src/theme/base.css.ts`):

| Part | What it holds | Notes |
|---|---|---|
| **Header** (`topbar`, 62 px) | brand (name, game, version), the install picker, the status pill; at the right the lifecycle controls, a `vrule`, then the one `primary` header action (PZ: Update) | On every screen. Nothing else goes here except the pending chip (§4). |
| **Rail** (new, §1.1) | one entry per screen, icon over label | On every screen, left of the content. |
| **Content** (`columns`) | a wide column and a narrow one (1.5 fr : 1 fr), 14 px gap and padding, scrolling together | The **one** scrolling region. A screen never adds a second `<main>`. A screen that is one big panel (Mods, Saves, Logs, RCON) spans both. |
| **Status strip** (`statusStrip`, 30 px) | left: the install's path (mono); right: "capabilities:" and one dot-and-word per capability in its tone (PZ: Process, SteamCMD, RCON, Files), then the Overwatch's version | Facts only; nothing in it is a control. What each capability's tone is comes from the Overwatch. |
| **Placeholders** (`placeholder`) | no install, Overwatch not reachable, reaching it | A whole-content message; Unknown is never drawn as Stopped. |
| **Toasts** | bottom right, above the strip | §6. |

**Columns:** the wide column holds what the screen is about (the server's facts, the mod list);
the narrow one holds what explains or qualifies it (the last run, the world, records). A panel
that needs the whole width (a long list, the console) spans both (`grid-column: 1 / -1`), as a
new `wide` style in `base.css.ts`.

### 1.1 Moving between screens

- **U1, decided (user, 2026-11-18): the left rail for the screens, tabs only inside a screen**
  ("navigation off the side, then sub navigation up top", as PZ's Settings does). The rail: about 86 px
  wide, one entry per screen, a line icon over a short label; the current entry on an
  accent-tinted fill (`accentGlow`, `onAccentGlow`) with a 3 px `accent` bar at the left edge.
  An entry can carry a small count badge at its top right (PZ's `.nbadge`: "live" on Logs while
  a stream runs); in Conan, the `info` count of pending changes on the screen that holds them.
  It's the look the user already runs, it costs far less width than the ~180 px first assumed,
  and the header stays the same on every screen. Conan's entries, in order: Home, Mods, Saves,
  Logs, RCON, Settings, Deploy. The chosen entry is the window's own memory (per install), never
  sent to the Overwatch. A tab row under the header for the screens themselves was rejected.
- **Inside a screen,** two kinds of secondary navigation, both from PZ:
  - **A segmented switch** for two or three views of one thing (Logs: "SteamCMD | Server
    console"): a pill-shaped group in the panel-head row, the current one on `accentGlow`.
  - **Chips and underline tabs** for a large set (Settings: a chip per file, then category tabs
    with an icon, a name and a count, the current one underlined in `accent`).

### 1.2 A screen's anatomy

From the PZ screens:

- **Screen head:** the screen's title (15–16 px, 650), a count `badge` where there's a count, a
  faint meta after a dot ("· all present"), then the screen's actions at the right (`plain`
  for ordinary, the one `primary` last). A search or filter box sits under the head, full
  width, when the list can be long.
- **A callout** for a fact about the state that explains what the screen can't do yet (RCON:
  "The server isn't running yet. RCON only connects once it has fully started", with "Open
  server console" at its right): a full-width bar, an icon, text, one `plain` action right.
  Its text and its showing come from the snapshot, never from the window's own guess. PZ's
  source has it in four tones, one geometry (`.cfgwarn`, `.cfgstaged`, `.restartprompt`,
  `.depwarn`): neutral `bg3` for a plain fact; `info` for something waiting that is not wrong
  (PZ's own comment: "Blue, not amber: nothing is wrong"); `warn` for something that bites; the
  accent tint for a prompt to act. One `ui/` component with a tone, never four styles.
- **A danger zone** (PZ's `.dangerzone`, a box with a faint `danger` border and tint) holds the
  controls that remove or replace things on a settings-like screen (wipe), apart from the rest.
- **A panel foot** for list-wide actions and a `hint` saying how changes are kept ("Changes
  auto-save instantly"), as PZ's Mods foot does.
- **A collapsible panel** (a chevron before the title, PZ's Maps and "Setup & paths") for what
  is read rarely. Collapsed or open is the window's own memory.
- **Fields** (Settings, Home's Essentials): label (13 px, 600), the control full width, a
  faint hint below; a changed field marks its label with an `accent` dot; Settings shows the
  file's key name in faint mono under the label, and the selected field's help in a narrow
  pane at the right.
- **The text editor PZ's Settings already has** (the server description: a small toolbar, a
  character count against the limit, a warning in `warn` when over it, and a live preview under
  it) is the pattern for any long text field, Conan's server message and the deploy tab's
  description and changelog included. Its behaviour is lifted from the frozen app (`pz-frozen`,
  read only) and rebuilt cleanly as a `ui/` component when its first Conan consumer needs it,
  never copied as it is (user, 2026-11-18: worth reusing, but the code is sloppy). What the
  limit is, and what an over-limit value does, come from the Overwatch.
  - **What's worth keeping** (read in `RichTextEditor.svelte`): the textarea is the one source of
    truth and the toolbar only inserts markup at the caret, so hand-written text is never
    regenerated; it grows with its content; a soft length warning; the preview parsed from the
    same text.
  - **What splits:** the editor (textarea, toolbar slots, count, preview slot) goes in `ui/`;
    the markup is a game's (PZ's `<RGB>` and `<LINE>`, `pzRichText.ts`), so its parser and its
    toolbar buttons stay in that game's app (`CLAUDE.md` §5). Whether Conan's server message
    has any markup is *verify*.

## 2. Type, spacing and shape

These are the values `base.css.ts` already uses; a new panel uses them and no others.

- **Type:** 15 px brand and dialog titles; 14 px panel titles (650) and body; 13 px buttons and
  dialog text; 12.5 px small buttons and `muted`; 11–11.5 px `hint` and the strip; 10.5 px
  fact keys (uppercase, `.7px` tracking). `font.mono` for anything a person might copy or
  compare: paths, PIDs, times, sha1s, ports, ids.
- **Spacing:** 14 px between panels and around the content; 12 × 14 px inside a panel; 8–10 px
  between controls.
- **Shape:** `radius` (12 px) for panels, dialogs and menus; `radiusSm` (9 px) for buttons,
  inputs, cards' pictures and toasts; 999 px for pills and tags.
- **Times are shown in local time,** in one format, from one helper in `format.ts` (it arrives
  with its first consumer). An ISO string is never shown as it comes off the wire.

## 3. Buttons

Already built: `Button.svelte` with `plain | primary | success | danger` and `md | sm`.

| Variant | For | Rule |
|---|---|---|
| `primary` | the one thing the panel or dialog exists to do (Update in the header, Adopt, Restore, Save settings) | **At most one per region** (the header, a panel's head, a dialog). When it has nothing to do yet (Save settings with no edits) it's disabled, which reads as a dimmed accent. |
| `success` | Start | Only Start. |
| `plain` | everything ordinary: Stop, Restart, Read again, Dismiss, Cancel | The default. Stop is plain: it's a clean stop, not an end. |
| `danger` | anything that ends a process without letting it save, or removes or replaces files | Always behind a confirm (§5). Tinted only on hover, so the header doesn't shout. |

- `md` in the header and dialogs; `sm` in a panel's head and inside a row.
- Header buttons and screen actions carry a leading line icon (PZ: ▶ Start, ■ Stop, ↻ Restart,
  ⤓ Update, + Add mods); row actions are words, except a row's remove, which is a square `✕`
  icon button.
- **Chip buttons** (PZ's restart-warning presets, the RCON cheat sheet): `sm`, `bg3`, in a
  wrapping row. Each is greyed by its `can` flag like any other control.
- A button's label is a verb, or a verb and its object: "Restore", "Read again", "Add a mod…".
  An ellipsis means a picker or a dialog follows.
- Groups of controls use `buttonGroup`; a `vrule` separates the ordinary from the dangerous.

## 4. Status: the pill, and pending changes

Already built: `StatusPill.svelte`; Conan's words and tones in `presentation.ts`.

- **The pill shows the state** in its tone, pulsing only while something is happening and the
  snapshot is live. Its meta, in order: the state's reason, else the last exit beside Stopped
  (`gui-plumbing.md`, amendment of 2026-10-25), else how long it has held.
- **Tones mean the same thing everywhere:** `ok` done and verified, or running; `info` under
  way or informational; `warn` needs looking at (Unknown, unverified, a check that didn't pass);
  `danger` failed, crashed, stalled; `quiet` nothing to say. A tone is chosen in the app's
  presentation code (it knows the game's states), never in `ui/`.

**Pending changes** (`conan-mods.md` and `conan-config.md`, amendments of 2026-11-18: an edit made
while the server runs waits for the next stop, with no countdown):

- **On the row:** a pending tag (§7) saying what waits: "added", "removed", "moved from 4",
  "mode: Direct". A removed row stays in the list, its name struck through and dimmed, until the
  change applies; an added one is shown where it will go. Position numbers show the queued order
  as decision 12 describes it (1 2 3 5 4) until it applies.
- **In the header, U2 decided (user, 2026-11-18): the count goes inside the pill,** not in a
  chip beside it. It's the pill's last segment, after its meta and a dot, in `info`
  ("RUNNING for 2 h · 3 pending"), with the count the Overwatch reports; the state, its tone
  and the meta are unchanged by it. `StatusPill` gains an optional `pending` prop for it. The
  same count shows as a badge on the rail entry of the screen that holds the changes (PZ's
  `.nbadge`), kept with the U6 answer (user, 2026-11-19).
- **On the screen that holds them:** an `info` callout at its top ("2 edits wait for the next
  stop"), as PZ's Settings does for a raw save (`.cfgstaged`).
- **U3, decided (user, 2026-11-18): the words are "applies at the next restart",** as the
  `conan-mods.md` amendment quotes them, on the pill's pending segment's hover and on each
  pending tag's. (A change still applies at the next stop of any kind, item 2 of that
  amendment; the wording was weighed against "applies when the server next stops" and kept.)
- **While Stopped** an edit is written at once: nothing is shown as pending, and its success is
  said by a toast once the Overwatch answers.
- The pending list and its count are the Overwatch's (`pending`, `gui-plumbing.md` §2; not yet
  in the generated `Snapshot`, so step A4 adds it). The window never keeps its own list of what
  it asked for.

## 5. Confirms

Already built: `Confirm.svelte` (title, text, a confirm button, Cancel; Escape cancels; nothing
outside the dialog confirms it).

**U6, decided (user, 2026-11-19), as recommended: a dialog, or PZ's second click in place.** PZ confirms in the row: the button turns into
a `danger` button that names the risk ("Delete?", "Restore from other build?", "Overwrite live
world?") with Cancel beside it. **Recommended: the dialog for anything that ends a process or
replaces the world** (Force, Scuttle, Restore, Wipe), since those need the exact target and what
is kept spelled out; **the second click in place only for deleting a row's own item** (a slot,
a mod's downloaded files), where the row already names the target, and its label names the
warning the row carries. The rejected alternative was the dialog for everything.

**Which actions confirm:** ending a process without a save (Force, Scuttle), replacing or
removing files or the world (Restore, Wipe, deleting a slot), and anything else that can't be
taken back. **Ordinary actions don't:** Start, Stop, Restart, list edits that are queued or
written to `modlist.txt` (they can be made again), Dismiss.

**Two tones:**

| Tone | When | Confirm button |
|---|---|---|
| `danger` | it ends something or removes something (Force, Scuttle, Wipe, Delete) | `danger` |
| `primary` | it replaces something but keeps a recovery path the Overwatch takes first (Restore: the replaced world goes into a slot) | `primary` |

**Wording rules:**

1. **Title:** a question naming the action and its object: "Scuttle the server?", "Restore
   this world?". Never "Are you sure?".
2. **Text, in this order:** what will happen, naming the exact target (process PID and start
   time, file name and time written); what is kept, and where; what isn't known. Fix the target
   when the dialog opens and send that target with the request, so the Overwatch can refuse a
   changed one (`force_target_changed`, `Controls.svelte`).
3. **Never promise:** no "undo", "safe", "guaranteed", "nothing will be lost", "you can always",
   "don't worry". Say what a check proves and what it doesn't ("a passing check means the file
   is sound, not that it holds the world you want", `Restore.svelte`).
4. **Confirm button:** the verb and "it", matching the title: "Scuttle it", "Restore it". Never
   "OK" or "Yes". Cancel is always "Cancel", second.
5. **Focus:** a `danger` dialog opens with Cancel focused, and Enter never confirms it; a
   `primary` dialog may focus its confirm.

## 6. Toasts

Already built (`toasts.ts`, `Toasts.svelte`, `run.ts`):

- `ok` and `info` fade; `warn` and `danger` stay until dismissed.
- A long operation's click says "… requested", with what happens next when it helps ("Stop
  requested: the server saves and exits in its own time"). Its end is said once, at `op_done`,
  only for operations this window asked for.
- A failure is said in the Overwatch's words (`run.ts`). A toast is never the only record of a
  failure that changes what the window shows: the snapshot shows it too.

## 7. Lists with an action per row

The restore list is the first; mod cards are next; slots, players and the deploy tab's mods
follow. All of them use one shared component, proposed as **`ui/components/Roll.svelte`** (a
roll: a list of entries, each with its own action), with a `RollEntry` snippet for the row's
body. `Facts` stays for named values; it isn't a list with actions.

**Row anatomy, left to right:**

```
[⋮⋮ pos] [picture]  Name [tag] [tag]                       [action] [✕]
                    detail line (time · file · id, mono where it's an id or a path)
                    hint line (only when a tag needs explaining)
```

This is PZ's Backups and Mods row: tags sit **right after the name**, actions at the far right.

- **`⋮⋮ pos`** (optional): a drag handle and the position number, where order matters (the mod
  list, decision 12).
- **`picture`** (optional): §8.
- **Name** at 13–14 px, 600; **detail** in `menuDetail`'s style (10.5–11 px mono, faint).
- **Action** on the right, vertically centred, `sm`: one word action, and the `✕` remove where
  the row can be removed (behind a confirm when it deletes files, §5). The row itself isn't
  clickable, so a click on the row never acts. On an edited list (mods), the edit actions show
  on hover, as PZ's do; on a list whose rows exist to be acted on (restore), the action always
  shows.
- **Rows are 10 × 14 px padded,** separated by `borderSoft`, hovering to `bgHover`.

**Warnings on a row** ("check failed", "other build", "failed to mount", "not on Steam"):

- **A tag in the warning's tone, with its icon** (PZ: "✓ verified" in `ok`, "⚠ server
  "servertest"" in `danger`), and the Overwatch's detail as the hint line when the tag alone
  doesn't explain it. The tag's text is the Overwatch's code in words. A row whose warning
  bites (a missing mod, a failed mount) also gets PZ's 2 px left edge in `warn`
  (`.mod.missing`). This was ❓ U4 in the first draft; PZ already does both, so it's settled as
  PZ has it. The restore list's "(its check: failed)" in the name is a deviation (§11).
- **PZ worked its warnings out in the window** (`BackupsView.svelte`: `nameMismatch`,
  `branchMismatch` compare the slot with the server's settings). Conan doesn't: "other build"
  and the rest are reported per row by the Overwatch (§0.1).
- **A warning never greys the action on its own.** Only the `can` flag does; a row the user may
  still act on (restoring a slot whose check failed) keeps its action, and the confirm names the
  warning.
- **Which warnings exist is the Overwatch's to report per row.** The window maps a code to a
  tone in its presentation code (tested in `games/<game>/app/tests/`), as `presentation.ts`
  does for states.

**Tags** are a new small style in `base.css.ts` (`tag` with `tagTone`), PZ's: 10.5 px, 600,
5 px corners, a tinted fill (`glow`) and `onGlow` text, an optional leading ✓ or ⚠. Tones: `ok`
for a verified or downloaded fact, `info` for pending, `warn` for a check that didn't pass,
`danger` for a failure, and the accent tint, uppercase, for a mod's kind ("WORKSHOP", "LOCAL",
"DIRECT").

**Empty and loading:** a `hint` line in the panel body that says what was looked for ("No world
from before the scuttle was found: no backup of Conan's, no archived copy, no slot"), never a
blank panel. A failed read says it failed; it is never an empty list (`CLAUDE.md` §4).

## 8. Mod cards and their pictures

Decision 13 (`conan-dev-workflow.md`): each mod a card with its 150 × 150 picture, its name beside
it, its position number to the left. A mod card is a `Roll` row with a picture.

- **The picture box is 150 × 150,** `radiusSm`, `object-fit: cover`, with a 1 px `border` and a
  `bg3` fill behind it, so a loading or missing picture keeps the row's height and nothing jumps.
  `loading="lazy"`: a list of a hundred mods loads what's on screen.
- **Pictures come only from Steam's image host,** named exactly in the window's
  content-security policy (*verify* the host from a real reply, `conan-dev-workflow.md`,
  "Settled with the recommendation").
- **U5, decided (user, 2026-11-18): the placeholder is the mod's initials** in the same box:
  up to two letters from its name as the Overwatch reports it, 600 weight, `textDim` on `bg3`,
  centred. The card's hint line still says why there's no picture ("not published", "no
  picture on Steam", "picture didn't load"), so the initials are never taken for a picture.
- A picture that fails to load falls back to the placeholder with "picture didn't load". That's
  presentation, not a fact about the server, and the card's warnings still come from the
  Overwatch.

## 9. Panels that exist only while a state holds

The restore offer after a scuttle is the first (`restore_offer === "open"`); a halted mount and a
countdown with Abort will follow.

- **Shown exactly while the Overwatch's state says so,** keyed on the record that opened it
  (`{#key snapshot.last_exit.observed}`), so a new offer is a fresh panel. The window never keeps
  one open, or closes one, on its own.
- **Placement:** the first panel of the content, spanning both columns, above everything else,
  since it's what needs attention now.
- **Anatomy:** a title saying what it's for ("Restore a world from before the scuttle"); a first
  `hint` saying what's known and what isn't; the body; the way out in the panel's head (Dismiss,
  greyed by its `can` flag).
- **Enter and leave without animation.** A panel that slides would draw a state that isn't true
  yet; the snapshot decides, and the panel is there or not.

## 10. Where the code goes

- **Generic look and components in `ui/`** (`Roll`, `tag`, the tabs, the `wide` span): no game
  names, no colours (`CLAUDE.md` §5).
- **A game's words and tones in its app,** in plain TypeScript beside the window
  (`presentation.ts`, `tidings.ts`, `restore.ts`), tested on Node's runner (`gui-plumbing.md`,
  amendment of 2026-11-17, later, item 7).
- **A component that only one game needs** stays in that game's app until a second consumer
  shares its contract.

## 11. Where the window differs from this today

Found while drafting. None is fixed here: each goes in `TODO.md` and is paid in its own slice,
the first that touches the file.

1. **The restore rows' Restore button isn't greyed by `can.mount`** (`Restore.svelte`). The
   Overwatch still refuses, but the rule in §0.2 isn't met.
2. **The restore panel is a second `<main class={columns}>` below the report** (`App.svelte`): a
   second scrolling region, and below the facts instead of above them (§9).
3. **Row warnings ride in the label text** ("(its check: failed)", "(from before the last server
   update)", `restore.ts`) instead of tags (§7).
4. **Times are shown as ISO strings** (`Restore.svelte`'s "written", `Report.svelte`'s
   "Started" and "Classified"), not local time (§2).
5. **`Confirm.svelte` sets no initial focus** (§5.5). What WebView2 focuses by default is
   *verify*.
6. **The restore list is drawn with the `Facts` grid,** two columns with a button inside a
   value, until `Roll` exists (§7).
7. **The pill's label isn't uppercase;** PZ's is ("STOPPED"). Recommended: uppercase it in
   `base.css.ts`'s `pill`, so every window matches.

**PZ's `app.css` holds colour literals in its structure rules** (`#ffd0b8`, `rgba(255,122,69,.5)`,
`#1a1306` …). Each is a contract token when its rule is ported (`gui-plumbing.md` §6).

**Not to copy from PZ:** its Backups screen says "Restoring snapshots the current world first,
so a restore is itself reversible." That promises an undo (§0.7). The Conan wording names what is
kept and where ("the scuttled world is moved into a slot first and kept there") and stops
there. PZ's mod profiles and its Import / Export are also out (`conan-dev-workflow.md`,
decisions 1 and 2).

## Decisions

1. **U1 (user, 2026-11-18):** a left rail of screens, icon over label, as PZ has it; tabs and
   segmented switches only as sub-navigation inside a screen, at its top, as PZ's Settings and
   Logs have them.
2. **U2 (user, 2026-11-18):** the pending count inside the status pill, not a separate chip.
3. **U3 (user, 2026-11-18):** pending reads "applies at the next restart".
4. **U5 (user, 2026-11-18):** a mod with no picture shows its initials.

5. **U6 (user, 2026-11-19):** a dialog for anything that ends a process or replaces the world;
   PZ's second click in place only for deleting a row's own item. The rail's pending badge stays.

U4 was settled by PZ's look. Every other point is as the code, the locked docs and the PZ app's
screens and source already have it. The deviations in §11 go in `TODO.md`, each paid in its
own slice.

## Amendment — user decisions, 2026-11-19: the main screen

Recommended by the engineer, accepted by the user to see what they turn into, with refinement
expected after ("they may need some refinement afterwards").

1. **The frame is built first and locked:** the rail (§1.1), the header with the pending count in
   the pill (§4), the status strip (§1). Then the other screens are built as their own threads.
2. **The rail shows all seven entries** (Home, Mods, Saves, Logs, RCON, Settings, Deploy). One
   not built yet is greyed, with "not built yet" on hover, and can't be chosen: the order is
   fixed, and nothing pretends to work.
3. **Home, laid out after PZ's Home** (`HomeView`, `ServerPanel`, read only):

   | Where | Panel | Filled by |
   |---|---|---|
   | across both columns, first | the restore offer, and later the other state panels (§9) | A3 (built) |
   | wide column | **Server**: state, uptime, name, map, max players, the mods listed and any not mounted, the connect addresses with copy, the passwords masked with an unhide and copy | A5 |
   | wide column | **Metrics**: players (and their names, from the server query), FPS, memory and CPU (user, 2026-11-19: "those are more metrics than anything") | A5 |
   | wide column | **Essentials**: max players, server name, passwords, the RCON switch | A7 (Settings) |
   | wide column | **Under way**: the stop, start or restart in progress | today |
   | narrow column | **Quick actions**: check for updates, broadcast, restart warnings | A4, A6, A9 |
   | narrow column | **Process**: the process, its start, ports, control window and activity (the Server panel's facts before A5) | today |
   | narrow column | **Last run**, **World**, **Records** | today |
   | narrow column | **Setup** | A8 |

   A panel appears when its step makes it real; no control is drawn for something that
   doesn't work yet (`AGENTS.md`, "Don't claim a capability exists because its UI has been
   drawn").
4. **The status strip shows the capabilities that exist,** each as the Overwatch reports it
   (`capabilities` in the snapshot: its name, ok / degraded / unavailable, and a detail): the
   process watch and the records today; SteamCMD and RCON when they're built.
5. **§11's seven items are paid in this slice.**
6. **Icons are inline SVG line icons in `ui/`,** 24-unit, 1.9 stroke, drawn to PZ's, with no
   library (no new dependency).

## Amendment — user decisions, 2026-11-19, later: Home is the original's Home

Proposed by the engineer and approved by the user ("Yes to all"), after the user compared the
window with the frozen app's Home: "mostly the logic of the original mosaic should be retained
in how it displays information ... those problems were never in the UI aspect of it". This
replaces the table in item 3 of the amendment above.

1. **The baseline is the frozen app's Home** (`HomeView.svelte`, `ServerPanel.svelte`, read only):
   settings on the left, the server on the right, setup underneath. A change to that shape is a
   dated amendment the user approves.

   | Where | Panel | Filled by |
   |---|---|---|
   | across both columns, first | the restore offer and the other state panels (§9), and **Under way** in plain words, each only while it matters | A3, today |
   | left, wide | **Essentials**: server name, join password, max players, map, admin password, PvP; then **Network & RCON** | A7 |
   | right | **Server**: the original's grid (state, uptime, players, FPS, map, active mods), then its connect grid (public, local, join password, admin password, each with copy). The passwords are masked with an unhide (user, 2026-11-19) | A5 |
   | right | **Metrics**: memory with its peak, CPU, and who is on by name (user, 2026-11-19: "those are more metrics than anything") | A5 |
   | right | **Quick and Scheduled Actions**: launch the game, check for mod updates, broadcast, restart warnings, scheduled restarts | A4, A6, A9, A10 |
   | across both columns, last | **Setup** | A8 |

   Until Essentials exists, the right column's panels take the whole width rather than leave a
   hole.
2. **Development detail leaves Home** (user: "great for this specific dev work ... irrelevant,
   mostly, to actually running the server"): the process facts, the last run and the records
   problems go to a History screen, built later as its own thread. Until then the pill keeps
   showing how the last run ended beside Stopped (`gui-plumbing.md`, amendment of 2026-10-25),
   the World warning stays on Home as a state panel while it applies, and records problems show
   in the status strip's Records capability, its detail on hover.
3. **The Server card says what the original didn't:** where the run came from (started by Mosaic,
   adopted, or foreign), and when its announced ports aren't the install's settings (a run
   started outside Mosaic on other ports). A stopped server says "not running" in the card's head,
   as the original did.
4. **Map and max players are chosen in this window** (Essentials, A7). The map is the first
   argument on the server's command line; how it's passed is in
   `docs/evidence/conan-server-stats-2026-11-19.md` §5.

## Amendment — user decisions, 2026-11-21: Scuttle on the rail

Decided by the user in chat, 2026-11-21 (`conan-lifecycle.md`, amendment of the same date). Force
is withdrawn everywhere this spec names it. Scuttle leaves the header's controls and is locked to
the bottom of the rail, below the screens, with a hazard sign, in `danger`, unlike a screen entry;
it opens the same confirm. While the Overwatch's `stall.ask` is set, a `danger` banner on every
screen asks "Scuttle it?", with Scuttle… (the confirm) and Not now (for that stall only).

## Amendment — user decision, 2026-11-22: Home's parity with the original, now

The user, after A6 put the RCON switch and password on the RCON screen: "the things that live on
PZ's launcher on its home page need to be there on what we are building ... I do not want divergence
of visual identity between games". Compared panel by panel with the frozen app's Home
(`HomeView.svelte`, `SettingsForm.svelte`, `ServerPanel.svelte`, `ScheduledActions.svelte`,
`SetupPanel.svelte`, read only) and approved ("yees").

1. **Home now has its left column:** **Network & RCON** (the game, query and RCON ports, Enable
   RCON and the RCON password, as the original's form has them), under where Essentials goes with
   A7. The RCON screen keeps RCON's standing and the console only. The ports are shown, and edited
   with A7.
2. **Quick actions gain the original's Check for mod updates and its 10, 5 and 1 minute restart
   warnings**, in its words, beside Broadcast. Launching the game client still waits
   (`conan-dev-workflow.md`, decision 6).
3. **Still to come, each in the original's place:** Essentials (A7), Scheduled actions (A9) and Setup
   (A8). Where the original wrote settings while the server ran and offered "Restart now / Later",
   Mosaic holds the change for the next stop (`CLAUDE.md` §4): the server discards file edits made
   after it boots.
4. **Later the same day, with step A7.1:** Home's left column is the original's one settings card,
   `SettingsForm.svelte` as the frozen app has it: **Essentials** (server name, join password, max
   players, region, admin password, PvP), then **Network & RCON** (game and query ports, Enable RCON,
   RCON port and password), one **Save settings** with its "● Unsaved changes", and, after a save
   that waits for the next stop, the original's **Later / Restart now**. Secrets show as set or not,
   with one "Show the passwords". The separate Network & RCON panel of item 1 is folded into it.

## Amendment — user decisions, 2026-11-22, later: the Logs screen

The user: "We NEED a console log readout similar to what we have for PZ". The baseline is the frozen
app's `LogsView.svelte` (read only): two sources, Clear, autoscroll, a live mark, the log's path.
Recommended by the engineer, approved by the user ("Yes to all", 19:20 UTC).

1. **Two sources:** **Server console**, the watched run's own `ConanSandbox.log`, or **the last run's
   while none runs**; and **SteamCMD**, the install's SteamCMD's own `logs\console_log.txt`, which
   holds every line Mosaic's SteamCMD prints, timestamped (seen 2026-11-22). Only these files, named
   by the Overwatch (`read_log`); never a path from the window.
2. **A first read starts about 160 KB from the end** (the original's cap), on a line, then reads on
   live. The window asks for the next piece about once a second while the screen is open; each piece
   fits one conduit message. A log made anew under the same name starts the view over.
3. **Start and Restart open the Logs screen,** as the original did, to watch the boot.
4. Clear empties the view only; the file is never touched.
5. **The RCON screen takes the original's shape** (the user's screenshot of the frozen app, 2026-11-22):
   one "RCON console" card with RCON's state beside its title ("server offline", "connected"…) and
   Clear at its right (the view only); while RCON can't be talked to, a callout saying why with
   **Open server console** (to Logs); the cheat sheet; the console; the line and Send at the foot,
   "RCON unavailable" while it can't send. The chips stay those the evidence run saw answer
   (`conan-rcon.md`, decision 5): Save world, Restart and Shutdown aren't offered, and Kick and Ban
   wait until they're seen answering.
6. **2026-11-23:** the RCON screen's chips are now the server's own `help` (`conan-rcon.md`, amendment
   of that date), replacing item 5's fixed three once RCON has connected in a run.

## Amendment — user direction, 2026-11-23: the Logs and RCON screens are drawn as the original's

The user, with screenshots of the frozen app beside ours: "What you've built looks cluttered and
busy. It's persisting stuff far past its necessary run. Same with Logs. Our window is too short in
logs. And you've pretty much failed to keep the visual identity that I asked you to." The engineer
had drawn both screens from this spec's panels instead of the original's own screens; corrected:

1. **Both are console screens, not cards:** a bar across the top, then the console filling the rest of
   the window (`consoleScreen`). Logs: the two sources in one pill (SteamCMD | Server console), the
   live mark, the log's file name, Clear. RCON: the title, RCON's state in a quiet chip, Clear; the
   callout with Open server console while RCON can't be talked to; the cheat sheet in one row that
   scrolls sideways; one plain console; the line and Send at the foot.
2. **The RCON console shows this run's lines only,** as the original showed one session, and nothing
   while no server runs; Clear hides what's there. The journal still keeps every line (decision 30),
   and ↑/↓ still recalls earlier ones.
3. **Before a screen is shown to the user, it's compared with the original's screenshot of the same
   screen.** Where they differ, the difference is one the user decided, and named.

## Amendment — user decisions, 2026-11-23, later: the header as the original's

Asked after the comparison of the same date: "Deploy is a feature we are adding, so it can stay. I'm
okay with the new icon. I would like the version stamp readded. I would like my old layout of
buttons. I think reducing it down to Stopped again would be fine."

1. **The header's controls in the original's order:** Start · Stop · Restart, then Update apart and lit
   (primary). Adopt, for a Foreign server, still comes first when shown.
2. **The version stamp beside the name:** "Conan Exiles · v2.0.0", the commit it was built from on
   hover (`CLAUDE.md` §14). The build fails rather than show a made-up commit.
3. **The pill says just "STOPPED"** while stopped; how the last run ended is on hover. Other states keep
   their few words (a reason, how long).
4. **Unchanged by the user's word:** the "M" emblem, Deploy on the rail, Scuttle at its foot. The rail's
   "Saves" and the status strip's capabilities weren't answered; they stay as they are until asked.

## Amendment — user direction, 2026-11-24: Home redrawn against the original's screenshots

The user's screenshots of the original app (`pz-frozen`, taken 2026-11-23; not kept in the repo, since
they show a public address and passwords) were compared with Home, and Home was redrawn to them:

1. **Essentials:** one field to a row, each with the original's line of description; region labelled
   with its code ("1 — North America"); PvP a switch.
2. **Network & RCON is its own card,** with its icon: the ports side by side, Enable RCON a switch on the
   right, the RCON port and password side by side. No multihome (declined, 2026-11-22).
3. **Save settings sits under both cards.** The original's pointer to the Settings tab waits for A7.2.
4. **Quick actions** in the original's shape: Check for mod updates the card's width, Broadcast and
   Send, the RESTART WARNING row. It takes the title "Quick and Scheduled Actions" when A9 joins it.
5. **Uptime is its own chip beside the pill** while Running; the pill no longer says how long.
6. **Passwords (the user):** a set password shows as a mask in its box; an eye beside each (join,
   admin, RCON) shows it in the box itself, read through the Overwatch only when opened. Nothing is
   written before Save.
7. **Mods stays as it is (the user):** the pictures are an intentional design, iterated on; Copy
   modlist and Re-check are not brought back.

## Amendment — user decision, 2026-11-25: the passwords live in Essentials only

The join and admin passwords were shown twice: in Essentials and on the Server card. The user chose
Essentials: each password there has its eye and a copy button (RCON's too), and the Server card keeps
state and connect details only.


## Amendment — user decisions, 2026-12-01: the Settings screen (step A7.2a)

Decided in `conan-settings-screen.md` (LOCKED 2026-12-01), drawn here:

1. **Settings is on the rail.** The screen is one framed card: a head with "Settings", the game's chip, a search across every tab and **Save settings**; the tabs with their counts; titled groups of rows, each a label with its key under it and its control beside it; a side pane with the chosen setting's description, category and file; a foot with the unsaved count, **Discard**, and whether a save is written now or waits for the next stop.
2. **What a row holds comes from the Overwatch** (`settings_sheet`): label, description, group, kind, range and list names are its catalogue's. The window greys Save only by `can.set_settings`, and checks nothing itself.
3. **Unsaved values are kept across tabs and searches** until saved or discarded. A save that's queued offers the same **Restart now / Later** as Home (`RestartOffer`).
4. **A row's queued edit or conflict** is shown under it as on Home, with the same Keep mine / Keep the file's (`SettingStanding`, one component for both screens).
5. **The passwords** show their eye and copy as on Home (`keyring`, one owner for both screens). A secret's box left blank isn't changed; removing the join password stays on Home.
6. **The sheet is read again** every 5 s while shown, on a tab or a search, and after a save or a resolve: the server rewrites its files in-game. A failed read stops the timer until a tab is chosen.
7. Not yet: Raw files (A7.2b) and the two hours grids (A7.2c); Max players is a box, not the original's slider (decision 7).
8. **2026-12-02, against the user's screenshots of the original:** the tabs carry the original's glyphs; the search, with its glass, sits beside the chip and Save is alone on the right; the side pane follows the setting hovered or focused, as the original's; group titles are amber; number boxes are narrower than text boxes; the original's row and pane measures. Raw files joins the tab bar's right end with A7.2b. The key under a label is the file's key (`PlayerXPRateMultiplier`), where the original showed its own id (`xpRate`): the file's is what the raw view and the server's own panel name.
9. **2026-12-02, the user: Home keeps no copy of anything.** "It should read from the settings, and be able to write back into them, but never its own independent copy." Home's Essentials and Network & RCON are the catalogue's rows (`essentials.rows`, the same `SheetRow` the Settings screen gets): label, description, list and value come from the Overwatch, drawn by the one `SettingControl`, with typed values held as drafts beside the rows. Max players is a setting like the rest, saved by `set_settings`; `set_launch` now carries only the game and query ports (a protocol change: `max_players` left `SetLaunchParams`, `LaunchSet` and the CLI's `set-launch`, and `set-setting` takes any setting).
10. **2026-12-02, the user: a Save on each card.** Home's Essentials and Network & RCON each carry their own **Save** in the card's head, beside "● Unsaved", and save only that card's changes; the other card's stay as typed. The Restart now / Later offer sits above the cards, and the line saying whether a save is written now or waits for the stop sits under them. (The Settings screen's Save is already in its fixed head.)

## Amendment — user go-ahead, 2026-12-02: the Raw files view (step A7.2b)

Built to the locked raw-view rules (`conan-config.md`, the amendment of 2026-11-18) and the plan the
user was shown on 2026-12-02:

1. **The original's shape** (`RawFiles.svelte` at `pz-frozen`): "📄 Raw files" is the Settings screen's
   last tab, set apart at the right in the info tone; while it's open the search and Save settings
   step aside. Its head holds the file picker (locked while there are unsaved changes, "save or
   reload to switch files"), the file's path, and Find in file with its match count and **Next**
   (Enter too), which selects the match and scrolls it to the editor's middle. Under the text:
   **Save**, "● Unsaved changes", and **Reload**. The original's "Adopt existing ini…" isn't carried.
2. **The files, the text and the mask are the Overwatch's** (`raw_file`): it names the four inis, and
   shows every set password (`ServerPassword`, `AdminPassword`, `RconPassword`, wherever they are)
   masked. A masked value left as it is isn't an edit; the mask is never written.
3. **A save sends the text shown and the text as edited** (`save_raw_file`). The Overwatch compares
   them key by key (`collation`): a value changed, a key added (written at its section's end, a new
   section at the file's end) or a key taken out each becomes the edit a field makes, checked as that
   field's value is, and written now or queued with its base as `set_settings` does. Anything else
   (a comment, a header, a blank line, keys moved, a repeated key such as `Paths=` added or taken
   out) is refused with the line named. RCON's password can be changed, never taken out.
4. **An edited key whose line changed since it was shown** is refused: read the file again. Other
   keys changing meanwhile don't stop a save.
5. **Queued edits for the file's keys** are listed above the text with the same Keep mine / Keep the
   file's / Drop it as the other screens (`SettingStanding`); one that takes a key out says so.
6. **One key, one name:** a key the catalogue names keeps its article's id, a `[ServerSettings]` field
   its `other:` id, and any other key an `ini:` id (`ini:Engine.ini[Core.System]Paths#3`), so an edit
   made on any screen is the same queued edit.
7. **The raw view shows files up to 24 KB:** a save carries the file twice inside the conduit's 64 KiB.
   The install's largest, `ServerSettings.ini`, is 8.3 KB.

## Amendment — user decisions, 2026-12-11: the hours grids (step A7.2c)

Decided in `conan-settings-screen.md` (amendment of 2026-12-11), drawn here: each of the PVP tab's two
schedules sits under its Restrict switch as the original's: its label with "weekly · server-local
time", then a framed table of Day, Active, Start and End. A day whose Active switch is off is dimmed.
Each cell is its own setting (`pvp_hours.monday.start`), with the screen's one Save and drafts; a
day with an unsaved cell carries "●", and a cell's queued edit or conflict is listed under the table.
Times come from the Overwatch as `HH:MM` and are typed in the system's own time box (12-hour where
Windows uses it, as in the screenshot); the Overwatch writes them packed (`1600`). A search finding
some cells draws them as a table of the days found. The side pane names the grid and the cell's key.

## Amendment — user decision, 2026-12-22: a waiting conflict blinks

When a queued setting edit meets the server's own change at the stop, nothing used to point at it:
the conflict waited on its row only. The user asked that it blink: **the rail's Settings entry
blinks** in the `warn` tone while any conflict waits (the snapshot's `setting_conflicts`), and
**inside Settings, the tab that holds it blinks** (`TabCount.conflicts`; the Raw files tab for a key
no tab holds, `raw_conflicts`). Each names the decision on hover. It stops once the user keeps one
value. Under reduced motion the highlight is steady.


## Amendment — user direction, 2026-12-23: the Logs screen's filtered views and ToT Chat

The user, comparing Funcom's launcher: "their logging tabs kinda kick our own asses", and "Common
sense shows us what we need to change and expand"; then for ToT Chat, "Point it towards ToT's chat
with a clear separation". The lines each view keeps are from `docs/evidence/conan-log-views-2026-12-23.md`.

1. **The pill gains Errors, Players, Chat and Mods** between Server console and SteamCMD. Each is a
   view of the same server log, filtered in the Overwatch (`sieve`), read **from the start of the
   run's log**, not its last 160 KB.
2. **Chat shows two panes, titled apart:** Game chat, from the server log (local and global look the
   same there), and **ToT Chat**, read from ToT's own save file (`scuttlebutt`, the `tot_chat`
   method), oldest first and **without times**, which ToT doesn't keep. A ToT file that can't be
   read says so and why; it's never shown as an empty chat. **Only what's said to everyone is shown,
   never a private message** (the user: "Only Global and Local though, never private messages"):
   a ToT message with a recipient is dropped in the Overwatch.
3. **Journal** (user: "Go ahead with them", 12:10 UTC): a tab after Mods showing the Overwatch's
   journal, every decision and its reason, one readable line each (time, event, `key=value` facts),
   its last 160 KB then on, like the console.
4. **The status strip carries the run's vitals** while a run is watched: the machine's load (all
   cores), the server's CPU and memory with its peak, and its reads, writes and other I/O since it
   started, all from the Overwatch's look at the process. Uptime stays the chip beside the state.

## Amendment — user direction, 2026-12-24: the Setup & paths box (step A8)

1. **Setup sits under the settings in Home's left column, at their width,** not across both
   columns (user: "Reduce it's width to match the box above it"). This replaces the Setup rows of
   the 2026-11-19 tables above.
2. **It is collapsible and starts closed,** as the old launcher's box: a chevron before the title,
   the whole head opens it, and the install's path shows at the right while closed (user: "Make
   the section collapseable"). Its paths are read each time it opens.
3. **Its danger controls are red at rest:** the "also delete Conan's rolling backups" switch and
   Wipe world, in the same danger red (user: "Red out the toggle and wipe world"). The shared look
   gains a danger switch and a `hazard` button for it.
