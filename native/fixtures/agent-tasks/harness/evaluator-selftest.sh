#!/bin/bash
# Shows task 5's evaluator able to pass and to fail, with no `claude`
# process: a run is set up, a hand-written submission is put where a solver
# would have put it (the reference solution, or a wrong one that flips the
# value but not the outline), a stand-in transcript is written, and the run
# is torn down and evaluated as a real one would be.
#
#   harness/evaluator-selftest.sh good|bad
#
# Prints the RESULT.md. Exit 0 when the verdict is the expected one (PASS
# for good, FAIL for bad). The run folder stays, as evidence:
# $STUDY_RUNS/selftest-t5-<which>-<stamp>.
set -uo pipefail
. "$(dirname "$0")/lib.sh"
which=${1:?good or bad}
RUN=$STUDY_RUNS/selftest-t5-$which-$(date +%H%M%S)
STUDY_DWELL_MS=${STUDY_DWELL_MS:-300000} "$HARNESS/setup.sh" 5 "$RUN" || exit 1
load_state "$RUN"
cp -R "$TASKS_DIR/task-5-held-back/reference/$which/bubble" "$BOX/work/config/mods/bubble"
# A stand-in for the solver's transcript: the session facts evaluate.sh reads.
cat > "$RUN/transcript.jsonl" <<JSON
{"type":"system","subtype":"init","model":"claude-opus-selftest","cwd":"$BOX/work/config","permissionMode":"acceptEdits","tools":["Read"],"mcp_servers":[],"plugins":[]}
{"type":"assistant","message":{"content":[{"type":"text","text":"(evaluator self-test: no solver ran; the submission is reference/$which)"}]}}
{"type":"result","subtype":"success","is_error":false,"num_turns":1,"duration_ms":0,"result":"evaluator self-test, reference/$which"}
JSON
printf 'SMOKE=no\nSELFTEST=yes\nSTARTED=-\nENDED=-\nEXIT_STATUS=0\nTIMED_OUT=no\nLIMIT_MIN=0\nCLAUDE_VERSION=none\nALLOWED_TOOLS=none\nPROFILE_SHA=none\n' > "$RUN/run.meta"
sleep 3
"$HARNESS/teardown.sh" "$RUN" --stop
"$HARNESS/evaluate.sh" 5 "$RUN"
cat "$RUN/RESULT.md"
verdict=$(sed -n 's/^\*\*\([A-Z ]*\)[.(].*/\1/p' "$RUN/RESULT.md" | head -1)
want=PASS; test "$which" = bad && want=FAIL
echo "selftest $which: verdict $verdict, wanted $want"
test "$verdict" = "$want"
