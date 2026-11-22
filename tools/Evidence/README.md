# Historical Conan evidence tools

These six scripts were copied byte-for-byte on 2026-10-25 from the session
scratchpad used for `docs/evidence/conan-official-launcher-shutdown.md`. They are
kept here so the binary and process observations can be reproduced. Their original
source was the `scratchpad/tools/` folder under the Claude session
`fdf0bf82-6d51-49c4-9e3c-294811a6d1c3` for `conan-server-launcher` in the
user's temporary files. SHA-256 equality was checked after copying.

| File | SHA-256 |
|---|---|
| `pestrings.py` | `5BE9EB067E374E90B7F8D24E2E6075CD9E31F1ABBA641B19054C14FDFD055850` |
| `pecalls.py` | `3C1808420FA5773DB531FC10720606A1343674219F4C12EDC494C341B5812617` |
| `pecalls_range.py` | `8D8695B01DA7C7C26005A1595A0BED895034F8188D96331FB2C70F265D330D24` |
| `pexref.py` | `267A0431A50033DDF911C84DBB023F681F6E5C8FBE3A3DCC38988F29A2DA70CC` |
| `findstr.py` | `B651D3C376CC5C427AEB7DDBCB11BBC22184B68D2C1A20FBF0B1D9C6D0E86A3D` |
| `watch-shutdown.ps1` | `03434871729E3E34E6B1EAF5162AE7593F85B5A2BD77FFCC8CA43B5A651FC265` |

The Python scripts read a binary; they never execute it. Run with `py -3 -I`,
for example `py -3 -I tools/Evidence/findstr.py <binary> <needle>`.
`pecalls.py` and `pecalls_range.py` target specific Windows x64 PE import shapes;
they are evidence tools, not general PE parsers.

`watch-shutdown.ps1` reads process counters and writes a CSV while the chosen
server process is alive. Its historical default root is a personal test install;
pass `-Root` and an absolute `-Out` outside this repository for any new run.
Do not run it as an incidental test of a live server. It does not start, stop or
modify the server. Review output paths and redact any process details before
sharing them.

## Written for Mosaic V2

`compare-process-facts.ps1` (slice 1.3, 2026-10-25) prints what Windows itself
reports about the processes running from an install. It reads through paths
independent of `mosaic-conan`: WMI for PID, parent, creation time, path, CPU and I/O;
`Get-NetUDPEndpoint` and `Get-NetTCPConnection` for ports; and a separate
`EnumWindows` for windows. Use it to check `mosaic-conan status` against Windows. It's
read-only and safe against a running server:
`powershell -NoProfile -ExecutionPolicy Bypass -File tools\Evidence\compare-process-facts.ps1 -Install <folder>`.

`pespawn.py` and `pecallees.py` (2026-11-08) read a binary's process-creation calls:
`pespawn.py <binary>` lists each `CreateProcess*`/`ShellExecute*` call site with the constants
stored on the stack just before it (creation flags, `STARTUPINFO` fields, show values);
`pecallees.py <binary> <from_rva> <to_rva>` lists the direct calls in a range of code and
marks the ones that reach those sites' functions. Pattern matching, not disassembly: a
constant is attributed to a field by its offset, and that attribution is stated as such. They
read only. Used for `docs/evidence/conan-start-2026-11-08.md`, update of the same date.

## Added 2026-11-19

`a2s-query.py` asks a server Steam's server query (A2S_INFO, A2S_PLAYER) on its query port and
prints the answers. It starts, stops and changes nothing. Player names are shown only with
`--names`, and are never committed or pasted into evidence (`CLAUDE.md` §8). Use:
`py -3 -I tools/Evidence/a2s-query.py 127.0.0.1 <query port>`.

`pak_index.py` (step A4.4, 2026-11-21) reads an Unreal `.pak`'s footer, its index and its full
directory index as data, and prints every `modinfo.json` entry it finds, with that file's name and
Workshop ids. It writes nothing and runs nothing. `--list` also prints every file the index names:
`python -I tools\Evidence\pak_index.py [--list] <pak> …`
(`docs/evidence/conan-pak-index-2026-11-21.md`).

`rcon_probe.py` (step A6, 2026-11-22) talks Source RCON to a server on `127.0.0.1`: one
authentication, a session of commands on one connection, or two clients at once, printing every
packet with its id, type and timing. The password is read from a file and never printed; it sends
only the commands named on its command line. Never name a command that ends or restarts the server.
`python -I tools\Evidence\rcon_probe.py (auth|session|two) <port> <password-file|WRONG> [command …]`
(`docs/evidence/conan-rcon-2026-11-22.md`).
