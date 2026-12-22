# Conan: the Settings screen, step A7.2 (LOCKED 2026-12-01)

Step A7's second slice (`conan-config.md`, step A7 opening of 2026-11-22, item 1): every setting,
grouped and searchable, and the editable raw view. Drafted by the engineer on 2026-12-01 from the
user's screenshots of the original app's Settings tabs (`pz-frozen`, taken 2026-11-23, not kept in
the repo) and the original's own settings list (`src-tauri/src/games/conan.rs` at `pz-frozen`, read
only). **Decided by the user, 2026-12-01** (02:24 UTC): see "Decisions" at the end. The ❓ below stand
as the record of what was asked.

Settled already, and not reopened: the files are the only truth; edits made while the server runs
are queued with their base and settled at the stop; a conflict always asks with three values; reads
never fail open; the writer changes only the edited lines (`conan-config.md` §1–§3); the raw view is
editable and a raw save becomes per-key edits, with what can't be expressed that way refused
(amendment of 2026-11-18); R2's float classes A and B (2026-11-19 opening, item 5); no profiles; no
multihome; Home's Essentials and Network & RCON (A7.1).

## 1. The original's Settings screen (what parity means)

- **A header:** "Settings", the game's chip, a search box across every tab, **Save settings** on the
  right.
- **Eight tabs with a count each:** General 9, Administration 10, Combat 8, PVP 10, Progression 5,
  Survival 7, Crafting 6, Building 9 (64 settings), and **Raw files** at the far right.
- **Within a tab, titled groups** (General: Identity, World; PVP: Core, Time restrictions, Avatars).
- **A row per setting:** its label, with the key under it in small type, and the control on the
  right of the label: a text box, a number box, a switch, a list (Region, Maximum nudity, Voice chat,
  Show online players) or, for Max players, a slider with a box.
- **A side pane on the right:** the selected setting's label, key, description and category.
- **Two weekly schedules** in PVP (PvP combat hours, raiding hours): a row per day, Active, Start,
  End.

## 2. Where the original contradicts the LOCKED schema (raised, not routed around)

`conan-config.md` §5 decided (2026-10-17): **no descriptions** (the key name, readably split),
**no ranges** (type-checked only, a range added only once observed in the in-game panel), types
inferred from the default values. The original has a hand-written label and description for each of
its 64 settings, groups, list choices with names, and ranges (`MaxAllowedPing` 0–500,
`KickAFKTime` 0–86400…). Parity needs an amendment to §5; it can't be built quietly beside it.

1. ❓ **Labels, descriptions and groups.** *Recommended:* amend §5 to allow **a catalogue of the
   original's 64 settings**, its labels, descriptions, tabs and groups carried over word for word, as
   Conan's own data in `games/conan` (one consumer: `CLAUDE.md` §5). Every other key in the files
   (about 150 more in `ServerSettings.ini`) shows under a ninth tab, **Other**, by its split name with
   no description, as §5 has it. A description is the original's wording, not evidence of what the
   game does; one found wrong is corrected with evidence. *The alternative:* §5 as it stands, every key
   by its split name, no descriptions: not the original's look.
2. ❓ **Ranges.** *Recommended:* **keep §5: no ranges**, except Max players' 1–200 (already Mosaic's
   own, A7.1). The original's ranges were never observed in the game; a range Mosaic enforces that the
   game doesn't would refuse a value the game accepts. Number boxes check the type only. *The
   alternative:* the original's ranges as given.
3. ❓ **List choices.** The original names `MaxNudity` 0 None / 1 Partial / 2 Full, `serverVoiceChat`
   0 Disabled / 1 Proximity / 2 Global, `ShowOnlinePlayers` 0 Hidden / 1 Clan only / 2 Everyone. Only
   Region's list is evidenced (`conan-essentials-2026-11-19.md` row 4). *Recommended:* show each as
   "number — name" (as Region is), and **confirm the names in the in-game panel during the live check**
   (§6); until confirmed, they're marked *verify* in the catalogue, and a number the list doesn't name
   is shown as itself, never rewritten.

## 3. Types and the float comparison

4. ❓ **Which keys are floats.** R2 forbids typing by a name, and the hosted file shows 47
   `…Multiplier`/`…Scale` keys written as whole numbers (`conan-ib-serversettings-2026-11-22.md` §1).
   *Recommended:* a key is a float if **the catalogue says so** (the original typed every multiplier as
   a number with decimals, and the in-game panel wrote `PlayerXPRateMultiplier=0.5`,
   `conan-settings-2026-11-22.md`, update of 2026-12-01) **or** the server has written it with a
   decimal point. Floats compare by R2's classes A and B; every other key by its bytes. A key of the
   Other tab that's never been seen with a decimal compares by its bytes, so the server's noise on it
   would show as a conflict, never be hidden.
5. **Class B is still unseen** (`0.5` stays `0.5`: it's exact in float32). The live check (§6) types
   `0.3` into the file while Stopped and reads what the server writes back.

## 4. The two weekly schedules

6. ❓ **PvP and raid hours.** Each is 7 day pairs, `PVPTime<Day>Start`/`End` and
   `PVPBuildingDamageTime<Day>Start`/`End`, all `0` on the test install, beside `RestrictPVPTime` and
   `RestrictPVPBuildingDamageTime`. **How a time is encoded isn't known** (minutes? `HHMM`?), nor
   where the original's per-day Active switch is stored (its code names an `…Enabled` prefix the file
   doesn't hold). *Recommended:* build the schedule grid only after the live check shows the encoding
   (the user sets one day's hours in the panel, I read the keys); until then the 28 keys are ordinary
   whole-number rows in PVP. *The alternative:* the original's grid now, on its unverified encoding.

## 5. What the screen shows and does

7. ❓ **The layout.** *Recommended:* the original's, as §1 describes, with Mosaic's rules: Save
   settings greyed by the Overwatch's `can.set_settings`; a save while the server runs is queued, and
   the same **Restart now / Later** as Home offers; a queued value shows "Queued" on its row, a
   conflict shows its three values with Keep mine / Keep the file's; secrets masked with an eye, as on
   Home. **Max players keeps Home's box,** not a slider (one control, one owner); the slider is
   cosmetic and can follow if wanted.
8. ❓ **Keys that aren't the game's.** `ServerSettings.ini` holds 33 `DedicatedServerLauncher…` keys
   (Funcom's launcher's own) and four the server keeps for itself (`ConfigVersion`,
   `BlueprintConfigVersion`, `CachedLandClaimRadiusMultiplier`, `CachedBuildingReplicationDistance`).
   *Recommended:* **neither shows as a field;** both appear in the raw view only, and a raw edit to them
   is allowed like any other (they're in the file). Mosaic never adds keys of its own (§1).
9. ❓ **The raw view's files.** *Recommended:* the four the doc names, `ServerSettings.ini`,
   `Engine.ini`, `Game.ini`, `Input.ini`, picked from a list, with find, edit and save (amendment of
   2026-11-18). `DedicatedServerLauncher.ini` isn't the server's (it's Funcom's launcher's): not shown.
10. **The engine generalises.** A7.1's queue knows eight named settings (`waybill::Setting`). A7.2
    needs any key: a setting becomes **its file, section and key**, the waybill and the protocol
    carry that, and Home's eight become catalogue entries. The waybill on disk changes shape, so it
    gains a format number; a waybill of the old shape that still holds edits is read and converted,
    never dropped. This is a protocol and persistence change (`AGENTS.md`), named here for the
    decision.

## 6. 🖐 The live check, before the fields that need it are built

On the DSL test install, approved at the time, the inis copied first and put back after:
- **A real conflict:** I queue `PlayerXPRateMultiplier` → 2 while it runs; the user sets it to 0.5 in
  the panel; at the stop Mosaic must ask, with base 1, yours 2, the file's 0.5.
- **Class B:** `0.3` typed into a float key while Stopped; read back after a clean run.
- **The list names:** the user reads Maximum nudity, Voice chat and Show online players' choices off
  the panel.
- **The schedule encoding:** the user sets one day's PvP hours in the panel; I read the keys.

## 7. Slices

11. ❓ *Recommended:* **A7.2a**, the engine generalised (item 10), the catalogue and the tabbed screen
    with search and the side pane; **A7.2b**, the raw view; **A7.2c**, the schedule grid once its
    encoding is known. Each closes with the gate, and A7.2a with the live check.

## Decisions (user, 2026-12-01)

The user: "I agree with this" (item 1), and for the rest: **"We can use Conan-server-launcher as a
source of truth for the settings. There was quite a bit of work figuring out what values are there,
and all of that still stands true. Including region values."**

1. **Decided:** the catalogue of the original's 64 settings, its labels, descriptions, tabs and
   groups word for word; every other key under **Other** by its split name. Amends `conan-config.md`
   §5 (amendment of the same date).
2. **Decided, replacing the recommendation:** the original's facts are the user's own, established
   while it was built, and stand as evidence (`CLAUDE.md` §1): **its ranges are enforced** as it
   gave them, beside Max players' 1–200. A value the catalogue's range refuses is refused at the
   Overwatch, with the range in the error.
3. **Decided, replacing the recommendation:** **its list names stand** (Maximum nudity, Voice chat,
   Show online players, Region), shown as "number — name"; no panel check is needed. A number a
   list doesn't name is still shown as itself, never rewritten.
4. **Decided:** a key is a float if the catalogue types it as a number with decimals, or the server
   has written it with a decimal point; floats compare by R2's classes; every other key by its bytes.
5. Unchanged: class B is still to be seen (`0.3`, §6).
6. **Answered by the original's code, so not a live check:** a time is **whole seconds past
   midnight**, server-local, in `PVPTime<Day>Start`/`End` and `PVPBuildingDamageTime<Day>Start`/
   `End`, and each day's Active switch is **`PVPEnabled<Day>`** and **`PVPBuildingDamageEnabled<Day>`**
   (`True`/`False`), Monday to Sunday (`src-tauri/src/state.rs` at `pz-frozen`, `parse_schedule_str`;
   the test install's file holds all 42 keys). *Correction:* the draft said the file didn't hold the
   per-day switches; it does. The grid is built as the original's, in A7.2c.
7. **Decided:** the original's layout; Max players a box, as on Home.
8. **Decided:** Funcom's launcher's 33 keys and the server's own four in the raw view only.
9. **Decided:** the raw view's four files.
10. **Decided with the plan:** the engine generalised to any key, the waybill given a format number,
    an old-shape waybill converted, never dropped; the protocol carries a key as file, section and
    key.
11. **Decided:** A7.2a fields and tabs, A7.2b the raw view, A7.2c the hours grid.

The live check (§6) is now **a real conflict on `PlayerXPRateMultiplier`** and **class B with
`0.3`**; the list names and the schedule encoding come from the original.

**Correction, 2026-12-02 (engineer; approved by the user 2026-12-12).** Item 3's "shown as 'number — name'" was the
engineer's wording, not the original's: the user's screenshots of the original (2026-12-02) and its
catalogue show Region's labels with their number ("1 — North America") and the other three lists by name
only ("None", "Proximity", "Hidden"). Following the user's decision that the original's facts stand, the
labels are now its own, word for word. Its search matched a setting's label and key, not its description;
Mosaic's now does the same.

## Amendment — user decisions, 2026-12-11: the hours grids (step A7.2c)

The user: "I wouldn't change any of your calls on this. They are the ones I would make."

1. **Decision 6 corrected: a time is HH×100+MM, not seconds.** Decision 6 took "seconds past midnight"
   from a comment in the original's Rust (`state.rs`, `read_schedule`), which only passes the number
   through. The original's grid editor, which wrote the file, packs a 24-hour clock as `HH*100+MM`,
   with its note "verified in-game: 16:00 → 1600, 23:00 → 2300" (`src/lib/components/ScheduleField.svelte`
   at `pz-frozen`). The user's established facts stand (decision of 2026-12-01), so HHMM it is. *Verify*
   on the next live run the user approves: one day's hours set in the in-game panel, the key read.
   The DSL install holds every hours key at 0, so it can't tell.
2. **Each cell is its own key**, saved as every other setting is: the same Save, drafts, waybill and
   conflict, so an in-game change meets a queued edit on that cell only. The original wrote each
   grid as one block.
3. **A time is 00:00 to 23:59;** anything else is refused at the Overwatch. An end before its start
   (a window over midnight) is kept as typed: how the server reads it is *verify*.
4. **The shape is the user's screenshot of the original (2026-12-02):** each grid under its Restrict
   switch, "weekly · server-local time", a framed table of Day, Active, Start, End, times as "12:00 AM";
   the two grids count as one setting each, so PVP counts 10.

## Update — 2026-12-22: the live check is done

- **The conflict:** passed. `PlayerXPRateMultiplier` queued `3` with base `2`; the user set `0.5` in the panel; at the stop Mosaic left `0.5` in the file and held the conflict (journal `setting_conflict`). It waited on its row only, so the user asked for a notice (`ui-spec.md`, amendment of 2026-12-22).
- **Class B with `0.3`:** `0.3` came back `0.3` through a full run; class B is still unseen (`docs/evidence/conan-float-0-3-2026-12-22.md`).
