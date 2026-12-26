# Remote access: Mosaic as a website — LOCKED (user, 2026-12-26)

**Status: LOCKED. The user made every decision on 2026-12-26 (§6). Nothing is built yet.** *Verify* marks
something not yet observed.

**What the user asked for** (2026-12-26): "I do want the full app presented to a website, and rcon and the
home page on the phone. Let's not outdesign the problem at hand." The model is the control panel every
game host gives: the owner makes sub-users, ticks what each may see and do, and everything is served from
one sign-in. "This is a game server. Not a banking system."

## 1. What it is

- **On a PC or tablet:** the whole Mosaic window, in a browser.
- **On a phone:** Home and RCON, laid out for a small screen.
- **One sign-in.** What you see after it is what your account is allowed.
- **Reached through ngrok,** at the address the user set up. No port is opened on the server.

```
browser ──HTTPS──> ngrok ──> Gangway ──the Overwatch's pipe──> Overwatch ──> game server
                             sign-in, sub-users,               every server rule and guard,
                             permissions, serves the app       exactly as for the window
```

**The Gangway** is one small program on the server's machine. To the Overwatch it is another window: it
connects the same way the desktop window does, as the same Windows user. Nothing about the Overwatch's
pipe changes. It runs with every window closed.

## 2. Accounts and permissions

- **The Owner** has everything, including the Users page, and can't be locked out of it.
- **Sub-users** are made by the Owner on the Users page: a name, a first password, and ticks.
- **The ticks** follow the app's own screens:

| Tick | Allows |
|---|---|
| Home | see status and players; start, stop, restart; check for updates; scheduled restarts |
| Broadcast | messages to players |
| Scuttle | end a server without saving |
| RCON | the console |
| Settings | server settings, including its passwords |
| Mods | the mod list |
| Saves | snapshots and restore |
| Setup | paths, wipe, mounting a world, new servers |
| Logs | logs and the journal |

- **The Gangway checks the ticks on every request.** A hidden button is not the guard: a request for
  something a person isn't ticked for is refused, whatever page sent it.
- **The Overwatch's own guards apply to everyone,** as they do at the desk: a snapshot before a wipe,
  mount or update; a save verified at stop; no settings written while the server runs.
- **Who did what** is recorded with the account's name, and shown on an Activity page.

## 3. Signing in

- **A user name and password** (user, 2026-12-26), as the hosts do. Passkeys, chosen for the earlier
  heavier design, could be added later.
- Passwords are stored scrambled (Argon2id), never readable. A sub-user changes their own; the Owner can
  reset anyone's.
- Wrong passwords slow the next try down, per account and per visitor.
- A sign-in lasts 30 days, with a Sign out button. Changing a password or removing a person ends their
  sign-ins at once.
- The cookie can't be read by page scripts and is sent only to this site.

## 4. The app in a browser

The window is a web page already; its desktop shell only relays requests. In a browser the same page talks
to the Gangway instead.

| In the window | On the website |
|---|---|
| Requests and live status | the same, over the Gangway |
| Folder and file pickers | a path typed in, since the files are on the server |
| "Show in Explorer" | hidden |
| Open a mod's Workshop page | an ordinary link |
| Choosing between servers | the same list |

- **It never shows a remembered state.** No connection means Unknown (`CLAUDE.md` §11, case 3).
- Text from the game (player names, RCON replies, logs) is always shown as text.
- The phone layout is new work: Home and RCON only, in one column.

## 5. What's deliberately left out

Decided with the user on 2026-12-26, after two rounds of outside review produced a much heavier design: a
game server doesn't warrant it. Not built:
- approval by face or fingerprint for each button
- a separate Windows account and separate pipe for the Gangway
- tests against a taken-over Gangway
- a terms page, visitor logging for the police, and Discord notices of each action
- defence against floods. Hosts can't stop those either.

**What's accepted:** someone who breaks into the Gangway, or steals the Owner's sign-in, can do what the
Owner can. The answer to that is the same as a host's: change the password, and restore a snapshot.

One thing found along the way is logged separately in `TODO.md`: on the development PC every Windows
account can change the server's folders (`docs/evidence/remote-access-boundary-2026-12-26.md`).

## 6. Decisions

**Made by the user, 2026-12-26:** ngrok on their Hobbyist plan; the full app on the website; Home and RCON
on the phone; the Owner and sub-users with per-user permissions; no heavier security than a host's.

**Also made by the user, 2026-12-26:**
1. A user name and password (§3).
2. The nine ticks in §2 ("looks correct yes").
3. This is built before the Hub ("the hub is for launching multiple games adn this is ops for the
   launcher"). Recorded as an amendment in `MOSAIC-PLAN.md` §3 and `gui-plumbing.md`.

**Asked separately:** new libraries (a web server and Argon2id), and anything on the live server.

## 7. Order of work

Each step ends with the gate and a report.

1. **The Gangway:** sign-in, the Owner's account, the Users page, sub-users and ticks.
2. **The app in a browser,** against the test server on this PC, through ngrok.
3. **The phone layout:** Home and RCON.
4. **The live server,** with approval. Mosaic has to be running the server there first; today Funcom's
   launcher does.

**It's finished when:** the Owner runs the test server from a browser off the home network with every
window closed; a sub-user sees only what they're ticked for, and is refused the rest even when asking
directly; a removed sub-user is out at their next click; and pulling the connection shows Unknown.
