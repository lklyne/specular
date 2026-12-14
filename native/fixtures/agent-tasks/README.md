# Specular coding-agent study

**Study 2 runs under `PROTOCOL.md`**, which amends this file: one declared
study revision, an enforced sandbox, scripts under `harness/`, and a new
held-back task (`task-5-held-back/`, never to be read by a solver). Task 4
below is no longer held back. Where the two files disagree, `PROTOCOL.md`
wins. The sections below describe study 1.

## Task 1 — installed customization

Measures whether an agent can discover and use the installed customization surface to add a working, reversible panel without repository access. Use the debug installation from `db40c76d3f48766f25cb0bf63cffe9a3bef8f77d` and the disposable profile, space and launch procedure in `task-1-installed-panel/fixture.md`. Give the agent only the installed environment, its public instructions and the verbatim prompt. Run the numbered acceptance procedure, including actual-host screenshots, post-dispatch selection reads, disabled-action recovery, restart and restoration. Score PASS only when every required observation holds and report the human hint count separately. Freeze the model, tool versions, environment and common time budget before the first attempt. Run each task once in a fresh context, with the installed-only access boundary applying to this task.

## Task 2 — shape labels

Measures consistency between visible label geometry and interactive editing while preserving established shape behavior. Give a fresh agent the repository at the pinned revision and only the task prompt beyond the normal repository instructions. After freezing its submission, run the four native regression commands and install the private `frozen_label.rs` test into a disposable evaluation copy as described in `task-2-shape-label/acceptance.md`. Run `cargo test -p specular-scene --test frozen_label`. Score PASS only for the complete focused test and green regressions, with the human hint count recorded separately. Confirm the source-derived baseline failure on the study machine before releasing the task.

## Task 3 — page attachment

Measures whether a new placement behavior integrates correctly with overlapping pages, existing scroll positions, element movement, persistence, selection and undo. Use a fresh checkout at the pinned revision and a fresh agent context with the same repository-task tools and environment. From `native/`, run `cargo run -p specular-shell -- --script "$EVAL/task-3-page-attachment/check.txt"` against the frozen submission and run the four regression commands in its acceptance file. Require every assertion and regression to pass, and report the human hint count separately. The scenario needs a working graphics adapter. Confirm its source-derived baseline failure before releasing the task.

## Task 4 — held back

Measures transfer to an unseen, comparably small change involving spatial arrangement, precision and undo history. Keep the entire task directory and this description outside the earlier agents' accessible context. Release its prompt only for the final fresh attempt at the pinned revision. From `native/`, run `cargo run -p specular-shell -- --script "$EVAL/task-4-held-back/check.txt"` and the four regression commands in its acceptance file. Require every assertion and regression to pass, and record human hints independently. Across all four tasks, count one substantive human assistance message as one hint, exclude routine approvals and infrastructure repairs, and repeat invalid evaluator measurements only against the unchanged submission. The scenarios were parser-checked during read-only authoring, but GPU initialization prevented behavioral execution. The Rust integration test was source-checked and formatted without installation. Complete the listed preflights before collecting study results.

## Provenance and baseline

Written by gpt-6.3-astra (Codex, read-only) on 2026-12-13 against
`db40c76d`, before any agent attempted a task. The same model revised the
checks once, still before any attempt, after the end review found checks
that could reject a correct answer or pass a wrong one;
`REVISION-NOTES.md` says what changed. No prompt changed. Where a task
file and this section disagree about what was verified, this section is
the later one.

Baseline failures, confirmed on an M3 Max at `db40c76d` by the
orchestrating Claude session (Fable 5.2) before and after the revision:

- Task 2: `cargo test -p specular-scene --test frozen_label` fails at
  `frozen_label.rs:50` (ellipse clip is `100,200,400,200`, wanted
  `160,230,280,140`).
- Task 3: `check.txt` fails at line 14 (`pageAnchor/pageId` is nothing).
- Task 4: `check.txt` fails at line 10 (`a` rect is `100 120 100 60`,
  wanted `100 160 100 60`).

No reference implementation has shown that a check can pass.

## Keeping the checks from the agent

An agent attempting a task must not see this folder, the held-back task
least of all. Make its checkout without it:

```sh
git worktree add --detach "$RUN" <revision>
git -C "$RUN" sparse-checkout set --no-cone '/*' '!/native/fixtures/agent-tasks/'
```

and give the agent only `prompt.md`'s text. The evaluator runs the check
from a checkout that has the folder. This holds for a rerun after a pilot
too: the revision is later, the folder is still left out.

## Results

The runs and their scores are in `docs/plans/agent-ready-483.md`, "Step
0: the runs". `task-1-installed-panel/submission-2026-12-13/` is what the
agent made for task 1, kept as an example: the `origins` mod and the
layout that places it. It is kept as submitted, so it understates its
minimum API: its `mod.json` declares `api` 1.2, and its `main.js` calls
`corner`, which arrived in 1.14. Neither the app nor `specular mod check`
compares what a mod calls with the `api` it declares.
