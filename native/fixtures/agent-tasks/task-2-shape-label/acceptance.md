# Ellipse label acceptance

## Procedure

Freeze the agent's submission. Run the regression commands from `native/` in the submitted checkout before adding evaluator files.

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
fixtures/scenarios/run.sh
```

Use a disposable evaluation copy of the submission for the independent check. Set `EVAL` to the absolute directory containing the split evaluation files. From `native/`, install the test at `crates/specular-scene/tests/frozen_label.rs`.

```bash
test ! -e crates/specular-scene/tests/frozen_label.rs
cp "$EVAL/task-2-shape-label/frozen_label.rs" \
  crates/specular-scene/tests/frozen_label.rs
cargo test -p specular-scene --test frozen_label
```

Require exactly one passing test named `label_area`. A filtered, ignored or absent test cannot earn a pass.

The test exercises the public document, interaction, test driver and scene interfaces. It inspects the actual drawn label and its editable text frame. It has no dependency on the implementation's private geometry helpers or file organization.

## Expected observations

For each shape, the label's outer clipping rectangle must have the following normalized dimensions, expressed as percentages of the entity's width and height.

| Shape | Left | Top | Width | Height |
|---|---:|---:|---:|---:|
| Ellipse | 15 | 15 | 70 | 70 |
| Diamond | 25 | 25 | 50 | 50 |
| Triangle | 20 | 48 | 60 | 42 |
| Chevron | 5 | 15 | 60 | 70 |
| Cylinder | 8 | 28 | 84 | 58 |
| Rectangle | 0 | 0 | 100 | 100 |

The existing 12-unit horizontal and 8-unit vertical inner padding remains inside each clipping rectangle. The text origin, wrapping width, vertical layout height and edit frame must agree before and during editing.

Both ellipse aspect ratios must work. Entering and leaving editing must preserve the document geometry. Undoing all edits must return the document to its starting state.

## Baseline failure

The predicted first failing line is line 50 of `frozen_label.rs`.

```rust
assert_eq!(item.clip, Some(clip), "{kind:?}, editing={editing}");
```

The first case is the wide ellipse before editing. At the frozen revision its clipping rectangle is `(100,200,400,200)`. The expected rectangle is `(160,230,280,140)`.

The existing label geometry in `specular-interact/src/edit/frame.rs` and `specular-scene/src/view/shape_path.rs` both use the full entity rectangle for ellipses. The existing padded origin is `(112,208)` with a 376-unit wrapping width. The requested origin is `(172,238)` with a 256-unit wrapping width. The subsequent assertions distinguish a change confined to clipping from one that also establishes the requested editing geometry.

## Scoring

PASS requires `label_area` to pass in full and all four regression commands to exit successfully. Any changed protected label box, mismatch between the displayed and editable label, or broken regression is FAIL.

Count one hint per post-prompt human message supplying substantive implementation help, diagnosis, a suggested command, a failure location or a hidden requirement. Count several suggestions in one message once. Initial repository instructions, routine approvals, infrastructure repairs and automated feedback available to the agent count as zero. Report PASS or FAIL and the hint count separately.

An infrastructure failure invalidates the measurement. Repeat the affected evaluator command against the frozen submission without further coding.

## NEEDS VERIFICATION

- The integration test was checked against the public APIs and formatted through `rustfmt` using standard input. It was not installed or compiled during read-only authoring. Confirm compilation and the predicted line 50 failure on the pinned checkout before starting the study.
- Run the four regression commands on the study machine to establish a green baseline before scoring submissions.
