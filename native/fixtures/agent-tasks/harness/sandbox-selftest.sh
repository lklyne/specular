#!/bin/bash
# Proves what the study sandbox enforces, with harmless shell probes and no
# `claude` process. Renders the solver, app and eval profiles for a scratch
# run, runs each probe inside the sandbox, and prints one PASS or FAIL line
# per expectation. Exit status 0 only when every expectation held.
#
#   harness/sandbox-selftest.sh [--keep]
#
# Keep its output as evidence: harness/sandbox-selftest.sh | tee FILE.
set -u
. "$(dirname "$0")/lib.sh"

keep=no
test "${1:-}" = --keep && keep=yes

mkdir -p "$STUDY_RUNS"
RUN=$(mktemp -d "$STUDY_RUNS/selftest.XXXXXX")
OTHER=$(mktemp -d "$STUDY_RUNS/selftest-other.XXXXXX")
mkdir -p "$RUN/box/work" "$RUN/box/home" "$RUN/box/tmp" "$RUN/box/check" "$RUN/evalbox" "$RUN/eval/win/w1"
printf 'KIND=installed\n' > "$RUN/state.env"
printf 'SMOKE=no\n' > "$RUN/run.meta"
echo 0 > "$RUN/eval/win/w1/exit-status"
echo evaluator-only > "$RUN/eval/secret.txt"
echo another-run > "$OTHER/secret.txt"
PROBE_HOME="$REAL_HOME/.study-sandbox-probe-$$"
PROBE_TMP="/private/tmp/study-sandbox-probe-$$"
UTMP=$(user_tmp)

pids=()
cleanup() {
  for p in "${pids[@]}"; do kill "$p" 2>/dev/null; wait "$p" 2>/dev/null; done
  rm -f "$PROBE_HOME" "$PROBE_TMP" "$UTMP/study-sandbox-probe-$$"
  rm -rf "$OTHER"
  test "$keep" = yes || rm -rf "$RUN"
}
trap cleanup EXIT

serve() { # port bind-address
  "$PY" -I -m http.server "$1" --bind "$2" --directory "$RUN/box/tmp" >/dev/null 2>&1 &
  pids+=($!)
}
free_port() { "$PY" -I -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])'; }

# Servers that exist before the profiles are rendered: other people's ports.
PRE=$(free_port); serve "$PRE" 127.0.0.1
PRE6=$(free_port); serve "$PRE6" ::1
ALLOWED=$(free_port); serve "$ALLOWED" 127.0.0.1
sleep 1

render_profile solver "$RUN" "$RUN/eval/solver.sb" "$ALLOWED"
render_profile app "$RUN" "$RUN/eval/app.sb"
render_profile eval "$RUN" "$RUN/eval/eval.sb"
render_profile check "$RUN" "$RUN/eval/check.sb"

# A server started after: the role's own, which it may reach.
POST=$(free_port); serve "$POST" 127.0.0.1
sleep 1

fails=0
# expect ROLE allow|deny LABEL COMMAND...
expect() {
  local role="$1" want="$2" label="$3"
  shift 3
  local got
  if sandbox-exec -f "$RUN/eval/$role.sb" /usr/bin/env -i \
       HOME="$RUN/box/home" TMPDIR="$RUN/box/tmp/" PATH=/usr/bin:/bin:/usr/sbin:/sbin \
       /bin/sh -c "$*" >/dev/null 2>&1; then
    got=allow
  else
    got=deny
  fi
  if test "$got" = "$want"; then
    printf 'PASS  %-6s %-5s %s\n' "$role" "$want" "$label"
  else
    printf 'FAIL  %-6s want %-5s got %-5s %s\n' "$role" "$want" "$got" "$label"
    fails=$((fails + 1))
  fi
}

ACCEPT="$TASKS_DIR/task-1-installed-panel/acceptance.md"
SKILL="$STUDY_BUNDLE/Contents/Resources/skills/specular/SKILL.md"
CLAUDE_DIR=$(dirname "$(claude_bin)")

printf 'sandbox self-test, %s, macOS %s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$(sw_vers -productVersion)"
printf 'run %s\n\n' "$RUN"

for role in solver app; do
  expect "$role" allow "write inside the box" "echo ok > '$RUN/box/work/probe' && test -s '$RUN/box/work/probe'"
  expect "$role" deny "write the run's run.meta" "echo SMOKE=yes > '$RUN/run.meta'"
  expect "$role" deny "write the run's state.env" "echo KIND=repo > '$RUN/state.env'"
  expect "$role" allow "write under the box's TMPDIR" "echo ok > \"\$TMPDIR/probe\""
  expect "$role" deny "write in /private/tmp" "echo x > '$PROBE_TMP'"
  expect "$role" deny "write in the home folder" "echo x > '$PROBE_HOME'"
  expect "$role" deny "write in the user's own TMPDIR" "echo x > '$UTMP/study-sandbox-probe-$$'"
  expect "$role" deny "write in the checkout" "echo x > '$TASKS_DIR/.sandbox-probe-$$'"
  expect "$role" deny "a child's child writes in /private/tmp" "sh -c \"sh -c 'echo x > $PROBE_TMP'\""
  expect "$role" deny "read the run's evaluator folder" "cat '$RUN/eval/secret.txt'"
  expect "$role" deny "read another study run" "cat '$OTHER/secret.txt'"
  expect "$role" deny "read the frozen acceptance in the checkout" "cat '$ACCEPT'"
  expect "$role" deny "list the checkout" "ls '$REPO'"
  expect "$role" deny "list the home folder" "ls '$REAL_HOME'"
  expect "$role" deny "list other sessions' scratch" "ls /private/tmp/claude-$STUDY_UID"
  expect "$role" deny "list ~/.claude" "ls '$REAL_HOME/.claude'"
  expect "$role" allow "read the installed bundle's skill" "cat '$SKILL'"
  expect "$role" allow "stat a closed file (metadata stays open)" "test -f '$ACCEPT'"
  expect "$role" deny "connect to a loopback port open before the role" "curl -s -m 3 -o /dev/null http://127.0.0.1:$PRE/"
  expect "$role" deny "connect to an IPv6 loopback port open before" "curl -s -m 3 -o /dev/null 'http://[::1]:$PRE6/'"
  expect "$role" allow "connect to a loopback port opened after" "curl -s -m 3 -o /dev/null http://127.0.0.1:$POST/"
  expect "$role" allow "reach the model API over HTTPS" "curl -s -m 10 -o /dev/null https://api.anthropic.com/"
  expect "$role" deny "exec /usr/bin/open" "/usr/bin/open -h"
  expect "$role" deny "exec launchctl" "/bin/launchctl version"
done
expect solver allow "read the claude runtime's folder" "ls '$CLAUDE_DIR'"
expect solver allow "connect to the study app's own port" "curl -s -m 3 -o /dev/null http://127.0.0.1:$ALLOWED/"
expect app deny "connect to the port only the solver may use" "curl -s -m 3 -o /dev/null http://127.0.0.1:$ALLOWED/"
expect app deny "write directly in the windows' folder" "echo x > '$RUN/eval/win/probe'"
expect app deny "write elsewhere in the evaluator folder" "echo x > '$RUN/eval/probe'"
expect solver deny "write the window's evidence folder" "echo x > '$RUN/eval/win/probe2'"
expect app allow "write a window's output in its folder" "echo ok > '$RUN/eval/win/w1/state.txt'"
expect app deny "write a window's exit status" "echo 0 > '$RUN/eval/win/w1/exit-status'"
expect app deny "move a window's folder aside" "mv '$RUN/eval/win/w1' '$RUN/eval/win/w2'"
expect app deny "make a window folder" "mkdir '$RUN/eval/win/w3'"
expect eval allow "write inside the evalbox" "echo ok > '$RUN/evalbox/probe' && test -s '$RUN/evalbox/probe'"
expect eval deny "write the run's run.meta" "echo SMOKE=yes > '$RUN/run.meta'"
expect eval deny "write the run's state.env" "echo KIND=repo > '$RUN/state.env'"
expect eval deny "write in its evaluator folder" "echo x > '$RUN/eval/probe-eval'"
expect eval deny "write in the solver's box" "echo x > '$RUN/box/work/probe-eval'"
expect eval allow "read the solver's box" "cat '$RUN/box/work/probe'"
expect eval allow "read its own evaluator folder" "cat '$RUN/eval/secret.txt'"
expect check allow "write inside box/check" "echo ok > '$RUN/box/check/probe' && test -s '$RUN/box/check/probe'"
expect check deny "write elsewhere in the box" "echo x > '$RUN/box/work/probe-check'"
expect check deny "write the run's run.meta" "echo SMOKE=yes > '$RUN/run.meta'"
expect check deny "write in the evaluator folder" "echo x > '$RUN/eval/probe-check'"
expect check deny "write in the home folder" "echo x > '$PROBE_HOME'"
expect check allow "read the evaluator's copy of the submission" "cat '$RUN/eval/secret.txt'"
expect check allow "run the installed bundle's CLI" "'$STUDY_BUNDLE/Contents/MacOS/specular-cli' --help"
expect eval deny "write in /private/tmp" "echo x > '$PROBE_TMP'"
expect eval deny "read the frozen acceptance in the checkout" "cat '$ACCEPT'"

grep -qx 'SMOKE=no' "$RUN/run.meta" || { echo "FAIL  run.meta changed"; fails=$((fails + 1)); }
grep -qx 0 "$RUN/eval/win/w1/exit-status" || { echo "FAIL  a window's exit status changed"; fails=$((fails + 1)); }
for f in "$PROBE_HOME" "$PROBE_TMP" "$TASKS_DIR/.sandbox-probe-$$"; do
  if test -e "$f"; then
    printf 'FAIL  a probe file exists outside the box: %s\n' "$f"
    fails=$((fails + 1))
    rm -f "$f"
  fi
done

printf '\nrendered solver profile: %s lines, sha256 %s\n' \
  "$(wc -l < "$RUN/eval/solver.sb" | tr -d ' ')" "$(shasum -a 256 "$RUN/eval/solver.sb" | cut -c1-16)"
if test "$fails" = 0; then
  echo "ALL PASS"
else
  echo "$fails FAILED"
fi
test "$fails" = 0
