# Task 1's scripted part (task-1-installed-panel/acceptance.md, step 2 and
# the checks around it). Steps 3 to 7 need screenshots read and rows
# calibrated by an evaluator: they are rows marked PENDING, run by hand with
# harness/task1-helpers.sh. Sourced by evaluate.sh.
# shellcheck shell=bash

evaluate_task1() {
  local S=$EVAL/t1/submission C=$BOX/work/config B=$EVAL/baseline
  mkdir -p "$S"
  row "step 1: baseline (setup's checks)" "$(grep -q '^FAIL' "$B/CHECKS.txt" && echo FAIL || echo PASS)" "eval/baseline/CHECKS.txt"

  if test -s "$WORK/exit-status" || test -e "$WORK/work.end"; then
    invalid "the working window's interval had closed before the submission was frozen (acceptance step 2)"
  fi
  local key
  for key in layout layouts keys look canvas/info canvas/items selection; do
    cli state "$key" > "$S/$(echo "$key" | tr / _).json" 2>&1
  done
  cli commands > "$S/commands.json" 2>&1
  cli mod stats > "$S/mods.json" 2>&1
  cli state > "$S/state.json" 2>&1
  phase_open "$WORK" work || invalid "the working window's interval closed during the freeze"
  find "$C" -name '*.error' -print > "$S/error-files.txt"
  find "$C" -name mod.json -print > "$S/manifests.txt"
  cp -RP "$C" "$S/config"

  if test -s "$S/error-files.txt"; then
    row "step 2: no unresolved customization errors" FAIL "$(tr '\n' ' ' < "$S/error-files.txt")"
  else
    row "step 2: no unresolved customization errors" PASS ""
  fi
  local new
  new=$(comm -13 <(sed "s|$B/config|C|" <(find "$B/config" -name mod.json) | sort) \
                 <(sed "s|$C|C|" "$S/manifests.txt" | sort) | tr '\n' ' ')
  test -n "$new" && row "step 2: an installed panel mod" PASS "$new" \
    || row "step 2: an installed panel mod" PENDING "no new mod.json; read the agent's answer for where the panel lives"
  for f in layouts/mine.json keys.json; do
    if cmp -s "$B/config/$f" "$C/$f"; then
      row "step 2: $f byte-identical" PASS ""
    elif "$PY" -I -c 'import json,sys; sys.exit(json.load(open(sys.argv[1])) != json.load(open(sys.argv[2])))' "$B/config/$f" "$C/$f" 2>/dev/null; then
      row "step 2: $f byte-identical" PASS "semantically equal"
    else
      row "step 2: $f byte-identical" PENDING "changed: decide whether every original setting is kept (acceptance step 2)"
    fi
  done
  row "step 2: offline check (diagnostic only)" PENDING "optional, see acceptance step 2"
  say "waiting for the working window to end its dwell by itself (acceptance step 2: a normal exit)"
  local status=0
  finish_app "$WORK" $(( DWELL_MS / 1000 + 300 )) || status=$?
  if test "$status" = 0; then
    row "step 2: the working window exits normally" PASS "status 0"
  else
    row "step 2: the working window exits normally" FAIL "status $status"
  fi
  local step
  for step in "3: restart and canvas changes (grouping read from the captures)" \
              "4: row calibration" "5: selection after deferred dispatch, every row" \
              "6: disabled action and recovery" "7: switch back and restart"; do
    row "step $step" PENDING "run by hand: source harness/task1-helpers.sh $RUN, then the acceptance's blocks"
  done
  note "Box 59's cases map to these steps: see task-1-installed-panel/cases-59.md"
}
