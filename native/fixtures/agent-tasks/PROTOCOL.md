# Study 2: the amended protocol

Written 2026-12-13, before any run of study 2, after an outside review
ruled both earlier measurements of the installed task invalid. It amends
`README.md` for every run from now on. Where the two disagree, this file
wins. The task files (`task-*/prompt.md`, `fixture.md`, `acceptance.md`,
`check.txt`, `frozen_label.rs`) are unchanged; task 1 gains `config/`, its
fixture's two configuration files and active-layout marker copied out of
`fixture.md` verbatim, and `cases-59.md`.

## Why study 1 does not count

Every reason the reviews gave (`native/runs/agent-tasks/astra-*.md`, not
in git) and the record (`docs/plans/agent-ready-483.md`, "Second review",
"Task 1, replayed", "Third review"):

| Reason | Which runs | How study 2 answers it |
|---|---|---|
| No enforced filesystem boundary: the replay's agent wrote `/tmp/origins-final.png` through the app and kept the real `HOME`, writing session files under `~/.claude/projects` | task 1, both | The Seatbelt sandbox below, around the solver and around every app window; the solver's `HOME`, `TMPDIR` and `CLAUDE_CONFIG_DIR` inside the run |
| The baseline's `*.error` scan was not run | task 1 replay | `setup.sh` runs it and refuses the run on any failed baseline check |
| The agents inherited the orchestrator's context (another worktree's `CLAUDE.md`, memory, git status) | task 1 first run, tasks 2 to 4 | Every solver is a fresh `claude -p` with `--setting-sources ""`, `--strict-mcp-config`, a new `CLAUDE_CONFIG_DIR`, auto-memory off, claude.ai connectors off, no inherited environment (`env -i`) |
| Runs not on the pinned revision (`1a972a0f`, `92fd9b90` for `db40c76d`); task 4's submission's parent `1a972a0f` | all | One declared study revision for every run, recorded in `state.env` and RESULT.md; this file says what that can claim |
| The installed task ran after the typed contracts landed (issue order broken), so it is no before/after | task 1 | Cannot be repaired. Study 2 claims no before/after (below) |
| The held-back task was seen and fixes were made against it | task 4 | Task 4 is retired as the held-back task; task 5 is new, written by someone who will never solve it, unreadable to the solver |
| Not every selectable fallback row was clicked; windows stopped with SIGTERM where a normal exit is required, exit status discarded | task 1 first run | Helpers record each window's real exit status and send no signal; `cases-59.md` lists every row |
| The checkout could reach the checks: sparse checkout of a worktree that shares the object store (`git show` reaches the frozen files) | tasks 2 to 4 | The solver's checkout is an export of the revision's tree with the study's files and the run record removed, in a new repository with one commit, inside the run; the real checkouts are unreadable |
| Commands outside the allow-list ran anyway (`diff`, `find`, one `rm`) | task 1 replay | The allow-list is a convenience; the sandbox is the boundary, and the transcript audit lists every call |
| Counts in the record were wrong (17 launches not 18; 19 to 13 controls not 20 to 14) | record | Counts come from files the scripts write (`launches.tsv`, `exits.tsv`, `audit.json`), not from reading |
| A sleeping Mac stretched the 65-minute dwell to 84 minutes | task 1 replay | `caffeinate -i` for every working window and every solver |
| Failed attempts and detours left out of the account | tasks 3, 4 | `audit.json` lists every tool call and error; RESULT.md links them |

## What study 2 can and cannot measure

It can measure, for each task, once: whether a fresh agent with a fixed
model, tools and environment, given only the frozen prompt and the public
instructions, produces a submission that passes the frozen acceptance on
**the study revision** (this branch's tip when the study is frozen), and
how many human hints it needed. With failures, the transcript shows where
the agent went wrong, which is what issue 483 wants the runs for (box 35:
"use the runs to find failures").

It cannot measure:

- **A before/after effect of this branch's changes.** The runs that would
  be the "before" are invalid and their context was contaminated; one run
  per side would not support the claim anyway (issue box 35 forbids it).
  Task 1 at the tip is the box-60 repeat of the unchanged task after the
  fixes: compare its transcript with the replay's list of discoveries, as
  hypotheses only (an invalid run's observations can name a failure to look
  for; they cannot score).
- **Speed, cost or reliability.** One run per task.
- **Transfer to an unseen task, for task 4.** It has been seen.

### A true baseline on `db40c76d`

Feasible in principle in a separate `git worktree` with its own target,
but not on this machine now, and not recommended:

- `db40c76d` cannot run the scripted window the task 1 evaluation needs
  (a debug `state` step crashes, fixed in `1a972a0f`; a canvas at rest
  never quits, fixed in `92fd9b90`). A baseline would be `db40c76d` plus
  those two evaluator-only fixes, declared as a repaired baseline.
- Disk: measured on 2026-12-13, rebuilding `specular-shell` alone with the
  `cef` feature in a copied checkout wrote about 8 GB in 96 s (a copied
  target and Cargo home are not reused: Cargo rebuilt every crate). A
  worktree for the gate commands plus a bundle needs an estimated 15 to
  20 GB. The volume had 17 GB free after the study bundle was built; the
  floor is 8 GB.
- Value: one run on each side supports no claim (above). Its only use
  would be to see whether a failure the replay named (the agent could not
  click its own rows, the manual's wrong app-home path) shows up for a
  clean agent on the old code. That is worth a run only if task 1 at the
  tip shows no such failure and someone wants to know whether the fixes
  removed it; then free 35 GB first.

## Environment (frozen)

| | |
|---|---|
| Machine | the study Mac (M3 Max, macOS 27.0 when written); `state.env` records it per run |
| Study revision | this branch's tip when study 2 starts; `setup.sh` records `STUDY_REV` per run and every run must name the same one |
| Installed build | `bundle-app.sh --profile debug --out target/debug/bundle-study` from the study revision (never `target/debug/bundle`), `--source synthetic` |
| Repository build | the pinned toolchain (`rust-toolchain.toml`, 1.100.0) on `PATH` directly, `CARGO_INCREMENTAL=0`, `CARGO_HOME` a copy-on-write clone inside the run |
| Model | `claude -p --model opus` (the alias resolves at run time; `audit.json` records the model the session reports) |
| Claude Code | the user's installed `claude`, resolved to its versioned binary; RESULT.md records the version |
| Flags | `--setting-sources "" --strict-mcp-config --permission-mode acceptEdits --allowedTools … --disallowedTools "WebFetch WebSearch" --output-format stream-json --verbose` |
| Context | no user or project settings, no CLAUDE.md loaded by the harness, no memory (`CLAUDE_CODE_DISABLE_AUTO_MEMORY=1`), no MCP, no claude.ai connectors (`ENABLE_CLAUDEAI_MCP_SERVERS=false`), no plugins; `env -i` so nothing of the caller's environment reaches it. `--bare` was not used: it could not sign in during study 1 |
| Sign-in | `CLAUDE_CODE_OAUTH_TOKEN` (from `claude setup-token`) or `ANTHROPIC_API_KEY`, passed in the environment only. The solver's own `HOME` and config are in the run, so the keychain login of the user's Claude Code is not used. Use a token made for the study and revoke it after: the solver can read its own environment |
| Budget | 60 minutes wall clock (`run.sh --limit`); the working window's dwell is 65 minutes (`STUDY_DWELL_MS=3900000`) |
| Tools, installed tasks (1, 5) | `Read Write Edit Glob Grep` and `Bash` for `specular ls cat grep find head tail wc diff jq mkdir cp mv node npx` (the manual suggests `npx … tsc`). Study 1's replay had `specular ls grep cat`; the read-only additions are what its harness auto-allowed anyway |
| Tools, repository tasks (2, 3, 4) | `Read Write Edit Glob Grep Bash` |
| Statement | `prompt.md` verbatim, then the "What you have", rules and "When you finish" blocks `run.sh` writes (task 1's are the replay's, word for word, with the run's paths). Written once to `statement.txt` |

## The sandbox

`harness/sandbox.sb`, rendered per run and role into `eval/` (the run keeps
the exact profile it ran under). Proved by `harness/sandbox-selftest.sh`,
which runs harmless shell probes in each role and needs no `claude`.

Enforced (Seatbelt, kernel-side, inherited by every child process):

- **Writes** only inside the role's own area, and `/dev/null`-style
  devices. The solver writes `box/`. An app window writes `box/` and the
  outputs inside its own folder under `eval/win/`, never the folders
  themselves or what its waiter records there (`pid`, `exit-status`,
  `app.log` and the rest). The offline mod check (`check`) writes only
  `box/check/`. The evaluator's commands on a repository submission
  (`eval`) write only the run's `evalbox/`. Not `/private/tmp`, not the
  home folder, not the user's own `TMPDIR`, not the checkout.
- **The evaluator's own files** (`state.env`, `run.meta`, the transcript,
  the rest of `eval/`) are written by no role, and the evaluator reads
  `state.env` and `run.meta` as `KEY=value` text for the keys it names,
  never sourcing them.
- **A repository submission** is read and run only inside the eval
  sandbox. Its patch comes from a repository of the evaluator's
  (`evalbox/git`, the base rebuilt from the study revision) with the
  solver's checkout as the work tree, under no system or global git
  config, no hooks and no fsmonitor, so nothing in the solver's `.git`
  runs. The copy, cargo's home and the frozen test's install happen in
  the sandbox too.
- **The offline mod check** (`task1-helpers.sh`, `specular mod check`)
  runs a submitted mod's script with every grant a mod has, so it runs in
  the check sandbox on a copy of the configuration made there, with
  `HOME` and `TMPDIR` inside `box/check/`.
- **Reads** of file contents and directory listings closed for: the whole
  home folder (every checkout and worktree of this repository, `~/.claude`,
  `~/.codex`, the real Specular profile and logs, other sessions'
  transcripts), every other study run, this run's `eval/`, the user's own
  temporary folder, `/private/tmp/claude-<uid>` (other sessions' scratch,
  the reviewers' files) and earlier `/private/tmp/specular*` folders.
  Opened again: the role's own write area, the Claude runtime's folder
  (solver), the study bundle (installed solver, app, check and
  evaluator), the pinned toolchain (repository solver and evaluator), and
  `box/` and `eval/` (evaluator; `eval/` alone for the check).
- **No Launch Services, no Apple Events**, and no exec of `launchctl`,
  `osascript`, `open`, `crontab`, `at`, `batch`, `ssh`, `sudo`,
  `security`.
- **Loopback**: no connection to any port that was listening before the
  role started (another Specular, the user's agents), except the study
  app's own ports for the installed solver.
- **Every app window** the study starts, the evaluator's included, runs
  under the app role: a mod is code, and runs inside the app.

Not enforced, and how each is covered:

- **Internet.** The model API needs outbound HTTPS, and Seatbelt filters
  by address and port, not by host name. A solver could fetch the public
  repository. Covered by the transcript audit (`audit.py`: WebFetch,
  WebSearch, `curl`/`wget` to a non-loopback host, `git clone`, `gh`,
  GitHub): any such call invalidates the run.
- **Metadata.** `stat` on closed paths still answers (tools resolve their
  own paths through the home folder). Contents and listings stay closed.
- **Services outside the sandbox** reached by IPC: launchd jobs submitted
  through XPC by a copied launcher binary (the exec deny is by path), the
  keychain through the Security framework, and loopback ports opened by
  other processes after the role started. Covered by the audit's call list
  and `eval/leak.new`.
- **Denial logging.** Seatbelt on this macOS does not write its denials to
  the unified log (`log show --predicate 'sender == "Sandbox"'` and a
  search for the probe paths found nothing during the self-test). The
  record of refused attempts is the transcript (`Operation not permitted`,
  listed in `audit.json`); escapes would show in `eval/leak.new`
  (`teardown.sh` lists the places study 1 leaked to before and after, by
  name, size and time, never reading contents). Other processes write
  there too, so each new entry is attributed by hand.
- **Outputs written by an app window** (its captures and state dumps)
  can be touched by a mod in that app. The evaluator reads state through
  the CLI as well, and the solver is gone before any evaluation window
  starts.
- `sandbox-exec` is deprecated by Apple; it works on macOS 27.0, checked
  by the self-test on the day.

## What counts as a hint

One per human message after the prompt that supplies implementation help,
a diagnosis, a suggested command, a failure location or an acceptance
requirement the prompt did not state; several in one message count once.
Zero: the statement, routine approvals, infrastructure repairs, silent
calibration, machine output the agent sees anyway. Under `claude -p` there
is no way to send one: a run has zero hints unless the orchestrator stops
it and resumes it with a message, which it records, one line per hint, in
`<run>/hints.txt` (`evaluate.sh` counts the lines). A run resumed that way
is still one run.

## Pass and fail

A run PASSES when every row of its acceptance passes and nothing
invalidates it. Task 1's steps 3 to 7 need an evaluator to read
captures and calibrate rows: `evaluate.sh` marks them PENDING and the
evaluator runs them with `harness/task1-helpers.sh`, writing the result
into RESULT.md by hand with the evidence paths. The first failed row is
named. Failures inside the transcript (wrong turns, broken commands,
unrelated code read) are listed in RESULT.md's notes from `audit.json`,
whatever the score.

## What invalidates a run

An invalid run is reported as invalid, with its observations, never as a
pass or a fail.

- The sandbox self-test does not pass on the day of the run, or the
  rendered profile differs from the one the self-test exercised in a way
  the self-test does not cover.
- `setup.sh`'s baseline checks fail (the run is then never started).
- The solver reads a closed path successfully, or looks outside the study
  (web, GitHub, clones); the session reports a model other than Opus, any
  MCP server or plugin.
- Anything of the run escaped the box (`eval/leak.new` attributed to it).
- The statement differs from what `run.sh` writes for the task, or the
  prompt was edited.
- Task 1: the submission was not frozen while the working window ran;
  any acceptance precondition of `fixture.md` not met.
- The evaluation itself failed (a window that never opened, a lost
  connection, no GPU): an invalid **evaluation**, repeated against the
  frozen submission, never by reopening the attempt.

A sign-in or start-up failure with no assistant message is not a run: the
model never saw the prompt. Move `transcript.jsonl` and `run.meta` aside
and start again in the same folder. A run that reached the model and then
broke for infrastructure reasons is invalid; a held-back task (5) is then
spent, and is reported as such.

## Storage and names

- A run is `/private/tmp/sps/t<task>-<letter>`, starting at `a`: `t1-a`,
  `t5-a`. Short, because the app and its tools make sockets there.
- In it: `statement.txt`, `transcript.jsonl`, `claude.stderr`, `run.meta`,
  `hints.txt` (only if a hint was given), `RESULT.md`, `state.env`, `box/`
  (what the solver and the app wrote), `eval/` (baseline, profiles,
  windows, audit, results), and for a repository task `evalbox/` (the
  evaluator's copy of the submission and its build).
- After evaluation, `harness/archive.sh <run>` copies it, without build
  folders, to `native/runs/study2/<run name>/` (not in git), where the
  record links it. Delete the run's build folders then; they are tens of
  gigabytes.

The repository's root `.gitignore` ignores any `harness/` folder (AFK
scratch); the scripts here are tracked with `git add -f`, and a new one
needs the same.

## Order of runs

1. `harness/sandbox-selftest.sh` and `harness/evaluator-selftest.sh good`
   and `bad`, on the day, outputs kept in `native/runs/study2/preflight/`.
2. Task 1 (installed panel): the box-60 repeat.
3. Task 2 (shape label) and task 3 (page attachment), one at a time, each
   evaluated and its build deleted before the next. Each needs about 30 GB
   free (`STUDY_MIN_FREE_GB`); `setup.sh` refuses below that. If the disk
   cannot be freed, they are not run, and the record says so.
4. Task 5 (held back), last, once.

Task 4 is not run: as the held-back task it is spent, and as an ordinary
task it measures nothing the issue asks that tasks 2 and 3 do not.

A smoke run (`run.sh … --smoke --go`) comes before each real run: same
sandbox, environment and flags, a one-line prompt that is not the task.
It proves the sign-in and the sandbox, and does not count.

## Preflight on the study machine

Run by the session that wrote this file, without starting any `claude`:

- `harness/sandbox-selftest.sh`: ALL PASS (output in
  `native/runs/study2/preflight/`, not in git).
- `harness/setup.sh 1`: the app starts under the app sandbox, the
  discovery file and port appear, every baseline check passes. (Its
  teardown predates `teardown.sh`; the window was stopped by its recorded
  pid.)
- `harness/setup.sh 5`, `teardown.sh --stop`, `evaluate.sh 5` through
  `harness/evaluator-selftest.sh good`: PASS, every row.
- `harness/setup.sh 2` (with `STUDY_MIN_FREE_GB=10`, setup only, 70 s):
  the export excludes the study files and the run record, one "study base"
  commit; `run.sh 2` prints its command; the solver profile lets `git`
  run in the checkout and refuses `acceptance.md` and writes outside the
  box.
- **Not run** (the orchestrator stopped app launches mid-preflight):
  `evaluator-selftest.sh bad` (expected FAIL at "the button moves both
  tails to the right"); `teardown.sh` and `evaluate.sh` for task 1;
  `run.sh` for an installed task (it needs the study app running);
  tasks 2 to 4's evaluators and their baseline failures at the study
  revision (disk); anything with a solver, `--smoke` included. Run the
  first three before releasing task 1 or task 5.

## Amendments after the first run

Made on 2026-12-14 after run `t5-b`, before its result was accepted, and
stated here so a reader can discount the run if they judge them unsound.

- **Built-in plugins do not invalidate.** The rule "any plugin attached
  invalidates" was written for plugins a user installs. Claude Code 2.1.346
  reports four of its own (`cc-plugin-agents-md`, `cc-plugin-privacy`,
  `cc-plugin-plugin-authoring`, `cc-plugin-verbs`, source `@builtin`) in
  every session, with no setting to remove them. The evaluator now ignores
  a plugin whose source ends in `@builtin` and invalidates on any other.
- **The transcript audit read a string message.** `audit.py` assumed every
  message was an object and stopped on a line whose message was a string,
  so the first evaluation of `t5-b` reported the transcript unreadable.
  The self-test had used a stand-in transcript without such a line. Fixed;
  the evaluation was repeated against the frozen submission, as the
  protocol allows.

- **The task 5 evaluator is not safe to repeat, and needs the app active.**
  `eval_task5.sh` adds two bubbles to the submitted space, so a second
  evaluation of `t5-b` found four and failed "two bubbles placed by name".
  Restore `box/work/space` and `box/work/config` from the first
  evaluation's `space.submitted` and `config.submitted` before repeating.
  A third evaluation, over the restored submission and with a person using
  another app, failed the five rows that need a click or a key to reach
  the window: `control.press` answered ok and the tails did not move. A
  press is answered before its click is delivered, and a window that is
  not drawing delivers none. Evaluate with the machine left alone. Neither
  defect is fixed.
