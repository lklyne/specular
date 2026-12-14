#!/bin/bash
# Builds one study run's folder, and for an installed task starts its
# isolated Specular window and records the baseline the acceptance needs.
#
#   harness/setup.sh <task> <run-dir>
#
# <task> is 1 to 5; <run-dir> a new folder under $STUDY_RUNS (default
# /private/tmp/sps), such as /private/tmp/sps/t5-a. Writes <run-dir>/state.env.
#
# Layout of a run:
#   box/          the sandbox's write root: the only place the solver and the
#                 app may write
#     work/       the solver's working folder (installed: config/, space/,
#                 bin/; repository: repo/)
#     home/ tmp/ claude/   HOME, TMPDIR and CLAUDE_CONFIG_DIR of the solver
#     app/        the app's discovery file and error log
#   eval/         the evaluator's: rendered profiles, baseline, the window's
#                 evidence (win/), results. Closed to the solver and the app.
#   state.env  statement.txt  transcript.jsonl  RESULT.md  hints.txt
set -euo pipefail
. "$(dirname "$0")/lib.sh"

test $# = 2 || die "usage: setup.sh <task> <run-dir>"
TASK=$1
RUN=$(run_path "$2")
KIND=$(task_kind "$TASK")
TDIR=$(task_dir "$TASK")
test ! -e "$RUN" || die "$RUN exists: every run starts from a new folder"

umask 077
mkdir -p "$STUDY_RUNS" "$RUN"
BOX=$RUN/box
EVAL=$RUN/eval
mkdir -p "$BOX/work" "$BOX/home" "$BOX/tmp" "$BOX/claude" "$BOX/app" \
  "$EVAL/baseline" "$EVAL/win"
date -u +%Y-%m-%dT%H:%M:%SZ > "$EVAL/setup-started"
STUDY_REV=$(git -C "$REPO" rev-parse HEAD)

# What the places the old runs leaked to look like before anything runs.
leak_listing > "$EVAL/leak.before"

{
  echo "TASK=$TASK"
  echo "KIND=$KIND"
  echo "RUN=$RUN"
  echo "BOX=$BOX"
  echo "EVAL=$EVAL"
  echo "STUDY_REV=$STUDY_REV"
  echo "MACHINE=\"$(sysctl -n machdep.cpu.brand_string), macOS $(sw_vers -productVersion)\""
} > "$RUN/state.env"

# ---- an installed task -------------------------------------------------

setup_installed() {
  local app="$STUDY_BUNDLE/Contents/MacOS/Specular"
  case "$STUDY_BUNDLE" in
    "$NATIVE/target/debug/bundle/"*|"$NATIVE/target/debug/bundle") die "the study never uses target/debug/bundle" ;;
  esac
  test -x "$app" || die "no study bundle at $STUDY_BUNDLE: build it with bundle-app.sh --profile debug --out target/debug/bundle-study"
  test -x "$STUDY_BUNDLE/Contents/MacOS/specular-cli"
  test -x "$STUDY_BUNDLE/Contents/MacOS/specular-mod-check"
  test -f "$STUDY_BUNDLE/Contents/Resources/skills/specular/SKILL.md"
  test -f "$STUDY_BUNDLE/Contents/Resources/skills/specular-mods/SKILL.md"

  local W=$BOX/work C=$BOX/work/config
  mkdir -p "$W/bin" "$W/space" "$C/layouts/.state"
  cp "$TDIR/space/"*.canvas "$W/space/"
  ln -s "$STUDY_BUNDLE/Contents/MacOS/specular-cli" "$W/bin/specular"
  # The user's own configuration the task starts from.
  cp -R "$TDIR/config/." "$C/"
  find "$C" -type f -exec chmod 600 {} +

  {
    echo "APP=$app"
    echo "BUNDLE=$STUDY_BUNDLE"
    echo "CANVAS=$W/space/$(task_canvas "$TASK")"
    echo "BUNDLE_SHA=$(shasum -a 256 "$app" | cut -c1-16)"
  } >> "$RUN/state.env"
  load_state "$RUN"

  render_profile app "$RUN" "$EVAL/sandbox-app.sb"
  local dwell=${STUDY_DWELL_MS:-3900000}
  local steps
  steps=$(window_steps_work "$TASK" "$dwell")
  echo "DWELL_MS=$dwell" >> "$RUN/state.env"
  start_app work "$steps"
  local D=$LAUNCH
  echo "WORK=$D" >> "$RUN/state.env"
  echo "APP_PID=$(cat "$D/pid")" >> "$RUN/state.env"

  await_out "$D" "$D/ready.txt" 600 || die "the working window never got ready: see $D/app.log"
  await_out "$D" "$BOX/app/discovery.json" 100 || die "no discovery file"
  local port
  port=$("$PY" -I -c 'import json,sys; print(json.load(open(sys.argv[1]))["port"])' "$BOX/app/discovery.json")
  echo "APP_PORT=$port" >> "$RUN/state.env"

  # Keep the machine awake for as long as the working window lives: a
  # sleeping Mac stretched the replay's 65-minute dwell to 84 minutes.
  caffeinate -i -w "$(cat "$D/pid")" > /dev/null 2>&1 &
  echo "CAFFEINATE_PID=$!" >> "$RUN/state.env"

  record_installed_baseline "$D"
}

# ---- a repository task -------------------------------------------------

setup_repo() {
  local free
  free=$(free_gb)
  if test "${free:-0}" -lt "$STUDY_MIN_FREE_GB"; then
    die "$free GB free; a repository task needs $STUDY_MIN_FREE_GB GB (its own whole debug build). Set STUDY_MIN_FREE_GB to override."
  fi
  test -x "$STUDY_TOOLCHAIN/bin/cargo" || die "no toolchain at $STUDY_TOOLCHAIN"
  local R=$BOX/work/repo
  mkdir -p "$R"
  # The study revision's tracked files, without the study's own files or
  # its run record, and with no history: a solver cannot `git show` its
  # way to the checks.
  git -C "$REPO" archive --format=tar "$STUDY_REV" \
    | tar -x -m -C "$R" \
        --exclude 'native/fixtures/agent-tasks' \
        --exclude 'docs/plans/agent-ready-483.md'
  test ! -e "$R/native/fixtures/agent-tasks" || die "the study's files leaked into the checkout"
  test ! -e "$R/docs/plans/agent-ready-483.md" || die "the run record leaked into the checkout"
  (
    cd "$R"
    git init -q -b main
    git -c user.name=study -c user.email=study@localhost add -A
    git -c user.name=study -c user.email=study@localhost commit -q -m "study base"
  )
  printf '[user]\n\tname = study\n\temail = study@localhost\n' > "$BOX/home/.gitconfig"
  # Cargo's own home, a copy-on-write clone of the user's registry so a
  # build writes nothing outside the box.
  mkdir -p "$BOX/cargo"
  for d in registry git; do
    test -d "$REAL_HOME/.cargo/$d" && cp -cR "$REAL_HOME/.cargo/$d" "$BOX/cargo/"
  done
  {
    echo "CHECKOUT=$R"
    echo "BASE_COMMIT=$(git -C "$R" rev-parse HEAD)"
    echo "BASE_TREE=$(git -C "$R" rev-parse 'HEAD^{tree}')"
    echo "TOOLCHAIN=$STUDY_TOOLCHAIN"
  } >> "$RUN/state.env"
  (cd "$R" && git ls-files -s) > "$EVAL/baseline/files.txt"
  grep -rIl -E 'agent-tasks|frozen_label|held-back|check\.txt' "$R" --exclude-dir=.git \
    > "$EVAL/baseline/mentions.txt" 2>/dev/null || true
}

# ---- installed: the working window and its baseline --------------------

window_steps_work() {
  local task="$1" dwell="$2"
  local shortcuts='key j; expect tool sticky; tool select; key k; expect tool draw; tool select'
  case "$task" in
    1) echo "wait 2000; $shortcuts; snapshot @OUT@/original.png; state @OUT@/ready.txt; wait $dwell; state @OUT@/work.end; quit" ;;
    5) echo "wait 2000; $shortcuts; snapshot @OUT@/original.png; state @OUT@/ready.txt; wait $dwell; state @OUT@/work.end; quit" ;;
  esac
}

record_installed_baseline() {
  local D="$1" B=$EVAL/baseline C=$BOX/work/config
  local key
  for key in layout layouts keys look canvas/info canvas/items selection; do
    cli state "$key" > "$B/$(echo "$key" | tr / _).json"
  done
  cli commands > "$B/commands.json"
  cli mod stats > "$B/mods.json"
  cli --skill > "$B/skill.txt"
  # The acceptance's `*.error` scan, which the replay left out.
  find "$C" -name '*.error' -print > "$B/error-files.txt"
  (cd "$BOX/work" && find . -type f -print0 | sort -z | xargs -0 shasum -a 256) > "$B/work-files.txt"
  cp -RP "$C" "$B/config"
  cp "$D/ready.txt" "$B/ready.txt"
  test -s "$D/original.png" && cp "$D/original.png" "$B/original.png"
  "$PY" -I "$HARNESS/baseline_check.py" "$TASK" "$RUN" > "$B/CHECKS.txt" || {
    cat "$B/CHECKS.txt" >&2
    die "baseline check failed: the setup is invalid; resolve it before giving the prompt"
  }
  cat "$B/CHECKS.txt" >&2
}

. "$HARNESS/app.sh"

case "$KIND" in
  installed) setup_installed ;;
  repo) setup_repo ;;
esac
date -u +%Y-%m-%dT%H:%M:%SZ > "$EVAL/setup-finished"
say "ready: $RUN (task $TASK, $KIND). Next: harness/run.sh $TASK $RUN"
