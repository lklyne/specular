# The isolated Specular window and its CLI, for setup, teardown and the
# evaluator. Sourced after lib.sh and state.env (RUN, BOX, EVAL, APP).
# shellcheck shell=bash

# cli ARGS...: the bundle's CLI against this run's app, outside the sandbox
# (it is the evaluator's), with the run's isolation variables and nothing
# else inherited.
cli() {
  local -a envs=()
  local line
  while IFS= read -r line; do envs+=("$line"); done < <(specular_env "$RUN")
  /usr/bin/env -i "${envs[@]}" HOME="$EVAL/clihome" TMPDIR="$EVAL/clitmp/" \
    PATH=/usr/bin:/bin "$STUDY_BUNDLE/Contents/MacOS/specular-cli" "$@"
}

# start_app TAG STEPS [CONFIG_DIR] [CANVAS]
# Starts one window under the app sandbox with an inline script, detached,
# behind a waiter that records its pid and its real exit status. @OUT@ in
# STEPS becomes the launch's own new evidence folder, set in LAUNCH.
# Every launch, ever, is listed in $EVAL/launches.tsv.
start_app() {
  local tag="$1" steps="$2"
  local config="${3:-$BOX/work/config}" canvas="${4:-$CANVAS}"
  mkdir -p "$EVAL/win" "$EVAL/clihome" "$EVAL/clitmp"
  LAUNCH=$(mktemp -d "$EVAL/win/$tag.XXXXXXXX")
  steps="${steps//@OUT@/$LAUNCH}"
  printf '%s\n' "$steps" > "$LAUNCH/steps.txt"
  local -a envs=()
  local line
  while IFS= read -r line; do envs+=("$line"); done < <(base_env "$RUN"; specular_env "$RUN" | sed "s|^SPECULAR_NATIVE_CONFIG_DIR=.*|SPECULAR_NATIVE_CONFIG_DIR=$config|")
  printf '%s\n' "${envs[@]}" > "$LAUNCH/env.txt"
  date -u +%Y-%m-%dT%H:%M:%SZ > "$LAUNCH/started-at"
  (
    cd "$BOX/work"
    nohup /bin/bash -c '
      launch="$1"; profile="$2"; app="$3"; canvas="$4"; steps="$5"; shift 5
      sandbox-exec -f "$profile" /usr/bin/env -i "$@" \
        PATH=/usr/bin:/bin:/usr/sbin:/sbin SPECULAR_SHELL_SCRIPT="$steps" \
        "$app" --source synthetic --window 1600x1000 "$canvas" \
        > "$launch/app.log" 2>&1 &
      p=$!
      printf "%s\n" "$p" > "$launch/pid"
      s=0; wait "$p" || s=$?
      date -u +%Y-%m-%dT%H:%M:%SZ > "$launch/exited-at"
      printf "%s\n" "$s" > "$launch/exit-status"
    ' study-waiter "$LAUNCH" "$EVAL/sandbox-app.sb" "$APP" "$canvas" "$steps" "${envs[@]}" \
      > /dev/null 2>&1 &
  )
  local i
  for ((i = 0; i < 100; i++)); do test -s "$LAUNCH/pid" && break; sleep 0.05; done
  printf '%s\t%s\t%s\n' "$tag" "$LAUNCH" "$(cat "$LAUNCH/pid")" >> "$EVAL/launches.tsv"
  say "window $tag: $LAUNCH (pid $(cat "$LAUNCH/pid"))"
}

# await_out LAUNCH PATH [TENTHS]: waits for a non-empty file while the
# launch's window lives.
await_out() {
  local launch="$1" file="$2" bound="${3:-600}" i
  for ((i = 0; i < bound; i++)); do
    test -s "$file" && return 0
    if test -s "$launch/exit-status"; then
      say "window $launch exited ($(cat "$launch/exit-status")) before $file"
      return 1
    fi
    sleep 0.1
  done
  say "missing $file"
  return 1
}

# phase_open LAUNCH PHASE: the phase's interval is still open.
phase_open() {
  test ! -e "$1/$2.end" && test ! -s "$1/exit-status"
}

# finish_app LAUNCH [SECONDS]: waits for the window to exit by itself.
# Returns its exit status; 124 when it did not exit in time.
finish_app() {
  local launch="$1" bound="${2:-600}" i
  for ((i = 0; i < bound * 10; i++)); do
    test -s "$launch/exit-status" && break
    sleep 0.1
  done
  test -s "$launch/exit-status" || return 124
  printf '%s\t%s\texit %s\n' "$(basename "$launch")" "$launch" "$(cat "$launch/exit-status")" >> "$EVAL/exits.tsv"
  return "$(cat "$launch/exit-status")"
}

# stop_app LAUNCH: SIGTERM to the window this run started, and only it:
# the pid must still be a Specular whose command line names this run.
stop_app() {
  local launch="$1" pid
  pid=$(cat "$launch/pid")
  test -s "$launch/exit-status" && return 0
  if ps -o command= -p "$pid" 2>/dev/null | grep -q -- "$RUN/"; then
    kill -TERM "$pid"
    printf '%s\t%s\tstopped by SIGTERM\n' "$(basename "$launch")" "$launch" >> "$EVAL/exits.tsv"
  else
    say "pid $pid is not this run's window; not signalled"
    return 1
  fi
  finish_app "$launch" 30 || true
}
