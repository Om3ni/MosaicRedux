# Conan: RCON, step A6

Step A6 of Milestone A (`build-plan.md`, the Milestone A table): the RCON console, the RCON switch
and password, and broadcast. Settled already, and not reopened here: decision 4 (a full RCON
console, since some mods can only be tested through it), decision 21 (Mosaic turns RCON on and the
user chooses the password, beside the ports; written to `Game.ini` only while Stopped; free
typing, history and a cheat sheet of Conan's standard commands; no saved commands per mod) and
decision 30 (the journal keeps each command, its outcome and the reply; the password is masked)
in `conan-dev-workflow.md`; the keys, `Game.ini` `[RconPlugin]` `RconEnabled`, `RconPort`,
`RconPassword` (`docs/evidence/conan-essentials-2026-11-19.md` row 10); and that **RCON is never
part of a stop or a save** (`CLAUDE.md` §4 and §9: a stop is `WM_CLOSE`; RCON is only for
warnings).

Recommended by the engineer. **Decided (user, 2026-11-22, 03:40 UTC): "yes to all"**, with item 7
changed to three tries; the evidence run (§2) approved the same message ("install approved"). The ❓
below stand as the record of what was asked.

## 1. What's known, and what isn't

**Known:** the three keys and their values on both installs (RCON off, port 25575, no password);
that Funcom's launcher uses one RCON verb, `broadcast`
(`docs/evidence/conan-official-launcher-shutdown.md` finding 2).

**Not known, *verify* before anything is built on it.** The frozen app's client
(`pz-frozen`, `src-tauri/src/rcon.rs`) and its Conan cheat sheet are leads, never evidence
(`CLAUDE.md` §1):
- that Conan speaks Valve's Source RCON over TCP on `RconPort`, and when the port opens (the
  frozen app: "once it has fully started");
- what authentication answers, right and wrong, and what `RconMaxKarma` (present in the DSL
  install's `Game.ini`) does to a client that fails: a lock-out of the address is the risk;
- whether a connection stays open across commands (the frozen app: Conan "answers then closes
  the connection"), and whether a long reply comes in several packets;
- **whether Conan accepts two RCON clients at once** (the build plan's question for A6);
- which commands exist and what each answers: the frozen app lists `ListPlayers`, `broadcast`,
  `saveworld`, `kick`, `ban`, `DoRestart`, `shutdown`.

## 2. 🖐 The evidence run, first

On the DSL test install (`live-proof-install`), approved at the time: while Stopped, back up
`Game.ini`, set `RconEnabled=True` and a throwaway password, start the server; with a probe of my
own (read the replies, send nothing destructive), observe the port's opening against the
server's readiness, a right and a wrong password once each, a held connection and a second one at
once, `ListPlayers`, `broadcast` with nobody on, and `help` if it exists; then a verified stop and
`Game.ini` restored byte for byte. Never `shutdown`, `DoRestart` or `saveworld`. Written to
`docs/evidence/conan-rcon-<date>.md`.

## 3. Decisions

1. ❓ **Who holds the connection.** *Recommended:* the Overwatch alone, one client per install,
   `rcon::Target::resolve` the one answer to "where is RCON?" (`CLAUDE.md` §6.2). The window sends
   a command to the Overwatch (`rcon_command`), operator only; an observer can't. RCON's
   standing is a capability in the status strip (`ui-spec.md` §1). It connects only once the
   server is Running, and RCON lost or refused changes no state and stops nothing. *The
   alternative:* the window connecting itself, which would put a second client on the server
   and the password in the webview.
2. ❓ **The switch and the password.** *Recommended:* on the RCON screen until A7's Settings
   exist, written to `Game.ini` only while Stopped by the format's own rules
   (`conan-config-writes.md`), and **refused while Running** with "applies at the next start: stop
   first". A7 brings the queued-edit path for every setting, this one included. The password is
   the user's, masked, and never in a snapshot; the window shows only whether one is set, and
   reveals it through the same reveal call as the join password. An empty password with the switch
   on is refused. The port's collision check joins the start's preflight (*verify* that the
   server binds it).
3. ❓ **Commands that end or restart the server are refused** at the Overwatch: `shutdown`,
   `DoRestart` and any other the evidence run shows to end the process, each answered with "use
   Stop (or Restart), which waits for the save and verifies it". *Why:* an RCON shutdown would end
   the run outside the Overwatch's verified stop (regression cases 1 and 2), and Mosaic would
   class it "Stopped outside Mosaic". *The alternative:* allow them, and let the journal say who
   asked.
4. ❓ **History is the Overwatch's,** read back from the journal (`rcon_history`, the last 200
   commands with their replies), so it survives the window closing and shows what a schedule
   broadcast too. Each reply is journaled up to 16 KiB, longer ones cut and said so; a reply over
   the conduit's limit is sent in parts (`TODO.md`, the 64 KiB line).
5. ❓ **The cheat sheet holds only commands the evidence run saw answer,** each with what it
   answered; a chip fills the command line, never sends it. No saved commands per mod (decision 21).
6. ❓ **Broadcast** is a Quick action on Home (`ui-spec.md`, Home's amendment): a line and Send,
   greyed by `can.broadcast` (Running, RCON on and answering). Schedules' warnings (A9) use the same
   call.
7. **Wrong password: three failed authentications in a row stop all tries** until the password or
   the switch changes, journaled once. No retry loop. **Decided (user, 2026-11-22):** "3 wrong
   password attempts", over the engineer's one. *Verify* in the evidence run that three failures
   stay under `RconMaxKarma`'s lock-out, if it has one; if they don't, it's raised again.

## 4. Proof

Unit tests on the packet codec and the refusals; a stand-in RCON server in the test fixtures for
the client's paths (refused, dropped, slow, several packets); then 🖐 the console against the DSL
server, approved at the time.

## Amendment — user decision, 2026-11-22: commands that act on the live world are allowed

After the evidence run (`docs/evidence/conan-rcon-2026-11-22.md` finding 12). Decision 3 refuses
`Shutdown` and `restart`, the two that `help` lists as ending the server (no `DoRestart` exists).
Asked about `sql <query>`, `exec`, `con`, `SetServerSetting`, `BuildingDestroy` and
`buildingquery … destroy`, which act on the live world without ending it and can't be snapshotted
first, **decided (user, 06:34 UTC): "Allow them."** Each is journaled as every command is
(decision 30), and the console says "acts on the live world; no snapshot first" and asks before it
sends one.

## Amendment — user decision, 2026-11-22: the switch and password are on Home

Decision 2 put the switch and the password on the RCON screen until A7. The user wants Home at
parity with the original app now (`ui-spec.md`, amendment of the same date): they're on Home's
**Network & RCON**, with the ports, as the original's form has them; the RCON screen keeps its
standing and the console. The rules are unchanged: written only while the server's files may be
written, the password never in a snapshot.

## Amendment — user decision, 2026-11-23: the cheat sheet is the server's own `help`

The user: "if you run the help command, it will print off a list of available [RCON] commands", and,
told how, "it's fine to do it that way". Replaces decision 5's fixed list: once RCON connects in a
run, the Overwatch sends `help` once (journaled as every line is, kept out of the console's history)
and the cheat sheet is what it lists, in its order, each chip filling the line with that command's
usage. Commands that end the server are left out (decision 3); those that act on the live world are
marked and still ask. Until `help` has answered, the sheet is List players, Broadcast and Help. A
mod's own commands appear with it (Tot!Admin's `totscript`, `totpop`), which the user notes means
their own mods can add RCON commands too.

