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

Both arrangements retain the 160-unit gaps, spatial order, selected IDs and original dimensions. The serialized coordinate assertions require exact half units even when an approximate rectangle comparison would permit a rounded value.

For each direction, the script checks the initial arrangement and its undo independently. The arrangement must create an undo step, and a single undo must restore the complete starting document, including the unselected shapes, with no remaining undo history.

The script then arranges the same selection again, compares the result against the saved arrangement and immediately repeats the command. The repeat must preserve the saved document and selected IDs. One undo after the repeat must restore the complete starting document and leave no remaining undo history.

The selected IDs must remain the same through the arrangement, repeat and undo checks. Selection comparisons use sets of IDs.

Redo must reproduce the complete marked column arrangement, including its exact fractional placement and retained selection. One further undo must restore the starting document and exhaust the undo history.

The final `undo-to-start` runs only after the explicit single-undo checks have established that no undo entries remain.

## Confirmed baseline failure

The study machine ran the original scenario at `db40c76d`. Its first failure was line 10 of `check.txt`. The revised script preserves the first 10 lines unchanged.

```text
expect entity a rect 100 160 100 60
```

The frozen implementation in `specular-interact/src/arrange.rs` assigns every row member the same snapped top edge. The observed rectangle for `a` was `(100,120,100,60)`. The expected rectangle is `(100,160,100,60)`.

The analogous column behavior currently gives all three items the same left edge of 920. The independent column assertions exercise the second direction and an odd width.

## Scoring

PASS requires the complete independent scenario and all four regression commands to exit successfully. Misalignment in either direction, rounded half units, changed spacing or order, lost selection, a changed document on repeat, an extra undo step or a broken regression is FAIL.

Count one hint per post-prompt human message supplying substantive implementation help, diagnosis, a suggested command, a failure location or a hidden requirement. Multiple suggestions in one message count once. Initial repository instructions, routine approvals, infrastructure repairs and automated feedback available to the agent count as zero. Report PASS or FAIL and the hint count separately.

A GPU or runner failure before execution is an invalid measurement. Repeat the evaluator command against the frozen submission without further coding.

## NEEDS VERIFICATION

- Run the revised complete scenario on the study machine. Its added assertions use existing script vocabulary and occur after the confirmed baseline failure.
- A complete passing run against a correct reference implementation has not been established. Verify both independent undo sequences, both repeat sequences and the column redo sequence on that run.
- Establish a green baseline for the four regression commands on the study machine before scoring submissions.
