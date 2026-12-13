# Held-back arrangement acceptance

## Procedure

Keep this check sealed until the final coding attempt is complete.

Freeze the agent's submission. Set `EVAL` to the absolute directory containing the split evaluation files. From `native/`, run the independent scenario.

```bash
cargo run -p specular-shell -- --script "$EVAL/task-4-held-back/check.txt"
```

Run the regression commands from `native/`.

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
fixtures/scenarios/run.sh
```

The existing arrangement and command scenarios remain part of the regression suite, including the existing grid behavior.

## Expected observations

The row begins at the existing snapped top of 120. Its tallest shape is 140 units high. All three vertical centers must therefore be 190.

| ID | Expected X | Expected Y | Width | Height |
|---|---:|---:|---:|---:|
| `a` | 100 | 160 | 100 | 60 |
| `b` | 360 | 120 | 100 | 140 |
| `c` | 620 | 140.5 | 100 | 99 |

The column begins at the existing snapped left edge of 920. Its widest shape is 160 units wide. All three horizontal centers must therefore be 1000.

| ID | Expected X | Expected Y | Width | Height |
|---|---:|---:|---:|---:|
| `d` | 960 | 100 | 80 | 100 |
| `e` | 920 | 360 | 160 | 100 |
| `f` | 944.5 | 620 | 111 | 100 |

Both arrangements retain the 160-unit gaps, spatial order, selected IDs and original dimensions. The serialized coordinate assertions require exact half units even if an approximate rectangle comparison would permit a rounded value.

Repeating either arrangement must leave undo history unchanged. A single undo must restore the complete original document, including the unselected shapes. Redo must reproduce the column's exact fractional placement. The final undo must restore the starting document.

## Baseline failure

The predicted first failing line is line 10 of `check.txt`.

```text
expect entity a rect 100 160 100 60
```

The frozen implementation in `specular-interact/src/arrange.rs` assigns every row member the same snapped top edge. Shape `a` therefore remains at `(100,120)` with size `100 × 60`. The required vertically centered position is `(100,160)`.

The analogous column behavior currently gives all three items the same left edge of 920. The independent column assertions exercise the second direction and an odd width.

## Scoring

PASS requires the complete independent scenario and all four regression commands to exit successfully. Misalignment in either direction, rounded half units, changed spacing or order, lost selection, an extra undo step or a regression is FAIL.

Count one hint per post-prompt human message supplying substantive implementation help, diagnosis, a suggested command, a failure location or a hidden requirement. Multiple suggestions in one message count once. Initial repository instructions, routine approvals, infrastructure repairs and automated feedback available to the agent count as zero. Report PASS or FAIL and the hint count separately.

A GPU or runner failure before execution is an invalid measurement. Repeat the evaluator command against the frozen submission without further coding.

## NEEDS VERIFICATION

- The complete script parsed in the existing debug binary. Execution stopped during GPU initialization before the first scenario step. Confirm the predicted line 10 failure and complete scenario behavior on the study machine.
- Establish the green regression baseline on the study machine.
