# Evidence: where a Conan server's game and query ports come from (2026-11-01)

Read-only, for slice 4.1's port-collision check. No server was started, stopped or changed.
Only port lines were read from the inis; nothing else in them was printed.

## 1. The game's files name no game or query port

On the old Mosaic install (`C:\Mosaic\ConanExilesDedicatedServer`), the files in
`ConanSandbox\Saved\Config\WindowsServer` (`Engine.ini`, `Game.ini`, `ServerSettings.ini`)
hold one port key, `[RconPlugin] RconPort=25575` in `Game.ini`. There is no game port and no
query port in any of them.

## 2. Each run's command line and the ports it bound

Every `ConanSandbox*.log` on both installs, its `LogInit: Command Line:` line paired with the
ports the same log announced (`IpNetDriver listening on port N`; `LogServerStats: … QueryPort=N`):

| Install | Started by | Logs | Command line | Game | Query |
|---|---|---|---|---|---|
| `C:\Mosaic\ConanExilesDedicatedServer` | the old Mosaic | 5 (2026-10-17) | `-Port=7777 -QueryPort=27015` | 7777 | 27015 |
| the Funcom DSL test install | Funcom's launcher | 8 (2026-10-27 to 10-30) | `/Game/Maps/ConanSandbox/ConanSandbox -MaxPlayers=40` | 7777 | 27015 |

One more DSL log (`ConanSandbox_2.log`) has an empty command line and no ports: a run refused
at boot, as `conan-run-identity.md` describes.

**What this shows and doesn't:** with no switch and no ini key, the server binds 7777 and
27015 (the DSL rows). The old Mosaic's switches carried exactly those values, so **no log
shows `-Port`/`-QueryPort` honoured for any other value.** That is *verify* until a run with
a non-default port is observed.

## 3. The old Mosaic's pattern (`pz-frozen`, read only)

`C:\VSCodeProjects\conan-server-launcher\src-tauri\src\games\conan.rs`: `port_args` is
`-Port=`, `-QueryPort=` and `-MultiHome=`, with `port_keys: None` and the comment "Conan takes
ports on the command line, not in a config file". The ports are the app's own setting
(`config.rs`, `Ports`, defaults game 7777, query 27015, RCON 25575), passed at every launch
(`state.rs`, around line 584). It had no check that the ports were free before launch.

## 4. Other ports the server binds

7778 and 14001 are bound beside the query port (`conan-boot-process-facts.md` finding 5).
Their roles, and whether they move with `-Port`, are unknown.

## Updated 2026-11-08: the switches are honoured

The first Mosaic start booted the DSL install with `-Port=7787 -QueryPort=27025`, and the server
bound and announced exactly those (`conan-start-2026-11-08.md`, finding 1). The second
game-side port moved with the game port, to 7788; 14001 didn't move (finding 2).
