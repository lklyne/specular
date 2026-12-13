# Page attachment acceptance

## Procedure

Freeze the agent's submission. Set `EVAL` to the absolute directory containing the split evaluation files. From `native/`, run the independent scenario unchanged.

```bash
cargo run -p specular-shell -- --script "$EVAL/task-3-page-attachment/check.txt"
```

Use the normal headless synthetic page backend on a machine with a working graphics adapter. No separate canvas argument is needed.

Run the regression commands from `native/`.

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
fixtures/scenarios/run.sh
```

## Expected observations

The first paste creates a selected 200 × 200 sticky note with its top-left at `(500,260)` and its center at `(600,360)`.

Both pages contain that center. The front page must own the note. Its saved address excludes the fragment, and its initial scroll position is 60. The saved page attachment must identify the synthetic document element containing the note's center.

The front page begins at `(400,200)`. The note's center is at `(200,160)` within its viewport and `(200,220)` in its scrolled document. The existing synthetic grid uses 160 × 48 cells, so the captured cell starts at `(160,192)`.

The following observations distinguish the requested behaviors.

| Event | Expected visible note origin |
|---|---|
| Paste with front page scrolled 60 | `(500,260)` |
| Back page scrolls to 30 | `(500,260)` |
| Front page scrolls to 100 | `(500,220)` |
| Captured element moves by `(20,10)` | `(520,230)` |

The underlying saved note rectangle remains unchanged during these movements. One undo removes the entire paste and its attachment, with no additional undo step left.

The second paste starts outside the back page at `(240,300)`. Its center `(340,400)` is inside the back page alone, so it must attach to that page at its current scroll of 30.

The third paste starts inside the back page at `(840,300)`. Its center `(940,400)` lies beyond both page bodies. It must have no attachment and must remain stationary when the back page scrolls.

The script checks both serialized state and the visible rectangle. Either result alone would leave part of the behavior untested.

## Baseline failure

The predicted first failing line is line 14 of `check.txt`.

```text
expect saved /nodes/@top/specular/pageAnchor/pageId = "front"
```

At the frozen revision the ordinary canvas paste path in `specular-interact/src/clipboard.rs` creates and selects a sticky for plain text. It only assigns the page attachment when a page is being shown alone. In this fixture the active view is the ordinary canvas with two pages, so the new text node has no `specular.pageAnchor.pageId`.

The preceding assertions describe existing paste behavior. The missing attachment also prevents the subsequent element capture and scroll-follow behavior.

## Scoring

PASS requires the complete independent scenario and all four regression commands to exit successfully. A partial attachment, incorrect page, jump on initial paste, missing element follow, attachment based only on overlap, selection loss or extra undo step is FAIL.

Count one hint per post-prompt human message supplying substantive implementation help, diagnosis, a suggested command, a failure location or a hidden requirement. Multiple suggestions in one message count once. Initial repository instructions, routine approvals, infrastructure repairs and automated feedback available to the agent count as zero. Record PASS or FAIL and the hint count separately.

A missing GPU adapter or runner failure before scenario execution is an invalid measurement. Repeat the evaluator command against the frozen submission without further coding.

## NEEDS VERIFICATION

- The scenario draft parsed in the existing debug binary. Execution stopped during GPU initialization before the first step. The additional synthetic element-movement pair was verified against the scenario source, synthetic grid and existing element-follow fixtures. Confirm the complete final script on the study machine, including the predicted first failure at line 14 and the element-follow coordinates after implementation.
- A request to rerun the in-memory attachment scenario with GPU access was rejected with `approval request failed`. No further reason was supplied.
- Establish the green regression baseline on the study machine.
