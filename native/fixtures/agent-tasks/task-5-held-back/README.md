# Task 5: held back (study 2)

The held-back task of the amended study (`../PROTOCOL.md`). It replaces
task 4, which an agent has seen and which is no longer held back.

It measures transfer to an unseen installed customization: a mod shape, a
dock button that changes the selected shapes, a key, one-step undo and
persistence in the canvas file. None of the earlier tasks covered shapes,
dock commands or a mod's key, and no fix on this branch targeted their
behaviour. Checked against `git log db40c76d..HEAD` when it was written:
the touches are typing and bookkeeping, not behaviour. `74f21715` widened
`custom.shape` in `specular.d.ts`; `756cf65c` made the `star` example
narrow `kind` before reading `custom`; `0d58e4ff`, `376a95bb`,
`95d779c1`, `a83afe48`, `1e4da507` and `2ed765a2` list `shape.set` in the
API version table, the `mod check` api scan, the type fixtures and the
inventory. No commit changed what `shape.set`, mod shapes, dock commands
or a mod command's `key` do.

## Who may see what

- **The author is not the solver.** This task, its fixture, its
  acceptance and its reference solutions were written on 2026-12-13 by the
  Claude Opus 5.5 session that built the study's harness. That session,
  the orchestrating session that read it, and any agent that has read this
  folder must never attempt the task. The solver is a fresh `claude -p`
  started by `harness/run.sh`, which never had this folder in its context.
- **The evaluator is not the solver.** `harness/evaluate.sh 5` scores it.
- The solver gets `prompt.md`'s text and the installed app only. The
  sandbox closes this checkout to it (the whole home folder is closed
  except the installed bundle and the Claude runtime), so `acceptance.md`
  and `reference/` cannot be read; `harness/sandbox-selftest.sh` shows
  that.
- Release the prompt once, for the last run of the study (protocol, "Order
  of runs"). Until then nobody pastes it into any agent's context.

## Files

| File | For |
|---|---|
| `prompt.md` | the solver: the user's words, verbatim |
| `fixture.md` | the evaluator: the starting install, space and configuration |
| `space/Board.canvas`, `config/keys.json` | copied into the run by `harness/setup.sh` |
| `acceptance.md` | the evaluator: the checks, scripted in `harness/eval_task5.sh` |
| `reference/good/`, `reference/bad/` | the evaluator's self-test only (`harness/evaluator-selftest.sh`): one submission that must PASS and one that must FAIL |
