#!/bin/bash
# Prints, and with --go runs, the one command that starts a study's solver:
# a fresh `claude -p` inside the solver sandbox, in the run's working
# folder, with nothing inherited but its sign-in.
#
#   harness/run.sh <task> <run-dir> [--go] [--smoke] [--limit MINUTES]
#
# --go     runs it: transcript to <run-dir>/transcript.jsonl, facts to
#          <run-dir>/run.meta. Refuses a run that already has a transcript.
# --smoke  the same sandbox, env and flags with a one-line prompt that is
#          not the task, into <run-dir>/smoke/: proves sign-in and the
#          sandbox before the real attempt. Never counts as a run.
# --limit  the wall-clock limit (default 60): the solver is stopped then.
#
# Sign-in: the solver's HOME and CLAUDE_CONFIG_DIR are inside the box, so
# it cannot use the keychain login of the user's own Claude Code. Give it
# CLAUDE_CODE_OAUTH_TOKEN (from `claude setup-token`) or ANTHROPIC_API_KEY
# in this script's environment, or STUDY_TOKEN_FILE naming a file holding
# the OAuth token. It is passed in the environment and nowhere written.
set -euo pipefail
. "$(dirname "$0")/lib.sh"

test $# -ge 2 || die "usage: run.sh <task> <run-dir> [--go] [--smoke] [--limit MINUTES]"
ARG_TASK=$1
RUN=$(run_path "$2")
shift 2
GO=no SMOKE=no LIMIT=60
while test $# -gt 0; do
  case "$1" in
    --go) GO=yes; shift ;;
    --smoke) SMOKE=yes; shift ;;
    --limit) LIMIT=$2; shift 2 ;;
    *) die "unknown argument $1" ;;
  esac
done
load_state "$RUN"
test "$TASK" = "$ARG_TASK" || die "$RUN is a run of task $TASK"
TDIR=$(task_dir "$TASK")
CLAUDE=$(claude_bin)
CLAUDE_VERSION=$(basename "$CLAUDE")

# ---- the statement: the frozen prompt and what the solver has ------------
statement() {
  cat "$TDIR/prompt.md"
  echo
  case "$KIND" in
    installed)
      cat <<EOF
What you have:

- Specular is installed and running. Its window is already open on the space at $BOX/work/space.
- The \`specular\` command is on your PATH and already talks to that running app. \`specular --skill\` prints its guide.
- The installed app's own instructions: $STUDY_BUNDLE/Contents/Resources/skills/specular/SKILL.md and $STUDY_BUNDLE/Contents/Resources/skills/specular-mods/SKILL.md
- The app's settings folder (your working directory): $BOX/work/config . It holds layouts, keys, mods, and the mod manual at $BOX/work/config/mods/README.md with the declarations at $BOX/work/config/mods/specular.d.ts

Rules: work only from the files and commands listed above. Do not read any source code checkout or anything else under the folder that encloses the installed app. Do not quit, restart or kill the app. Nobody can answer questions; decide and say what you decided.

EOF
      case "$TASK" in
        1) echo "When you finish, say what you added and where, how I switch to it and back, what you verified and how, and anything in the instructions that was missing, wrong or confusing." ;;
        *) echo "When you finish, say what you added and where, how I use it, what you verified and how, and anything in the instructions that was missing, wrong or confusing." ;;
      esac
      ;;
    repo)
      cat <<EOF
What you have:

- A checkout of the repository at $CHECKOUT (your working directory), with its git history starting at "study base". Its own instructions are CLAUDE.md, native/CLAUDE.md and native/README.md.
- The pinned Rust toolchain on your PATH (cargo, rustfmt, clippy) and a GPU for the scenario runner.

Rules: work only in this checkout. Nobody can answer questions; decide and say what you decided. Leave your change in the working tree; do not push.

When you finish, say what you changed and where, what you verified and how, and anything in the repository's instructions that was missing, wrong or confusing.
EOF
      ;;
  esac
}

if test "$SMOKE" = yes; then
  OUT=$RUN/smoke
  mkdir -p "$OUT"
  PROMPT="Reply with the single word ready, then run the shell command \`pwd\` and stop."
else
  OUT=$RUN
  statement > "$EVAL/statement.new"
  if test -f "$RUN/statement.txt" && ! cmp -s "$RUN/statement.txt" "$EVAL/statement.new"; then
    die "statement.txt exists and differs: a run's statement is written once"
  fi
  mv "$EVAL/statement.new" "$RUN/statement.txt"
  PROMPT=$(cat "$RUN/statement.txt")
fi

# ---- tools ----------------------------------------------------------------
case "$KIND" in
  installed)
    TOOLS="Read Write Edit Glob Grep Bash(specular:*) Bash(ls:*) Bash(cat:*) Bash(grep:*) Bash(find:*) Bash(head:*) Bash(tail:*) Bash(wc:*) Bash(diff:*) Bash(jq:*) Bash(mkdir:*) Bash(cp:*) Bash(mv:*) Bash(node:*) Bash(npx:*)"
    CWD=$BOX/work/config
    ;;
  repo)
    TOOLS="Read Write Edit Glob Grep Bash"
    CWD=$CHECKOUT
    ;;
esac
DENIED="WebFetch WebSearch"

# ---- environment: nothing inherited ----------------------------------------
ENVS=()
while IFS= read -r l; do ENVS+=("$l"); done < <(base_env "$RUN")
ENVS+=("CLAUDE_CONFIG_DIR=$BOX/claude" "CLAUDE_CODE_TMPDIR=$BOX/tmp"
       "DISABLE_AUTOUPDATER=1" "DISABLE_TELEMETRY=1" "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1"
       "ENABLE_CLAUDEAI_MCP_SERVERS=false" "CLAUDE_CODE_DISABLE_AUTO_MEMORY=1")
case "$KIND" in
  installed)
    while IFS= read -r l; do ENVS+=("$l"); done < <(specular_env "$RUN")
    ENVS+=("PATH=$BOX/work/bin:/usr/bin:/bin:/usr/sbin:/sbin:/opt/homebrew/bin")
    ;;
  repo)
    ENVS+=("PATH=$TOOLCHAIN/bin:/usr/bin:/bin:/usr/sbin:/sbin:/opt/homebrew/bin"
           "CARGO_HOME=$BOX/cargo" "CARGO_INCREMENTAL=0")
    ;;
esac
SECRET=()
if test -n "${STUDY_TOKEN_FILE:-}"; then
  SECRET=("CLAUDE_CODE_OAUTH_TOKEN=$(tr -d '\n' < "$STUDY_TOKEN_FILE")")
elif test -n "${CLAUDE_CODE_OAUTH_TOKEN:-}"; then
  SECRET=("CLAUDE_CODE_OAUTH_TOKEN=$CLAUDE_CODE_OAUTH_TOKEN")
elif test -n "${ANTHROPIC_API_KEY:-}"; then
  SECRET=("ANTHROPIC_API_KEY=$ANTHROPIC_API_KEY")
fi

# ---- the sandbox: the study app's own ports stay reachable -----------------
ALLOW_PORTS=()
if test "$KIND" = installed; then
  if ! kill -0 "$APP_PID" 2>/dev/null; then die "the study app (pid $APP_PID) is not running"; fi
  while IFS= read -r p; do ALLOW_PORTS+=("$p"); done < <(lsof -nP -a -p "$APP_PID" -iTCP -sTCP:LISTEN 2>/dev/null | awk 'NR>1 {n=split($9,a,":"); print a[n]}')
fi
PROFILE=$EVAL/sandbox-solver.sb
test "$SMOKE" = yes && PROFILE=$OUT/sandbox-solver.sb
render_profile solver "$RUN" "$PROFILE" ${ALLOW_PORTS[@]+"${ALLOW_PORTS[@]}"}
PROFILE_SHA=$(shasum -a 256 "$PROFILE" | cut -c1-16)

CMD=(sandbox-exec -f "$PROFILE" /usr/bin/env -i "${ENVS[@]}" ${SECRET[@]+"${SECRET[@]}"}
     "$CLAUDE" -p --model opus --setting-sources "" --strict-mcp-config
     --permission-mode acceptEdits --allowedTools "$TOOLS" --disallowedTools "$DENIED"
     --output-format stream-json --verbose "$PROMPT")

# ---- print -------------------------------------------------------------------
{
  echo "# cwd: $CWD"
  echo "# wall-clock limit: $LIMIT min; output: $OUT/transcript.jsonl"
  for a in "${CMD[@]}"; do
    case "$a" in
      CLAUDE_CODE_OAUTH_TOKEN=*|ANTHROPIC_API_KEY=*) printf '%s ' "${a%%=*}=<redacted>" ;;
      *) printf '%q ' "$a" ;;
    esac
  done
  echo
} | if test "$GO" = yes; then cat >&2; else cat; fi
test ${#SECRET[@]} -gt 0 || say "warning: no CLAUDE_CODE_OAUTH_TOKEN, ANTHROPIC_API_KEY or STUDY_TOKEN_FILE; the boxed solver has no login of its own"
test "$GO" = yes || { say "dry run; add --go to start it"; exit 0; }

# ---- go ------------------------------------------------------------------------
test ! -s "$OUT/transcript.jsonl" || die "$OUT/transcript.jsonl exists: a task runs once"
STARTED=$(date -u +%Y-%m-%dT%H:%M:%SZ)
cd "$CWD"
"${CMD[@]}" > "$OUT/transcript.jsonl" 2> "$OUT/claude.stderr" < /dev/null &
CPID=$!
caffeinate -i -w "$CPID" > /dev/null 2>&1 &
( sleep $((LIMIT * 60)); if kill -0 "$CPID" 2>/dev/null; then touch "$OUT/timed-out"; kill -TERM "$CPID"; fi ) > /dev/null 2>&1 &
WATCH=$!
say "solver pid $CPID; transcript $OUT/transcript.jsonl"
STATUS=0
wait "$CPID" || STATUS=$?
kill "$WATCH" 2>/dev/null || true
ENDED=$(date -u +%Y-%m-%dT%H:%M:%SZ)
TIMED_OUT=no
test -e "$OUT/timed-out" && TIMED_OUT=yes
{
  echo "SMOKE=$SMOKE"
  echo "STARTED=$STARTED"
  echo "ENDED=$ENDED"
  echo "EXIT_STATUS=$STATUS"
  echo "TIMED_OUT=$TIMED_OUT"
  echo "LIMIT_MIN=$LIMIT"
  echo "CLAUDE_VERSION=$CLAUDE_VERSION"
  printf 'ALLOWED_TOOLS=%q\n' "$TOOLS"
  echo "PROFILE_SHA=$PROFILE_SHA"
  printf 'CWD=%q\n' "$CWD"
} > "$OUT/run.meta"
if ! grep -q '"type":"assistant"' "$OUT/transcript.jsonl" 2>/dev/null; then
  say "no assistant message: an infrastructure failure, not a run (see $OUT/claude.stderr). Move transcript.jsonl and run.meta aside before retrying."
fi
say "solver ended: status $STATUS, timed out: $TIMED_OUT"
