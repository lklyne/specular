# The repository tasks' acceptance (tasks 2, 3 and 4): the four regression
# commands on a copy of the submission, then the frozen check on it. Every
# step that reads or runs the submission runs under the eval sandbox, which
# writes only in the run's evalbox/. Sourced by evaluate.sh.
# shellcheck shell=bash

EBOX=$RUN/evalbox

# in_sandbox DIR COMMAND...: runs COMMAND in DIR under the eval sandbox.
# Git there reads no configuration but the command line's: no system or
# global file, and the solver's own .git is never the repository.
in_sandbox() {
  local dir="$1"
  shift
  (
    cd "$dir" && sandbox-exec -f "$EVAL/sandbox-eval.sb" /usr/bin/env -i \
      HOME="$EBOX/home" TMPDIR="$EBOX/tmp/" USER="$(id -un)" LANG=en_US.UTF-8 TERM=dumb \
      PATH="$TOOLCHAIN/bin:/usr/bin:/bin:/usr/sbin:/sbin:/opt/homebrew/bin" \
      CARGO_HOME="$EBOX/cargo" CARGO_INCREMENTAL=0 \
      GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null \
      "$@"
  )
}

# in_eval DIR LOG COMMAND...: in_sandbox, its output in LOG.
in_eval() {
  local dir="$1" log="$2"
  shift 2
  in_sandbox "$dir" "$@" > "$log" 2>&1
}

# eval_git INDEX WORK_TREE ARGS...: git on the evaluator's own repository
# in evalbox/git, with INDEX over WORK_TREE. No hooks, no fsmonitor, and
# no filter or diff driver, since none is configured.
eval_git() {
  local index="$1" tree="$2"
  shift 2
  in_sandbox "$EBOX" /usr/bin/env GIT_DIR="$EBOX/git" GIT_INDEX_FILE="$index" GIT_WORK_TREE="$tree" \
    /usr/bin/git -c core.hooksPath=/dev/null -c core.fsmonitor=false "$@"
}

evaluate_repo() {
  local O=$EVAL/repo SUB=$EBOX/sub IN=$EVAL/inputs
  rm -rf "$EBOX"
  mkdir -p "$O" "$IN" "$EBOX/home" "$EBOX/tmp" "$EBOX/base"
  render_profile eval "$RUN" "$EVAL/sandbox-eval.sb"
  # The evaluator's files, where the sandbox can read and not write.
  case "$TASK" in
    2) cp "$TDIR/frozen_label.rs" "$IN/frozen_label.rs" ;;
    3|4) cp "$TDIR/check.txt" "$IN/check.txt" ;;
  esac

  # The submission as a patch against the study base, untracked files too.
  # The base is rebuilt from the study revision into a repository of the
  # evaluator's, and the solver's checkout is only its work tree.
  study_tree "$STUDY_REV" "$EBOX/base"
  eval_git "$EBOX/base.index" "$EBOX/base" init -q > "$O/git.log" 2>&1
  local base=""
  eval_git "$EBOX/base.index" "$EBOX/base" add -A >> "$O/git.log" 2>&1 \
    && base=$(eval_git "$EBOX/base.index" "$EBOX/base" write-tree 2>> "$O/git.log")
  test -n "$base" || invalid "the study base could not be rebuilt: eval/repo/git.log"
  test "$base" = "$BASE_TREE" || note "the rebuilt study base is tree $base, setup's was $BASE_TREE (a global ignore at setup?); the patch is against the rebuilt one"
  eval_git "$EBOX/sub.index" "$CHECKOUT" add -A >> "$O/git.log" 2>&1
  eval_git "$EBOX/sub.index" "$CHECKOUT" diff --cached --name-status "$base" > "$O/status.txt" 2>> "$O/git.log"
  eval_git "$EBOX/sub.index" "$CHECKOUT" diff --cached "$base" > "$O/submission.patch" 2>> "$O/git.log"
  local changed
  changed=$(grep -c '^diff --git' "$O/submission.patch" || true)
  row "a submission exists" "$(test "$changed" -gt 0 && echo PASS || echo FAIL)" "$changed files changed: eval/repo/submission.patch"
  note "files changed: $(grep '^diff --git' "$O/submission.patch" | awk '{print $4}' | sed 's|^b/||' | tr '\n' ' ')"

  # A disposable copy (copy-on-write, its build folder too), and cargo's
  # home beside it.
  in_eval "$EBOX" "$O/copy.log" /bin/sh -c 'cp -cR "$1" "$2" && cp -cR "$3" "$4"' copy \
    "$CHECKOUT" "$SUB" "$BOX/cargo" "$EBOX/cargo" \
    || invalid "the submission could not be copied for evaluation: eval/repo/copy.log"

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
      if test -e "$t" || test -L "$t"; then
        row "frozen test installs into an empty place" FAIL "the submission has its own frozen_label.rs"
      elif ! in_eval "$SUB/native" "$O/install.log" /bin/sh -c 'test ! -e "$1" && test ! -L "$1" && cp "$2" "$1"' install "$t" "$IN/frozen_label.rs"; then
        row "frozen test installs into an empty place" FAIL "eval/repo/install.log"
      else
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
      if in_eval "$SUB/native" "$O/check.log" cargo run -p specular-shell -- --script "$IN/check.txt"; then
        row "check.txt passes in full" PASS "eval/repo/check.log"
      else
        row "check.txt passes in full" FAIL "eval/repo/check.log: $(grep -m1 -i -E 'fail|line [0-9]+' "$O/check.log" | cut -c1-160)"
      fi
      grep -q -i 'no adapter\|NoAdapter' "$O/check.log" && invalid "the scenario found no GPU adapter (an infrastructure failure; repeat the evaluator command)"
      ;;
  esac
  note "the evaluation copy (evalbox/sub) holds a whole build; delete it after archiving: rm -rf $EBOX"
}
