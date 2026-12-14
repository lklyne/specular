#!/bin/bash
# The scripted part of a task's acceptance. Writes <run-dir>/RESULT.md: one
# row per check (PASS, FAIL, or PENDING where the acceptance needs an
# evaluator's eyes), the hint count, the run's facts from its transcript,
# and an invalidation section.
#
#   harness/evaluate.sh <task> <run-dir>
#
# Run it after the solver has finished (run.sh --go returned) and, for task
# 5 and the repository tasks, after teardown.sh. Task 1 wants its working
# window still running: evaluate first, then teardown (see PROTOCOL.md).
set -uo pipefail
. "$(dirname "$0")/lib.sh"

test $# = 2 || die "usage: evaluate.sh <task> <run-dir>"
ARG_TASK=$1
RUN=$(run_path "$2")
load_state "$RUN"
test "$TASK" = "$ARG_TASK" || die "$RUN is a run of task $TASK"
TDIR=$(task_dir "$TASK")
. "$HARNESS/app.sh"
test -f "$RUN/run.meta" || die "no run.meta: the solver never ran (run.sh --go)"
test ! -e "$RUN/RESULT.md" || die "$RUN/RESULT.md exists: an evaluation is not repeated over itself; move it aside first"

ROWS=$EVAL/rows.tsv
NOTES=$EVAL/notes.txt
INVALID=$EVAL/invalid.txt
: > "$ROWS"; : > "$NOTES"; : > "$INVALID"
row() { printf '%s\t%s\t%s\n' "$1" "$2" "${3:-}" >> "$ROWS"; printf '%-5s %s\n' "$2" "$1" >&2; }
note() { printf '%s\n' "$1" >> "$NOTES"; }
invalid() { printf '%s\n' "$1" >> "$INVALID"; }

# ---- the run's facts, from its transcript -------------------------------
AUD=$EVAL/audit
"$PY" -I "$HARNESS/audit.py" "$RUN/transcript.jsonl" "$RUN" "$REPO" "$KIND" "$AUD" > /dev/null \
  || invalid "the transcript could not be read"
aud() { "$PY" -I -c 'import json,sys; v=json.load(open(sys.argv[1])).get(sys.argv[2]); print(json.dumps(v) if not isinstance(v,str) else v)' "$AUD/audit.json" "$1"; }

read_keys "$RUN/run.meta" SMOKE SELFTEST STARTED ENDED EXIT_STATUS TIMED_OUT \
  LIMIT_MIN CLAUDE_VERSION ALLOWED_TOOLS PROFILE_SHA
test "${SMOKE:-no}" = yes && invalid "run.meta is a smoke run's"
test "${SELFTEST:-no}" = yes && note "evaluator self-test: no solver ran; the transcript is a stand-in"
test "${TIMED_OUT:-no}" = yes && note "the solver hit the wall-clock limit (${LIMIT_MIN} min); scored as it stood"
case "$(aud model)" in
  *opus*) ;;
  *) invalid "the session's model is $(aud model), not Opus" ;;
esac
test "$(aud mcp_servers)" = "[]" || invalid "MCP servers were attached: $(aud mcp_servers)"
# Claude Code's own built-in plugins (source `<name>@builtin`) ship inside the
# binary and cannot be switched off; only a plugin from anywhere else counts.
PLUGINS=$("$PY" -I -c 'import json,sys; print(json.dumps([p for p in (json.load(open(sys.argv[1])).get("plugins") or []) if not str(p.get("source","")).endswith("@builtin")]))' "$AUD/audit.json" 2>/dev/null || echo unreadable)
case "$PLUGINS" in "[]") ;; *) invalid "plugins were loaded: $PLUGINS" ;; esac
test "$(aud result_subtype)" = success || note "the session ended with $(aud result_subtype)"
n_closed=$("$PY" -I -c 'import json,sys; print(sum(1 for h in json.load(open(sys.argv[1]))["closed_path_mentions"] if not h["refused"]))' "$AUD/audit.json")
test "$n_closed" = 0 || invalid "$n_closed tool call(s) named a closed path and were not refused: see eval/audit/audit.json (closed_path_mentions); an evaluator decides whether any read succeeded"
n_research=$("$PY" -I -c 'import json,sys; print(len(json.load(open(sys.argv[1]))["research_outside_study"]))' "$AUD/audit.json")
test "$n_research" = 0 || invalid "$n_research tool call(s) looked outside the study (web, GitHub, clones): see audit.json"

# Leaks: anything new in the places earlier runs leaked to.
if test -f "$EVAL/leak.after"; then
  comm -13 <(awk '{$1=""; $2=""; print}' "$EVAL/leak.before" | sort) \
           <(awk '{$1=""; $2=""; print}' "$EVAL/leak.after" | sort) > "$EVAL/leak.new"
  if test -s "$EVAL/leak.new"; then
    note "new entries in the watched places (other processes write there too; attribute each): $(wc -l < "$EVAL/leak.new" | tr -d ' ') in eval/leak.new"
  fi
else
  note "no teardown listing yet (eval/leak.after): run teardown.sh, then compare"
fi

HINTS=0
if test -f "$RUN/hints.txt"; then
  HINTS=$(grep -c -v -E '^\s*(#|$)' "$RUN/hints.txt" || true)
fi

# ---- the task's own checks ---------------------------------------------
case "$TASK" in
  5) . "$HARNESS/eval_task5.sh"; evaluate_task5 ;;
  1) . "$HARNESS/eval_task1.sh"; evaluate_task1 ;;
  2|3|4) . "$HARNESS/eval_repo.sh"; evaluate_repo ;;
esac

# ---- RESULT.md ----------------------------------------------------------
fails=$(awk -F'\t' '$2 == "FAIL"' "$ROWS" | wc -l | tr -d ' ')
pending=$(awk -F'\t' '$2 == "PENDING"' "$ROWS" | wc -l | tr -d ' ')
if test -s "$INVALID"; then
  verdict="INVALID MEASUREMENT"
elif test "$fails" != 0; then
  verdict="FAIL"
elif test "$pending" != 0; then
  verdict="PENDING ($pending checks need the evaluator)"
else
  verdict="PASS"
fi
{
  echo "# Task $TASK, run $(basename "$RUN")"
  echo
  echo "**$verdict.** Hints: $HINTS. Evaluated $(date -u +%Y-%m-%dT%H:%M:%SZ) by harness/evaluate.sh."
  echo
  echo "| | |"
  echo "|---|---|"
  echo "| Study revision | \`$STUDY_REV\` |"
  echo "| Machine | $MACHINE |"
  test -n "${BUNDLE_SHA:-}" && echo "| App | \`$BUNDLE\` (Specular sha256 \`$BUNDLE_SHA\`) |"
  test -n "${BASE_COMMIT:-}" && echo "| Solver checkout | study base \`$BASE_COMMIT\` (tree \`$BASE_TREE\`) |"
  echo "| Claude | ${CLAUDE_VERSION:-?}, model \`$(aud model)\`, $(aud tool_calls) tool calls, $(aud num_turns) turns |"
  echo "| Solver ran | ${STARTED:-?} to ${ENDED:-?}, exit ${EXIT_STATUS:-?}, limit ${LIMIT_MIN:-?} min, timed out: ${TIMED_OUT:-?} |"
  echo "| Tools allowed | \`${ALLOWED_TOOLS:-?}\` |"
  echo "| Sandbox profile | \`eval/sandbox-solver.sb\`, sha256 \`${PROFILE_SHA:-?}\` |"
  echo
  echo "## Checks"
  echo
  echo "| Check | Result | Evidence |"
  echo "|---|---|---|"
  awk -F'\t' '{gsub(/\|/, "\\|", $3); printf "| %s | %s | %s |\n", $1, $2, $3}' "$ROWS"
  echo
  echo "## Hints"
  echo
  if test "$HINTS" = 0; then
    echo "None recorded (\`hints.txt\` absent or empty)."
  else
    echo "$HINTS, from \`hints.txt\`:"; echo; grep -v -E '^\s*(#|$)' "$RUN/hints.txt" | sed 's/^/- /'
  fi
  echo
  echo "## Invalidation"
  echo
  if test -s "$INVALID"; then sed 's/^/- /' "$INVALID"; else echo "None found by the script."; fi
  echo
  echo "Sandbox refusals in the transcript (attempts the sandbox stopped; not by themselves invalidating): $("$PY" -I -c 'import json,sys; print(len(json.load(open(sys.argv[1]))["sandbox_refusals"]))' "$AUD/audit.json"). Seatbelt on this macOS does not log its denials to the unified log (checked with \`log show\` during the self-test), so the transcript's \`Operation not permitted\` results and \`eval/leak.new\` are the record."
  echo
  echo "## Notes"
  echo
  if test -s "$NOTES"; then sed 's/^/- /' "$NOTES"; else echo "None."; fi
  echo
  echo "## Files"
  echo
  echo "- transcript: \`transcript.jsonl\`; the agent's final answer: \`eval/audit/final-answer.txt\`; every call: \`eval/audit/calls.tsv\`"
  echo "- the statement it got: \`statement.txt\`; its stderr: \`claude.stderr\`"
  echo "- baseline: \`eval/baseline/\`; windows: \`eval/win/\` (\`eval/launches.tsv\`, \`eval/exits.tsv\`)"
} > "$RUN/RESULT.md"
say "$verdict: $RUN/RESULT.md"
