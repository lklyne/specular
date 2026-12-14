# Shared by the study scripts. Sourced, not run.
# shellcheck shell=bash

HARNESS=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
TASKS_DIR=$(cd "$HARNESS/.." && pwd)
NATIVE=$(cd "$TASKS_DIR/../.." && pwd)
REPO=$(cd "$NATIVE/.." && pwd)
REAL_HOME=$(cd ~ && pwd -P)
STUDY_UID=$(id -u)
PY=/usr/bin/python3
NOPATH=/nonexistent-study-path

# Every run lives under one parent, so the sandbox can close the others.
STUDY_RUNS=${STUDY_RUNS:-/private/tmp/sps}
# The installed build the installed tasks use. Never the user's
# target/debug/bundle.
STUDY_BUNDLE=${STUDY_BUNDLE:-$NATIVE/target/debug/bundle-study/Specular.app}
# The toolchain the repository pins, used without the rustup proxy.
STUDY_TOOLCHAIN=${STUDY_TOOLCHAIN:-$REAL_HOME/.rustup/toolchains/1.100.0-aarch64-apple-darwin}
# A repository task needs a whole debug build of its own.
STUDY_MIN_FREE_GB=${STUDY_MIN_FREE_GB:-30}

die() { printf 'study: %s\n' "$*" >&2; exit 1; }
say() { printf 'study: %s\n' "$*" >&2; }

# task_dir 1 -> .../task-1-installed-panel
task_dir() {
  local d
  for d in "$TASKS_DIR"/task-"$1"-*/; do
    test -d "$d" && { printf '%s\n' "${d%/}"; return 0; }
  done
  die "no task $1"
}

# installed (the solver gets an installed app) or repo (a checkout).
task_kind() {
  case "$1" in
    1|5) echo installed ;;
    2|3|4) echo repo ;;
    *) die "unknown task $1" ;;
  esac
}

# The canvas an installed task's window opens.
task_canvas() {
  case "$1" in
    1) echo Mixed.canvas ;;
    5) echo Board.canvas ;;
  esac
}

# Checks RUN is a fresh-looking path under STUDY_RUNS and prints it absolute.
run_path() {
  local run="$1"
  case "$run" in
    "$STUDY_RUNS"/*) ;;
    /tmp/sps/*) run="/private$run" ;;
    *) die "a run folder must be under $STUDY_RUNS (got $run)" ;;
  esac
  case "${run#"$STUDY_RUNS"/}" in
    */*|''|.|..) die "a run folder is one level under $STUDY_RUNS" ;;
  esac
  printf '%s\n' "$run"
}

user_tmp() {
  local t
  t=$(getconf DARWIN_USER_TEMP_DIR 2>/dev/null) || t=
  t=${t%/}
  if test -n "$t" && test -d "$t"; then (cd "$t" && pwd -P); else echo "$NOPATH"; fi
}

claude_bin() {
  local c
  c=$(command -v claude 2>/dev/null) || die "claude is not on PATH"
  # The versioned executable, so the sandbox need not open ~/.local/bin.
  readlink -f "$c"
}

free_gb() {
  df -g "$STUDY_RUNS" 2>/dev/null | awk 'NR==2 {print $4}'
}

# Loopback ports listening now, one per line.
listening_ports() {
  lsof -nP -iTCP -sTCP:LISTEN 2>/dev/null \
    | awk 'NR>1 {n=split($9, a, ":"); print a[n]}' | sort -un
}

# render_profile ROLE RUN OUT [allowed-port ...]
# ROLE is solver, app, check or eval. Reads state from RUN/state.env when
# present. No role can write RUN's own files (state.env, run.meta, the
# transcript) or the evaluator's folder, except an app window's outputs in
# eval/win, whose waiter records stay closed.
render_profile() {
  local role="$1" run="$2" out="$3"
  shift 3
  local box="$run/box" eval_dir="$run/eval"
  local write_root write_extra eval_deny eval_nowrite win=$NOPATH read_allow="" p
  case "$role" in
    solver) write_root=$box; write_extra=$NOPATH; eval_deny=$eval_dir; eval_nowrite=$eval_dir ;;
    app) write_root=$box; write_extra=$eval_dir/win; eval_deny=$eval_dir; eval_nowrite=$NOPATH; win=$eval_dir/win ;;
    check) write_root=$box/check; write_extra=$NOPATH; eval_deny=$NOPATH; eval_nowrite=$eval_dir ;;
    eval) write_root=$run/evalbox; write_extra=$NOPATH; eval_deny=$NOPATH; eval_nowrite=$eval_dir ;;
    *) die "unknown role $role" ;;
  esac
  for p in $(role_reads "$role" "$run"); do
    read_allow="$read_allow  (subpath \"$p\")"$'\n'
  done
  test -n "$read_allow" || read_allow="  (subpath \"$NOPATH\")"$'\n'
  local net="" port keep
  for port in $(listening_ports); do
    keep=no
    for p in "$@"; do test "$p" = "$port" && keep=yes; done
    test "$keep" = yes && continue
    net="$net(deny network-outbound (remote ip \"localhost:$port\"))"$'\n'
  done
  READ_ALLOW="$read_allow" NET_RULES="$net" WIN="$win" "$PY" -I - "$HARNESS/sandbox.sb" "$out" <<PY
import os, sys
text = open(sys.argv[1]).read()
fields = {
    "WRITE_ROOT": "$write_root", "WRITE_EXTRA": "$write_extra",
    "HOME": "$REAL_HOME", "RUNS": "$STUDY_RUNS", "USER_TMP": "$(user_tmp)",
    "UID": "$STUDY_UID", "EVAL_DIR": "$eval_deny",
    "EVAL_DIR_NOWRITE": "$eval_nowrite",
    "WIN_RE": "".join("\\\\" + c if c in ".^*+?()[]{}|\\\\" + chr(36) else c for c in os.environ["WIN"]),
    "READ_ALLOW": os.environ["READ_ALLOW"].rstrip("\n"),
    "NET_RULES": os.environ["NET_RULES"].rstrip("\n"),
}
for key, value in fields.items():
    text = text.replace("@" + key + "@", value)
assert "@" not in "".join(l for l in text.splitlines() if not l.lstrip().startswith(";")), "unfilled field"
open(sys.argv[2], "w").write(text)
PY
}

# The folders inside the home a role may read, one per line.
role_reads() {
  local role="$1" run="$2" kind=""
  test -f "$run/state.env" && kind=$(sed -n 's/^KIND=//p' "$run/state.env")
  case "$role" in
    solver)
      dirname "$(claude_bin)"
      if test "$kind" = installed; then echo "$STUDY_BUNDLE"; fi
      if test "$kind" = repo; then echo "$STUDY_TOOLCHAIN"; fi
      ;;
    app) echo "$STUDY_BUNDLE" ;;
    check)
      echo "$STUDY_BUNDLE"
      echo "$run/eval"
      ;;
    eval)
      echo "$STUDY_BUNDLE"
      echo "$STUDY_TOOLCHAIN"
      echo "$run/box"
      echo "$run/eval"
      ;;
  esac
}

# The environment every sandboxed process starts from: nothing inherited.
# Prints NAME=VALUE lines for `env -i`.
base_env() {
  local run="$1" box="$1/box"
  printf '%s\n' \
    "HOME=$box/home" "TMPDIR=$box/tmp/" "TMP=$box/tmp" "TEMP=$box/tmp" \
    "USER=$(id -un)" "LOGNAME=$(id -un)" "SHELL=/bin/bash" \
    "LANG=en_US.UTF-8" "LC_ALL=en_US.UTF-8" "TERM=dumb"
}

# Specular's isolation variables for an installed task's app and CLI.
specular_env() {
  local box="$1/box"
  printf '%s\n' \
    "SPECULAR_NATIVE_CONFIG_DIR=$box/work/config" \
    "SPECULAR_PORT=0" \
    "SPECULAR_DISCOVERY_FILE=$box/app/discovery.json" \
    "SPECULAR_ERROR_LOG=$box/app/errors.log" \
    "SPECULAR_REPOS_FILE=$box/work/config/repos.json" \
    "SPECULAR_SESSION_ID=study" \
    "SPECULAR_MOD_CHECK=$STUDY_BUNDLE/Contents/MacOS/specular-mod-check"
}

# Lists the places earlier runs leaked to, with sizes and times, so two
# listings can be compared. Names and metadata only: nothing is read.
leak_listing() {
  {
    find /private/tmp -maxdepth 1 -mindepth 1 \
      ! -path "$STUDY_RUNS" ! -name 'claude-*' -print 2>/dev/null
    find "$REAL_HOME" -maxdepth 1 -mindepth 1 ! -name .specular -print 2>/dev/null
    for d in "$REAL_HOME/Library/Caches" "$REAL_HOME/Library/Preferences" \
             "$REAL_HOME/Library/Saved Application State" "$REAL_HOME/.local/bin" \
             "$REAL_HOME/.config"; do
      find "$d" -maxdepth 1 -mindepth 1 -print 2>/dev/null
    done
    find "$(user_tmp)" -maxdepth 1 -mindepth 1 -print 2>/dev/null
  } | while IFS= read -r f; do
    stat -f '%m %z %N' "$f" 2>/dev/null
  done | sort -k3
  git -C "$REPO" status --porcelain=v1 2>/dev/null | sed 's/^/git-status /'
}

# read_keys FILE KEY...: sets each KEY named from FILE's KEY=VALUE lines,
# dropping one pair of surrounding double quotes. The file is read as
# text, never run, and a key not named is ignored.
read_keys() {
  local file="$1" line key value want
  shift
  while IFS= read -r line || test -n "$line"; do
    key=${line%%=*}
    test "$key" = "$line" && continue
    value=${line#*=}
    case "$value" in \"*\") value=${value#\"}; value=${value%\"} ;; esac
    for want in "$@"; do
      test "$key" = "$want" && printf -v "$key" '%s' "$value"
    done
  done < "$file"
}

# load_state RUN: reads RUN/state.env's keys into the shell.
load_state() {
  test -f "$1/state.env" || die "no $1/state.env: run setup.sh first"
  read_keys "$1/state.env" TASK KIND RUN BOX EVAL STUDY_REV MACHINE \
    APP BUNDLE CANVAS BUNDLE_SHA DWELL_MS WORK APP_PID APP_PORT CAFFEINATE_PID \
    CHECKOUT BASE_COMMIT BASE_TREE TOOLCHAIN
}

# study_tree REV DEST: the study revision's tracked files in DEST, without
# the study's own files or its run record.
study_tree() {
  git -C "$REPO" archive --format=tar "$1" \
    | tar -x -m -C "$2" \
        --exclude 'native/fixtures/agent-tasks' \
        --exclude 'docs/plans/agent-ready-483.md'
}
