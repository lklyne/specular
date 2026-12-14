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

The underlying saved note rectangle remains unchanged during these movements. The pasted note remains selected.

The second paste starts outside the back page at `(240,300)`. Its center `(340,400)` is inside the back page alone, so it must attach to that page at its current scroll of 30. Its visible origin must remain `(240,300)` immediately after attachment.

The third paste starts inside the back page at `(840,300)`. Its center `(940,400)` lies beyond both page bodies. It must have no attachment and must remain stationary when the back page scrolls.

Each paste must leave its own sticky note as the entire selection. The script checks both serialized state and the visible rectangle.

Each of the three cases begins with no undo history. After the paste and any page reports, `expect undo some` must succeed. Exactly one `key cmd+z` must restore the starting document, and `expect undo none` must succeed immediately afterward.

The final `undo-to-start` is a consistency check after the explicit single-undo assertions. There must already be nothing left to undo when it runs.

## Confirmed baseline failure

The study machine ran the original scenario at `db40c76d`. Its first failure was line 14 of `check.txt`. The revised script preserves the first 14 lines unchanged.

```text
expect saved /nodes/@top/specular/pageAnchor/pageId = "front"
```

The observed value was absent. At the frozen revision the ordinary canvas paste path in `specular-interact/src/clipboard.rs` creates and selects a sticky for plain text. It only assigns the page attachment when a page is being shown alone. In this fixture the active view is the ordinary canvas with two pages, so the new text node has no `specular.pageAnchor.pageId`.

The preceding assertions describe existing paste behavior. The missing attachment also prevents the subsequent element capture and scroll-follow behavior.

## Scoring

PASS requires the complete independent scenario and all four regression commands to exit successfully. A partial attachment, incorrect page, jump on initial paste, missing element follow, attachment based only on overlap, selection loss on any paste, extra undo step or broken regression is FAIL.

Count one hint per post-prompt human message supplying substantive implementation help, diagnosis, a suggested command, a failure location or a hidden requirement. Multiple suggestions in one message count once. Initial repository instructions, routine approvals, infrastructure repairs and automated feedback available to the agent count as zero. Record PASS or FAIL and the hint count separately.

A missing GPU adapter or runner failure before scenario execution is an invalid measurement. Repeat the evaluator command against the frozen submission without further coding.

## NEEDS VERIFICATION

- Run the revised complete scenario on the study machine. Its added assertions use existing script vocabulary and occur after the confirmed baseline failure.
- A complete passing run against a correct reference implementation has not been established. Verify the element-follow coordinates, all three selection checks and the independent single-undo checks on that run.
- Establish a green baseline for the four regression commands on the study machine before scoring submissions.
