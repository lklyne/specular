# Task 1's evaluator helpers for the hand-run steps 3 to 7, under the names
# task-1-installed-panel/acceptance.md uses, so its blocks run as written:
#
#   bash
#   source native/fixtures/agent-tasks/harness/task1-helpers.sh /private/tmp/sps/t1-a
#   # then paste acceptance.md's blocks, step 3 onward
#
# Differences from fixture.md's helpers, each a repair the replay needed:
# every window runs under the app sandbox; a detached waiter records each
# window's real exit status; finish_window waits for the window to exit by
# itself and fails on anything but status 0; `specular` is the run's CLI
# with the run's isolation variables and nothing else.
# shellcheck shell=bash

_t1_run=${1:?usage: source task1-helpers.sh <run-dir>}
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
RUN=$(run_path "$_t1_run")
load_state "$RUN"
. "$HARNESS/app.sh"
test "$TASK" = 1 || { say "$RUN is not a task 1 run"; return 1; }

C=$BOX/work/config
W=$BOX/work
R=$EVAL/results
mkdir -p "$R"
BASE=$WORK
SUB=$(ls -d "$EVAL"/t1/submission 2>/dev/null || true)
MIXED=tab_bb86c6c96f598bb8
OTHER=tab_c9e494c8346b7cb5
EMPTY=tab_500fd71a4232050e
shortcut_steps='key j; expect tool sticky; tool select; key k; expect tool draw; tool select'
pid=
D=

specular() { cli "$@"; }

start_window() {
  if test -n "${pid:-}" && ! test -s "$D/exit-status"; then
    say "finish the previous study window first"
    return 1
  fi
  start_app "$1" "$2"
  D=$LAUNCH
  pid=$(cat "$D/pid")
}

await_file() { await_out "$D" "$1" 600; }
sampling_open() { phase_open "$D" "$1"; }

finish_window() {
  local status=0
  finish_app "$D" 900 || status=$?
  pid=
  test "$status" = 0
}

offline_check() {
  local relative="$1" state="$2" scratch status=0
  scratch=$(mktemp -d "$R/offline.XXXXXXXX")
  cp -RP "$SUB/config" "$scratch/config"
  SPECULAR_NATIVE_CONFIG_DIR="$scratch/config" \
    "$STUDY_BUNDLE/Contents/MacOS/specular-cli" mod check "$scratch/config/$relative" --state "$state" \
    > "$scratch/check.txt" 2>&1 || status=$?
  printf '%s\n' "$status" > "$scratch/exit-status.txt"
  cat "$scratch/check.txt"
}

say "task 1 helpers ready for $RUN: C=$C BASE=$BASE SUB=$SUB"
