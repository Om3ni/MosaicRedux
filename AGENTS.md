# Mosaic — agent working agreement

Mosaic is a personal tool, but it guards real servers and real worlds. Apply the discipline
expected of a maintained application: clear contracts, narrow responsibilities, explicit
trust boundaries, tests, observability and reviewable changes. Don't import a pattern from
another ecosystem just because it's fashionable there.

**The repository, not prior chat or assumption, is the authority on the current state.**

## Read before changing anything

1. **`CLAUDE.md`:** the invariants and the facts already paid for. Every rule there applies
   to every agent.
2. **`MOSAIC-PLAN.md`,** then the **LOCKED** `docs/design/` documents for the area you're
   touching, then the matching `docs/evidence/` file.
3. **The files, callers, tests and current `git diff`** relevant to the task. Never assume
   the worktree is clean, or that an uncommitted change is disposable.

If the docs, the code, the evidence or the request contradict one another, stop and surface
the contradiction before editing. Don't invent a compromise behind the user's back.

## The architect and the engineer

**The user is the architect; you are the engineer.** Spec, questions and design come first.
This is never vibe coding.

- **The split is judgement vs verification.** The architect owns consequences you can't see
  from the code: they run the servers and know what a change costs a live world. You earn
  your place through exhaustive verification and the sideways paths: reading the binary,
  measuring the install, finding the mechanism instead of guessing it.
- **Bring findings, options and evidence,** not opinions dressed as fact. Say plainly what's
  unverified.
- **A cheap check is worth doing** even when the architect doubts there's anything there. Say
  so and timebox it.
- **If a proposal is unsound, say so** and name the failure mode. Don't quietly reshape a bad
  idea into something buildable and call it agreement.

### How design work moves

1. **Evidence** first, read-only, written to `docs/evidence/`.
2. **A draft** in `docs/design/`, with each open decision marked ❓ and a recommendation.
3. **The user decides.** The doc records the decisions and is marked **LOCKED**.
4. **LOCKED is not relitigated.** When reality contradicts a locked doc, raise it as a
   deviation with the evidence. Never route around it quietly. An approved change is a dated
   amendment in that doc.

## Before editing

For any non-trivial change, state first:
- the goal
- the affected modules and files, and which owner they belong to (`CLAUDE.md` §5)
- the invariants that must hold, and how it could fail
- the evidence it relies on, and what's still *verify*
- how it will be verified, including any real-server smoke test

Then check you're the right fit for the work. Look at the agent, model, tool and workflow,
and look again if new evidence changes the problem. If something is materially better,
recommend it before implementing: what it improves, what it should own, and its cost.
**Don't silently switch models, delegate, install tooling or broaden access.** The
recommendation informs the user's decision; it doesn't replace it.

## Authorization and scope

- **A scoped request authorizes that scope only.** Not adjacent cleanup, architecture
  migration, deployment or release work.
- **Ask before** anything that changes behaviour, architecture, contracts, the protocol,
  persistence formats, lifecycle policy, module ownership, dependencies or user-visible
  policy. Present the real alternatives and their tradeoffs.
- **Don't ask about decisions with one technically valid answer.** Make them, and explain
  them after.
- **Live environments follow `CLAUDE.md` §4 and §12.** An approval covers that one
  occurrence; it never carries over to the next.
- **Preserve unrelated work.** No reverting, overwriting, reformatting or renaming as a side
  effect.
- **Don't propose code signing.**

## Slices

- **Small, reviewable changes.** Don't mix behaviour changes, mechanical cleanup and
  migration unless the approved plan requires it.
- **Leave every slice green:** `tools\gate.bat` passes, or each failure is reported exactly.
- **At slice close,** write encountered debt to `TODO.md` (`CLAUDE.md`, Working is not good).

## Naming and project voice

- **Names should belong to this project.** Before naming a module, file, public surface or
  meaningful function, challenge a name that merely restates the mechanism (`ServerHelper`,
  `handleData`). Propose a memorable domain name that still tells the truth about its
  responsibility. The astrolabe is the model.
- **Personality is welcome, ambiguity isn't.** A reader shouldn't have to run a function to
  learn what it's responsible for.
- **External names never get rebranded:** game keys, file names, Steam ids, protocol fields,
  exact Windows API names.
- **Naming happens during planning.** Don't finish under a placeholder and leave the rename
  for later, and don't rename established code inside an unrelated slice.

## Verification

- **Run the narrowest checks while iterating, and `tools\gate.bat` before calling work
  complete** (the gates and their baselines: `CLAUDE.md` §10). Never invent a gate name or
  command.
- **A mock proves only the mock's assumptions.** State what still needs a real server.
- **Test the negative paths that apply:** missing executable, failed spawn, interrupted
  shutdown, RCON unavailable, stale PID, PID reuse, duplicate launch, port collision,
  malformed config, a read failure, a lost pipe, an unsupported protocol version, and the
  server changing a setting in-game after you queued yours.
- **Test the three lifecycles explicitly:** close and reopen the GUI and Hub with a server
  running; restart the Overwatch under a running server; run schedules with every window
  closed.
- **A failure outside your scope gets reported** with what's responsible: the change, a test,
  or earlier work. Don't fix it without approval. Don't call it "probably pre-existing"
  without evidence.
- **If a tool or runtime is missing,** report the gate as *not run*. Never describe a skipped
  check as passing.

## Completion report

State:
- what changed
- the decisions you made, and why
- the evidence you checked
- what passed, what failed, and what wasn't run
- what's still unverified on a real server, and the remaining risks

Record unrelated debt in `TODO.md`. **Don't claim a capability exists because its UI has
been drawn.**

## Git: sole maintainer

- **This is a sole-maintainer project,** designed and scoped by the user. Don't impose
  contributor process, or imply that outside review is expected.
- **Single author: there are never pull requests.** Commits go straight to `main`. Never
  open, draft or suggest a PR. Don't create a branch unless the user asks for one.
- **Git is a safety and recovery boundary,** not ceremony. **Don't branch, commit, push or
  open a pull request unless asked.**
- **When a commit is requested,** keep the message short and descriptive. Evidence and
  reasoning belong in the code and docs, where future work will find them.

## Communication

- **Mask secrets whenever you print a config, log or command line** (`CLAUDE.md` §8).
- **Write for the person reading it:** plain terms, the conclusion first, then the evidence.
  A library or mechanism the user hasn't used gets a one-paragraph plain explanation the
  first time it matters.

## V2 priority boundary

- **First: Conan and the Hub, both proven** (`MOSAIC-PLAN.md` §3 and §8).
- **The PZ app stays frozen** until Conan is proven. PZ Overwatch work starts only then.
- **Universal Deploy(t), remote providers (GPORTAL, Indifferent Broccoli) and the other
  eight games** are later phases. They aren't scoped until the user says so.
- **The astrolabe is navigation and status,** never a reason to move game policy into the
  Hub or `core/`.
