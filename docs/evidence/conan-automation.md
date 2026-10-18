# Evidence: automation — what the PZ app and Funcom's launcher do (2026-10-18)

Read-only. Sources:
- **PZ app** (frozen at tag `pz-frozen`, old repo): `src/lib/schedule.svelte.ts`,
  `src-tauri/src/config.rs`, `src-tauri/src/discord.rs`, `mosaic-serve-roadmap.md`,
  `mosaic-discord-hooks.md`
- **Funcom's DSL v1.10.00:** strings read statically from the binary (never run), its
  `DedicatedServerLauncher*` keys in the test install's `ServerSettings.ini`, and its session
  logs under `…\DedicatedServerLauncher\Logs\`
- **The Conan server:** its binary (static string search) and its logs in the DSL test
  install

## 1. The PZ app's automation

**It lives in the window.** A 1-second `setInterval` in the frontend (`ScheduleController`)
does everything. Close the window and scheduling, the mod check and Discord detection all
stop. `mosaic-serve-roadmap.md` already called for moving it "to a backend event loop" (P3).
It never happened.

| Job | Behaviour | Config (defaults) |
|---|---|---|
| **Scheduled restart** | slots = `HH:MM` local time + a weekday bitmask. When the next slot comes within the warning lead, the countdown arms. At zero it calls the restart. | `restart_enabled` false; `restart_slots` empty; editor in 5/2 or per-day mode |
| **Warnings** | list of `{at_secs, message}`; `{t}` = the humanised time left. The lead = the largest `at_secs`. Each fires once via RCON `broadcast` + Discord. Points already past at arm time are skipped. | `default_warnings(300)` = 5m, 2m, 1m, 30s, 10s, "Server restarting in {t}." |
| **Abort** | cancels; broadcasts "Restart aborted — carry on!"; the same target doesn't re-arm | — |
| **Server gone mid-countdown** | cancels *without* marking the slot handled, so it re-arms if the server comes back in time | — |
| **Missed slots** | crossing check over `(last tick, now]`. ≤ 15 min late → restart now; older → "missed" toast. (The cause was WebView2 throttling a minimised window to ~1 tick/min, plus sleep.) | `MISSED_FIRE_WINDOW_MS` = 15 min |
| **Busy** | no arming while updating/busy/switching; a slot that passes during a busy span is caught by the crossing check afterwards | — |
| **Mod update check** | every N min while running: `checkModUpdates` (re-validates Workshop mods). Found → toast + Discord + arm a countdown at the full lead. Offline errors are skipped silently. | `mod_check_enabled` false; interval 30 min (clamped 5–1440); `mod_check_auto_restart` true |
| **Staged config** | a raw config saved while running is staged; arms the same countdown once per staged-file set. **Abort keeps the stage** (it applies at the next stop) and doesn't re-arm until a new save. | — |
| **Intelligent skip** | after a mod/config restart, a scheduled slot within N min of it is skipped | `mod_restart_skip_window_mins` 120; 0 = never |
| **Discord** | one global webhook; embeds per kind: starting, up, down, stopping, restarting, warning, modupdate, checking (opt-in heartbeat), startfailed (fenced stderr). Edge-triggered by the frontend. | `enabled` false; `on_update_check` false |
| **Crash recovery** | **not built.** Decided 2026-07-17: auto-restart an unexpected death, capped at 5 consecutive attempts, then LOCK OUT + Discord "needs a human"; counter resets after ~2 min of healthy uptime. | — |

The Discord multi-hook spec (`mosaic-discord-hooks.md`, 2026-07-18) locked these: a **list of
hooks**, each subscribing to **curated streams** (`status`, `ops`, `heartbeat`, `audit`), **no
per-event toggles**, **outbound only**, log-derived posts batched (webhook rate limits).

## 2. Funcom's launcher (DSL)

### Settings, decoded

The DSL keeps its settings in the server's own `ServerSettings.ini` as
`DedicatedServerLauncher*` keys. **Times are seconds; the time of day = value mod 86400.** The
base varies between writes (172800, then 86400), but both decode to the same values:

| Key | Raw | Meaning |
|---|---|---|
| `AutoRestartEnabled` | False | scheduled restarts off |
| `AutoRestartTime` | 194400 → 108000 | base time **06:00** |
| `AutoRestartPerDay` | 1 | restarts per day, evenly spaced from the base time ("2 will restart it every 12 hours") |
| `AutoRestartMinimumUpTime` | 180000 → 93600 | **2 h** |
| `AutoRestartWarningDelay1/2/3` | 173400 / 173100 / 172920 | **10 / 5 / 2 min** before |
| `AutoRestartWarningMessage1/2/3` | (empty) | the three RCON message slots |
| `BackgroundCheckDelay` | 173100 | mod check every **5 min** (logged: "Setting the background mod check to every 5 minutes") |
| `AutoUpdateStrategy` | 1 | 0 "Don't Auto-Update on Restart", **1 "Auto-Update On Restart"**, 2 "Check for Updates and Restart" |
| `StartIfNotRunningEnabled` | False | restart a server that isn't running and "was not manually stopped" |
| `BackupEnabled` / `BackupTrimmingLimit` | False / 7 | backups after the server stops; keep N days |
| `ScriptExecute` | 0 | "Don't Run Scripts" / .bat before or after backups |
| `DiscordEnabled`, `DiscordWebHooks`, `DiscordUsername`, `DiscordTimeStampsEnabled` | off | — |
| `ServerReadyMessage` / `ServerRestartedMessage` / `ServerShutdownMessage` | (empty) | custom Discord texts; default "Server {servername} is Ready: {steamconnect}" |
| `ZombieCheckEnabled` / `ZombieCheckTimeDelay` | (not set) | opt-in force-kill; see §3 |

### Behaviours (binary strings, verbatim)

- **Minimum uptime:** "used to avoid restarting the server if it was already just started
  recently. If for example a mod check detected a new version and your server restarted to
  install the update, you don't necessary want your automatic planned restart to trigger 30
  minutes later." Also logged: "Skipping today's auto-restart". Same purpose as PZ's
  intelligent skip, but keyed on **server uptime** instead of "the last mod restart".
- **Early shutdown:** "No players are connected, initiating early shutdown." (already in the
  locked lifecycle doc §5)
- **Delayed restart** (manual hourglass button): "fast forward in time to your first warning
  messages and continues from there". "Delayed Restart aborted". Next to an immediate
  **Restart** button.
- **Check for Updates and Restart:** "If the check is successful, then the server will enter
  the delayed restart mode and eventually send warning messages." Logged as "Found some
  elements to update: %s: Auto Restart has been started".
- **Keep running:** "Server is not running, auto-start is enabled, the server was not manually
  stopped: Launching the startup procedure". No attempt cap appears anywhere in the strings.
- **Server-requested restart:** "Found a 'RequiresRestart.txt' file with the following
  content: %s", "The server requested a restart: ", "The server needs to redeploy and restart
  for the following reasons:". See §4.
- **Reattach:** at launch it finds the running server and logs "Server is running", then
  "Server process ID has changed from %u to %u (possibly restarted)".

## 3. Observed: the DSL's Zombie Check calls a healthy shutdown "not answering" (2026-10-18)

The DSL session log (`…13.44.40-0182-pid33416.txt`) set against the server's own log
(`ConanSandbox-backup-2026.10.18-13.48.02.log`), all UTC:

| UTC | Source | Event |
|---|---|---|
| 13:25:31 | server | boot (server started outside the DSL) |
| 13:43:57 | 2nd server | a **second** server launched in the same install (empty command line) → "Server already running, please close previous instance." → exit code 1 |
| 13:44:02.487 | server | `Engine exit requested (reason: Win RequestExit)`, `RequestExit(0)`: a clean exit, not requested by any launcher |
| 13:44:02.777 | server | network shut down; **log silent** from here |
| 13:44:05 | 3rd server | another launch → same refusal, exit code 1 (the first was still tearing down) |
| 13:44:40 | DSL | starts; reattaches ("Server is running", PID 14268) |
| 13:44:56 | DSL | "Shutting down the game server" (the server is already exiting) |
| 13:45:40.668 | DSL | **"The Game Server is not answering - Been a Zombie for 1 minute, 300 milliseconds"** |
| 13:47:38.070 | server | `LogExit: Preparing to exit.`: the silent phase ends |
| 13:47:38.778 | DSL | **"The Game Server is answering again after being Zombie for 2 minutes, 58 seconds"** |
| 13:48:02.927 | server | `Log file closed` |
| 13:48:03.844 | DSL | "Server is stopped" → SteamCMD (app + 5 Workshop items) → start at 13:48:18 |

What this shows:
- **The vendor's Zombie Check flags a healthy graceful shutdown.** "Answering again" lands
  0.7 s after the log resumes, and a query port can't answer after the net driver shut down at
  13:44:02. So its liveness signal is almost certainly **server log activity**. Had the check
  been enabled with a delay under ~3.5 min, it would have force-killed a save-in-progress
  exit. This is the failure that plan §5 rule 8 and the locked lifecycle rule ("stalled +
  not answering", never "N minutes") prevent. The server was using ~1 core throughout such
  phases (2026-10-17 samples), so it was never "stalled".
- **The server guards its own install:** a second launch while one is alive, *including
  while it's tearing down*, is refused ("Server already running, please close previous
  instance.", exit 1). A restart that launches before the old process has exited fails.
- **A clean exit can come from outside any launcher:** `RequestExit(0)` with the full exit
  sequence (`Log file closed`). A crash watch that treated every unrequested exit as a crash
  would have restarted a server someone had just closed on purpose.
- **The DSL tails the server log:** it notices log truncation ("size reduced from 723470 to
  80436 bytes") and mirrors lines such as `LogNet: Player disconnected`.

## 4. The server binary

- **`RequiresRestart.txt`:** the Shipping binary contains `RequiresRestart.txt` and "Deleted
  RequiresRestart.txt" (UTF-16). So the server can create and delete a restart request that
  launchers watch for. **The trigger is unknown.** The string sits among `dw.*` console
  variables. It has never appeared on this machine, in any install or log.
- **`ServerCommandLog.log`** (`Saved\Logs\`, rotated per boot like `ConanSandbox.log`): one line
  per admin-grade action, **with the player's admin status**:
  - `Player <name> used command: TeleportPlayer 1415095 893599 233400. (player is admin)`
  - `Player <name> used command: SpawnItem 9021050 1 (player is admin)`
  - `Player <name> used command: ghost (player is admin)`
  - `Player <name> entered movement mode Flying (player is admin)`
  - `Player <name> attempted to use command: MakeMeNormal (player is not admin)`

  That's a ready-made audit source. PZ needed a catalog and a filter to get the same thing.

## Unknown

- What makes the server write `RequiresRestart.txt`.
- Whether the query port's (A2S) player count is accurate for Conan. Early shutdown depends
  on it; verify at implementation.
- A keyless way to read the latest public build id of app 443030 without downloading.
  Candidate: SteamCMD `+app_info_update 1 +app_info_print 443030` (anonymous; reads metadata
  only). Compare with `buildid` in `steamapps\appmanifest_443030.acf`. Verify.
