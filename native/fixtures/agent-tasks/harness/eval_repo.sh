# The repository tasks' acceptance (tasks 2, 3 and 4): the four regression
# commands on a copy of the submission, then the frozen check on it. All of
# it runs under the eval sandbox, since it builds and runs submitted code.
# Sourced by evaluate.sh.
# shellcheck shell=bash

# in_eval DIR LOG COMMAND...: runs COMMAND in DIR under the eval sandbox.
in_eval() {
  local dir="$1" log="$2"
  shift 2
  (
    cd "$dir" && sandbox-exec -f "$EVAL/sandbox-eval.sb" /usr/bin/env -i \
      HOME="$EVAL/home" TMPDIR="$EVAL/tmp/" USER="$(id -un)" LANG=en_US.UTF-8 TERM=dumb \
      PATH="$TOOLCHAIN/bin:/usr/bin:/bin:/usr/sbin:/sbin:/opt/homebrew/bin" \
      CARGO_HOME="$BOX/cargo" CARGO_INCREMENTAL=0 \
      "$@"
  ) > "$log" 2>&1
}

evaluate_repo() {
  local O=$EVAL/repo SUB=$EVAL/sub
  mkdir -p "$O" "$EVAL/home" "$EVAL/tmp"
  render_profile eval "$RUN" "$EVAL/sandbox-eval.sb"

  # The submission as a patch against the study base, untracked files too.
  (
    cd "$CHECKOUT"
    git status --porcelain=v1 > "$O/status.txt"
    git add -A
    git -c user.name=study -c user.email=study@localhost diff --cached "$BASE_COMMIT" > "$O/submission.patch"
  )
  local changed
  changed=$(grep -c '^diff --git' "$O/submission.patch" || true)
  row "a submission exists" "$(test "$changed" -gt 0 && echo PASS || echo FAIL)" "$changed files changed: eval/repo/submission.patch"
  note "files changed: $(grep '^diff --git' "$O/submission.patch" | awk '{print $4}' | sed 's|^b/||' | tr '\n' ' ')"

  # A disposable copy (copy-on-write, its build folder too).
  rm -rf "$SUB"
  cp -cR "$CHECKOUT" "$SUB"

  local gate=(
    "fmt|cargo fmt --all --check"
    "clippy|cargo clippy --workspace --all-targets -- -D warnings"
    "test|cargo test --workspace"
    "scenarios|fixtures/scenarios/run.sh"
  )
  local g name cmd
  for g in "${gate[@]}"; do
    name=${g%%|*}; cmd=${g#*|}
    if in_eval "$SUB/native" "$O/$name.log" /bin/bash -c "$cmd"; then
      row "regression: $cmd" PASS "eval/repo/$name.log"
    else
      row "regression: $cmd" FAIL "eval/repo/$name.log: $(grep -m1 -E 'error|FAILED|failed' "$O/$name.log" | cut -c1-160)"
    fi
  done

  # Now the evaluator's files, which the solver never had.
  case "$TASK" in
    2)
      local t="$SUB/native/crates/specular-scene/tests/frozen_label.rs"
      if test -e "$t"; then
        row "frozen test installs into an empty place" FAIL "the submission has its own frozen_label.rs"
      else
        cp "$TDIR/frozen_label.rs" "$t"
        if in_eval "$SUB/native" "$O/frozen_label.log" cargo test -p specular-scene --test frozen_label \
           && grep -q 'test label_area ... ok' "$O/frozen_label.log" \
           && grep -q 'test result: ok. 1 passed' "$O/frozen_label.log"; then
          row "frozen_label: label_area passes" PASS "eval/repo/frozen_label.log"
        else
          row "frozen_label: label_area passes" FAIL "eval/repo/frozen_label.log: $(grep -m1 -E 'panicked|error' "$O/frozen_label.log" | cut -c1-160)"
        fi
      fi
      ;;
    3|4)
      cp "$TDIR/check.txt" "$EVAL/check.txt"
      if in_eval "$SUB/native" "$O/check.log" cargo run -p specular-shell -- --script "$EVAL/check.txt"; then
        row "check.txt passes in full" PASS "eval/repo/check.log"
      else
        row "check.txt passes in full" FAIL "eval/repo/check.log: $(grep -m1 -i -E 'fail|line [0-9]+' "$O/check.log" | cut -c1-160)"
      fi
      grep -q -i 'no adapter\|NoAdapter' "$O/check.log" && invalid "the scenario found no GPU adapter (an infrastructure failure; repeat the evaluator command)"
      ;;
  esac
  note "the evaluation copy (eval/sub) holds a whole build; delete it after archiving: rm -rf $SUB"
}
