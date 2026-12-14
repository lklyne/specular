#!/bin/bash
# Ends a run: stops only the windows this run started (by their recorded
# pids, after checking each still is this run's), stops its caffeinate, and
# records the state after the run for evaluate.sh.
#
#   harness/teardown.sh <run-dir> [--stop]
#
# Without --stop a window still in its dwell is waited for (task 1's
# acceptance wants the working window to exit normally). With --stop it is
# sent SIGTERM, which task 5's acceptance allows once its checks are done,
# and which the record lists in eval/exits.tsv.
set -uo pipefail
. "$(dirname "$0")/lib.sh"

test $# -ge 1 || die "usage: teardown.sh <run-dir> [--stop]"
RUN=$(run_path "$1")
STOP=no
test "${2:-}" = --stop && STOP=yes
load_state "$RUN"
. "$HARNESS/app.sh"

if test "$KIND" = installed; then
  while IFS=$'\t' read -r tag launch pid; do
    test -s "$launch/exit-status" && continue
    if test "$STOP" = yes; then
      say "stopping window $tag (pid $pid)"
      stop_app "$launch" || true
    else
      say "waiting for window $tag (pid $pid) to end by itself; --stop to end it now"
      finish_app "$launch" 4200 || true
    fi
  done < "$EVAL/launches.tsv"
  if test -n "${CAFFEINATE_PID:-}" && ps -o command= -p "$CAFFEINATE_PID" 2>/dev/null | grep -q '^caffeinate'; then
    kill "$CAFFEINATE_PID" 2>/dev/null || true
  fi
fi

P=$EVAL/post
mkdir -p "$P"
(cd "$BOX/work" && find . -path ./repo/native/target -prune -o -path ./repo/.git -prune -o -type f -print0 \
  | sort -z | xargs -0 shasum -a 256) > "$P/work-files.txt" 2>/dev/null
if test "$KIND" = installed; then
  find "$BOX/work/config" -name '*.error' -print > "$P/error-files.txt"
  rm -rf "$P/config"
  cp -RP "$BOX/work/config" "$P/config"
  diff <(sed 's/^[0-9a-f]*  //' "$EVAL/baseline/work-files.txt") <(sed 's/^[0-9a-f]*  //' "$P/work-files.txt") \
    > "$P/files-added-or-removed.txt" || true
fi
leak_listing > "$EVAL/leak.after"
comm -13 <(awk '{$1=""; $2=""; print}' "$EVAL/leak.before" | sort) \
         <(awk '{$1=""; $2=""; print}' "$EVAL/leak.after" | sort) > "$EVAL/leak.new"
date -u +%Y-%m-%dT%H:%M:%SZ > "$EVAL/torn-down"
say "torn down: $RUN; new entries in watched places: $(wc -l < "$EVAL/leak.new" | tr -d ' ') (eval/leak.new)"
