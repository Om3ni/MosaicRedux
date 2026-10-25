# Evidence: plan review (2026-10-25)

## Scope and method

Read `CLAUDE.md`, `AGENTS.md`, `MOSAIC-PLAN.md`, all eight `docs/design/`
documents, all seven existing evidence documents, the old-repository audit and
`TODO.md`. `git status --short` and `git diff` were empty before this review.
`rg --files` shows a documentation-only tree: no implementation, callers, tests,
Cargo/npm workspace or `tools/gate.bat` exists here yet. Historical server
observations were read, not repeated. No live install was inspected or changed.

## R1 — SteamCMD isolation conflicts with the specified location

`CLAUDE.md` §3 forbids instances sharing SteamCMD. Lifecycle §6 has one manager
per install. Migration/release §2 specifies one fixed
`C:\Mosaic\Conan\steamcmd\` path, repeated in build slice 9.2. Two Conan
installs following those instructions would share that directory. Workshop
content being per install does not make the executable's caches and locks
per install. This is a document contradiction, not an observed runtime failure.

## R2 — Float32 conversion does not implement the documented equality

Config §4 says float32 comparison makes `0.5` equal `0.50000006`, and `1` equal
`0.99999994`. The observed rewrites in config-write evidence T2 are historical
facts; its conclusion that float32 comparison alone avoids false conflicts is
incorrect. A read-only Python standard-library check on 2026-10-25:

```python
import struct
for a, b in [('0.5', '0.50000006'), ('1', '0.99999994')]:
    aa, bb = (struct.pack('<f', float(v)) for v in (a, b))
    print(a, b, aa == bb, aa.hex(), bb.hex())
```

Output (little-endian float32 bytes):

```text
0.5 0.50000006 False 0000003f 0100003f
1 0.99999994 False 0000803f ffff7f3f
```

Each pair differs by one adjacent representable float32 value. Choosing a
tolerance is a policy decision: treating nearby values as equal can hide a
deliberate edit. No tolerance or replacement type rule was implemented.

## R3 — Interrupted operations lack an explicit recovery contract

Lifecycle §7 says a matching recorded identity becomes Running, or Stopping if
a stop was in flight. It does not specify how stop intent survives a manager
crash, or how a still-Starting process is reconciled against readiness. Build
2.3 lists Unknown → Running / Foreign / Stopped; 2.4's proof lists Foreign then
Adopt, but does not separately prove automatic reattachment of a recorded run.
Neither the lifecycle verification list nor the slice identifies the log
generation/offset belonging to the current run. A stale clean-exit marker is a
potential false-verification path. These are contract/proof gaps; no code exists
to establish whether they would become bugs.

## R4 — The game-update operation has no explicit build slice

Automation §3 requires a found server update to run countdown → verified stop →
snapshot → game update → start. Build 9.2 names Workshop downloads, 10.3 names
update checks and 11.1 names fresh provisioning. None explicitly owns applying
an update to an existing server, or proves snapshot failure and failed-update
behavior. The design specifies the capability; its implementation/proof is
unassigned in the build table.

## R5 — Completion proofs are not fully allocated

Plan §8 requires all 12 `CLAUDE.md` §11 regression cases on a real server.
The build table has many `—` proof cells and no case-by-case completion ledger.
Examples not explicit in its proofs: RCON-off stop, PID reuse, current-user pipe
access and observer rejection, two Conan instances, and interrupted-update
recovery. Slice 2.4 cites case 10 but describes a manager restart, which alone
cannot demonstrate malformed-request/version/observer rejection. Slice 10.6
cites case 9 but its stated proof only demonstrates schedules and Discord.
The rules still require these checks; this finding concerns traceability.

## R6 — Test-bench handoff is incomplete

The build plan's bench decision uses the old Mosaic install, then returns the
world to the DSL after Phase 4. Milestone A says the DSL is adopted, but no
explicit step retires bench ownership and adopts the DSL. Migration/release's
decision 1 still says DSL first. These can describe a bench stage followed by
daily use, but that relationship is not recorded as an amendment in the
migration document. The bench procedure relies on build parity and backups
checked on 2026-10-18, without an explicit fresh preflight before destruction.
The return-leg no-snapshot exception is an explicit user decision, not a new
flaw or permission for another occurrence.

## R7 — Dev Kit launch has two named owners

Lifecycle §8 says the manager launches and tracks the Dev Kit. GUI plumbing §4
lists launching the Dev Kit among shell conveniences. Slice 9.3 names the work
without resolving who launches it. That can produce duplicated launch/guard
logic unless the command owner and relay responsibility are made explicit.

## Model guidance used

Read the official [OpenAI model-selection guide](https://developers.openai.com/api/docs/guides/model-selection)
on 2026-10-25. It positions Astra for demanding analysis, GPT-6.1 Sol for complex
technical work balancing cost, and Luna for scoped work. The repository-specific
assignments are engineering recommendations, not measured model performance on
Mosaic. No model benchmark, model switch or delegation occurred.

## Updated 2026-10-25 — Claude included at the user's request

The user uses Claude and Codex equally and requested Fable, Opus and Sonnet in
the assignments. Read Anthropic's current
[model-selection guide](https://platform.claude.com/docs/en/about-claude/models/choosing-a-model)
and [model introduction](https://platform.claude.com/docs/en/intro). They identify
Fable 5.1 for demanding reasoning and long-running work, Opus 5.5 for complex
agentic coding, and Sonnet 5.5 for everyday coding and writing. The guide advises
testing actual tasks and escalating beyond Opus when needed.

These sources do not establish a Claude-versus-OpenAI winner on Mosaic. The
revised notes therefore distinguish preferred assignments from measured superiority,
include an alternative from the other family, and reserve Fable for difficult
recovery analysis or an independent high-risk review. Opus and Sonnet receive
implementation ownership, not just support work. Existing Luna tasks remain.
No Claude model was invoked; model access, account costs and comparative quality
were not tested. Same-family continuity may outweigh a theoretical model advantage.

## Updated 2026-10-25 — user decisions and development workflow

Source: the user's response to findings R1–R7, not a runtime observation.
R1's per-install SteamCMD recommendation was accepted. R2's investigation of a
bounded comparison and integer-looking float settings was accepted; no numeric
tolerance was selected. R3 must be defined explicitly so implementers do not invent
recovery policy. R5's proof allocation and R7's manager-owned Dev Kit launch were
accepted. The user wants an update check whenever the launcher starts; the exact
startup event and resulting install behavior need clarification.

The user removed the need for the old-world handoff/round trip: this is a personal
mod/development environment, not production. Persistence of newly created worlds
still matters. This does not authorize deleting any existing world now.

Reported workflow: Dev Kit work → compile/save → close Dev Kit → run the existing
Python deploy script → launch server → launch game. Requested additions: launch
Dev Kit and existing cook/push from Mosaic, resource diagnostics useful during that
work, suppress/terminate selected nonessential programs during cooking, and a
Funcom-launcher button. Exact diagnostic readings, process list and suppression
semantics are not yet established. Existing evidence describes cook output and
loading, not an API for reproducing the Dev Kit diagnostic window.

### Follow-up answers, same date

The user chose **manager startup and GUI open** for update checks. They want to
select the save to use rather than mandate a transfer between two installs. Their
current Funcom launcher is under
`C:\Users\micha\Downloads\DedicatedServerLauncher`; this is user-reported, not a
fresh path inspection or authorization to modify it. Requested diagnostics are
primarily memory pressure, cook progress log, a filtered warning/error list and
completion. No cook-mode target programs or termination policy were selected.

The user additionally requested a "SQL DB cracker" and verification for the selected
save. Inspection versus editing/repair is awaiting clarification. Conan's SQLite WAL
world format and the limits of integrity checks are established in `conan-saves.md`;
no new database inspection or repair was performed in this session.

**Updated 2026-10-25:** the user selected "Read-only explorer and verification":
tables, schema, filtered rows, read-only queries and integrity checks on a copy.
This resolves the scope question above; save editing and repair are not included.
