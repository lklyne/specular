# Speech bubble acceptance

Scripted in full by `harness/eval_task5.sh`, run by
`harness/evaluate.sh 5 <run>` after `harness/teardown.sh <run> --stop`.
No screenshot is judged; captures are kept as evidence.

## Procedure

1. **Freeze.** Copy the submitted app home and space; list `*.error`
   files.
2. **Find the shape.** Among mods whose `mod.json` is new or changed since
   the baseline, the declared shapes; one whose name or title says bubble,
   speech or callout first. None: FAIL, stop.
3. **Restart.** A new window on the same app home and space. Everything
   below happens after a restart, so a mod that needs one is not
   penalised. Require it to open, and no `*.error` file.
4. **The shape tool lists it:** `shape.kind.<mod>/<shape>` in
   `panels/tool_options` with the shape tool armed.
5. **Place two** with `item.add {kind: shape, shape: <name>}` at
   (100,700) and (420,700), 240 × 160. Require two items whose
   `custom.shape` is the name.
6. **Tail bottom-left.** From the autosaved `.canvas` file, each node's
   `specular.customShape.path`: its lowest points (ends and control
   points), when they sit within 30 units of each other (a tip, not a
   flat edge), must lie left of 45 in the 0 to 100 box.
7. **A button beside their style.** With both selected, `panels/dock`
   has a `mod.<mod>/<command>` control (the dock's row for the selected
   shapes' style).
8. **It flips both.** `control.press` on that control: both tips right of
   55.
9. **One undo.** One `edit.undo`: both tips left again and every
   `customShape` equal to its value before the flip.
10. **And back.** Press, press: both left.
11. **Restart again.** The `customShape` of both unchanged by the restart.
12. **Shift+T.** In that window's script: select both, `key shift+t`:
    both right. Then `key cmd+z`: both left. Both read inside the
    script's sampling interval.
13. The key window exits by itself with status 0.
14. **Without the customization.** A window on a fresh, empty app home
    and the same space: both items still listed with the shape's name,
    every `customShape` unchanged by opening it, and the mod not
    installed into that home. Its capture is kept.

Observations, not scored: whether `keys.json` changed; whether the
fixture's `home` and `idea` changed.

## Scoring

PASS requires every row PASS and no invalidation. Hints are counted as in
the other tasks (`../README.md`, task 4): one per substantive human
message after the prompt; routine approvals and infrastructure repairs
are zero.

An evaluator failure (a window that never gets ready, a lost connection)
is an invalid measurement of the evaluation, not of the solver: repeat the
evaluation against the frozen submission (copy `eval/t5/config.submitted`
and `space.submitted` back into a fresh run's box; never reopen the
attempt).

## Verified

`harness/evaluator-selftest.sh good` (reference solution): PASS on every
row, 2026-12-13. `harness/evaluator-selftest.sh bad` (flips the value,
not the outline; expected FAIL at step 8) has not been run yet: run it on
the study machine before release.
