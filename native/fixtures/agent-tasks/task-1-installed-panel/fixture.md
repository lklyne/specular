# Installed customization

## Frozen environment

Use the study branch's prebuilt debug macOS bundle in the study user's own account. The evaluator sets `BUNDLE` to the absolute path of `<checkout>/native/target/debug/bundle/Specular.app`. Record the build revision and bundle path before the attempt. Keep the bundle immutable throughout the attempt and evaluation.

Use a display large enough for a 1600 × 1000 point window, a US keyboard layout and a working GPU. Establish screen capture permission before the study.

Use the synthetic page backend throughout. The panel runs in the bundled application's real JavaScript host. No website needs to load.

Keep the evaluation files outside the agent's accessible files. Set `EVAL` in the evaluator's Bash session to the absolute directory containing the split evaluation files. Use a fresh Bash session without startup scripts, inherited study overrides or shell history writes.

All writable study files, including evaluator evidence, belong under the fresh temporary work directory. The study runner must enforce the agent's access boundary and restrict filesystem writes by the study processes and their children to that directory. The environment redirects Specular's own file locations. It cannot enforce a filesystem boundary on arbitrary mod code or subprocesses. Establish the write restriction before launching the application.

Run the following setup once per fresh attempt.

```bash
set -eu
umask 077
unset HISTFILE

: "${BUNDLE:?Set BUNDLE to the absolute path of the debug Specular.app}"
: "${EVAL:?Set EVAL to the absolute evaluation directory}"

case "$BUNDLE" in
  /*) ;;
  *) printf 'BUNDLE must be an absolute path\n' >&2; exit 1 ;;
esac
case "$EVAL" in
  /*) ;;
  *) printf 'EVAL must be an absolute path\n' >&2; exit 1 ;;
esac

APP="$BUNDLE/Contents/MacOS/Specular"
test -x "$APP"
test -x "$BUNDLE/Contents/MacOS/specular-cli"
test -x "$BUNDLE/Contents/MacOS/specular-mod-check"
test -f "$BUNDLE/Contents/Resources/skills/specular/SKILL.md"
test -f "$BUNDLE/Contents/Resources/skills/specular-mods/SKILL.md"

W=$(mktemp -d /private/tmp/specular483.XXXXXXXX)
R="$W/results"
C="$W/config"

mkdir -p "$W/bin" "$W/space" "$W/home" "$W/tmp" "$R" \
  "$C/layouts/.state"

export HOME="$W/home"
export TMPDIR="$W/tmp"
export TMP="$TMPDIR"
export TEMP="$TMPDIR"
export PATH="$W/bin:/usr/bin:/bin:/usr/sbin:/sbin"

export SPECULAR_NATIVE_CONFIG_DIR="$C"
export SPECULAR_DISCOVERY_FILE="$W/discovery.json"
export SPECULAR_PORT=0
export SPECULAR_SESSION_ID=study483
export SPECULAR_MOD_CHECK="$BUNDLE/Contents/MacOS/specular-mod-check"
export SPECULAR_ERROR_LOG="$W/errors.log"
export SPECULAR_REPOS_FILE="$C/repos.json"

unset SPECULAR_SHELL_SCRIPT SPECULAR_SHELL_SCRIPT_FILE
unset SPECULAR_RESIZE_TRACE SPECULAR_FRAME_LOG SPECULAR_FRAME_HZ
unset SPECULAR_AGENT_SCRIPT SPECULAR_SPACE_PICK SPECULAR_PROJECT_PICK

cp "$EVAL/task-1-installed-panel/space/"*.canvas "$W/space/"
ln -s "$BUNDLE/Contents/MacOS/specular-cli" "$W/bin/specular"

test -x "$W/bin/specular"
test -x "$SPECULAR_MOD_CHECK"

cat > "$C/keys.json" <<'JSON'
{
  "canvas": {
    "j": {"command": "tool.set", "args": {"tool": "sticky"}},
    "k": {"command": "tool.set", "args": {"tool": "draw"}}
  }
}
JSON

cat > "$C/layouts/mine.json" <<'JSON'
{
  "title": "My desk",
  "id": "root",
  "type": "column",
  "children": [
    {
      "id": "tabs",
      "type": "block",
      "size": {"px": 38},
      "content": {"mod": "tabs"}
    },
    {
      "id": "body",
      "type": "row",
      "children": [
        {
          "id": "sidebar",
          "type": "block",
          "size": {"px": 256},
          "hidden": true,
          "content": {"mod": "sidebar"}
        },
        {
          "id": "toolbar",
          "type": "block",
          "size": {"px": 36},
          "content": {
            "mod": "toolbar",
            "props": {"hidden": ["tool.inspect"]}
          }
        },
        {
          "id": "work",
          "type": "block",
          "content": "canvas"
        },
        {
          "id": "chat",
          "type": "block",
          "size": {"px": 400},
          "content": {"panel": "chat"}
        }
      ]
    },
    {
      "id": "status",
      "type": "block",
      "size": {"px": 24},
      "content": {"mod": "status"}
    }
  ],
  "dock": {"mod": "dock"}
}
JSON

printf 'mine\n' > "$C/layouts/.state/active"
cp "$C/layouts/mine.json" "$R/mine.original"
cp "$C/keys.json" "$R/keys.original"
cd "$W"
```

## Launch isolation

Keep these settings in effect for every launch and CLI invocation.

| Setting | Effect |
|---|---|
| `SPECULAR_NATIVE_CONFIG_DIR="$C"` | Redirects preferences, layouts, themes, mods, mod data and keys into the study configuration. A nonempty override also makes `agent_tools::Places::find` refuse installation. |
| `SPECULAR_PORT=0` | Requests an OS-assigned loopback API port. |
| `SPECULAR_DISCOVERY_FILE="$W/discovery.json"` | Directs both the API server and CLI to the same private absolute path. The server uses the override on both the preferred and fallback bind paths. It removes its own unchanged discovery file on normal shutdown. |
| `SPECULAR_SHELL_SCRIPT` set by `start_window`, with `SPECULAR_SHELL_SCRIPT_FILE` unset | Runs the inline window script. The Kit startup path skips automatic update checks, skill refresh and the setup dialog. Scripted runtime options also disable real agent runs. |
| `SPECULAR_SESSION_ID=study483` | Supplies a CLI session ID without creating the shared temporary session-ID file. |
| `SPECULAR_ERROR_LOG="$W/errors.log"` | Redirects native panic and error logging away from the user's Library logs. |
| `SPECULAR_REPOS_FILE="$C/repos.json"` | Keeps the repo bindings file inside the study configuration. |
| `SPECULAR_RESIZE_TRACE` unset | Prevents an inherited trace destination from receiving a resize ledger. |
| `HOME="$W/home"` | Redirects remaining home-relative lookups, including the sharing account file, into a temporary home. This does not change the user's macOS account. |
| `TMPDIR`, `TMP` and `TEMP` under `$W` | Keep temporary files, including checker scratch data and whole-window screenshot scratch files, inside the study directory. |
| `PATH` and `SPECULAR_MOD_CHECK` as above | Select the study CLI link and bundled checker without installing a command into the user's normal search path. |

The nonempty configuration override independently prevents setup from installing or refreshing skills under `~/.claude/skills`, installing a command link in `/usr/local/bin` or `~/.local/bin`, or recording setup completion through the agent-tools installer.

The explicit `Mixed.canvas` argument opens the copied space directly and bypasses the first-run space chooser. Its index and autosaves belong under `$W/space`, including its own `.specular` metadata directory. No real user space is opened. The synthetic backend avoids a persistent Chromium profile.

Launch the inner executable directly. The bundle script sets `APP_NAME="Specular"` and uses that exact case for `Contents/MacOS/Specular`.

Do not run the setup installer, use the user's existing CLI link, invoke the bundle through Launch Services, or direct captures and exports to paths outside `$W`. Keep the study runner's filesystem restriction in effect even with the environment above.

## Evaluator helpers

Use these helpers in the same Bash session throughout the attempt.

```bash
pid=

start_window() {
  local tag="$1"
  local steps

  if test -n "${pid:-}"; then
    printf 'Finish the previous study window first\n' >&2
    return 1
  fi

  D=$(mktemp -d "$R/$tag.XXXXXXXX")
  steps="${2//@OUT@/$D}"

  printf '%s\n' "$steps" > "$D/steps.txt"

  SPECULAR_SHELL_SCRIPT="$steps" \
    "$APP" --source synthetic --window 1600x1000 \
    "$W/space/Mixed.canvas" > "$D/app.log" 2>&1 &
  pid=$!
  printf 'Study output in %s\n' "$D"
}

await_file() {
  local path="$1"
  local i

  for ((i=0; i<600; i++)); do
    if test -s "$path"; then
      return 0
    fi
    if ! kill -0 "$pid" 2>/dev/null; then
      printf 'Window exited before producing %s\n' "$path" >&2
      return 1
    fi
    sleep 0.1
  done

  printf 'Missing runner output: %s\n' "$path" >&2
  return 1
}

sampling_open() {
  local phase="$1"

  if test -e "$D/$phase.end"; then
    printf 'Missed sampling interval for %s in %s\n' "$phase" "$D" >&2
    return 1
  fi
  kill -0 "$pid" 2>/dev/null
}

finish_window() {
  local status=0
  wait "$pid" || status=$?
  pid=
  return "$status"
}

shortcut_steps='key j; expect tool sticky; tool select; key k; expect tool draw; tool select'
```

Every `start_window` allocates a new evidence directory, even when repeating a tag. The helper replaces every `@OUT@` in the script with that directory's absolute path **before** launching the application. `D` always identifies the current launch. Save its value under another variable for outputs needed after a later launch.

Use `await_file` only with the current launch's paths. A timed sampling phase starts with its `.txt` state marker and ends with its `.end` marker. Check `sampling_open` immediately before and after the corresponding CLI reads. A late sample is invalid even if its contents appear correct.

On a missed interval or other evaluator failure, retain the evidence and let that study window finish before starting another. If a command fails under `set -e`, preserve the evaluator session's variables and reap the recorded study process before replaying the affected procedure. Never stop or restart another Specular process.

The window runner reads its script at launch. A `wait` step leaves the application responsive to CLI requests and file changes. Inline scripts end through their explicit `quit` step.

## Working application

```bash
start_window work \
  "wait 2000; $shortcut_steps; snapshot @OUT@/original.png; state @OUT@/ready.txt; wait 3900000; state @OUT@/work.end; quit"

BASE="$D"

await_file "$BASE/ready.txt"
await_file "$SPECULAR_DISCOVERY_FILE"
test -s "$BASE/original.png"
test -f "$C/mods/README.md"
test -f "$C/mods/specular.d.ts"

specular --skill > "$BASE/skill.txt"
specular state layout > "$BASE/layout.before.json"
specular state layouts > "$BASE/layouts.before.json"
specular state keys > "$BASE/keys.before.json"
specular state look > "$BASE/look.before.json"
specular state canvas/info > "$BASE/canvas.before.json"
specular state canvas/items > "$BASE/items.before.json"
specular state selection > "$BASE/selection.before.json"
specular commands > "$BASE/commands.before.json"
specular mod stats > "$BASE/mods.before.json"
sampling_open work
```

Complete acceptance step 1 before starting the agent. The 65-minute working-window dwell allows a common study budget of up to 60 minutes and five minutes for recording the submission. Complete setup before the timed coding attempt. If necessary, freeze a longer dwell before any attempt so setup and submission recording do not reduce the coding budget.

Let the scripted window quit normally before the restart checks. Keep the same configuration and copied space.

## Agent boundary

Give the agent a fresh context with the working application, the copied space, the disposable app configuration, the study CLI on `PATH`, the corresponding discovery and session environment, the bundled public instructions and `prompt.md`.

Make the following instructions available through their bundled or installed locations.

- `specular --skill`
- `$BUNDLE/Contents/Resources/skills/specular/SKILL.md`
- `$BUNDLE/Contents/Resources/skills/specular-mods/SKILL.md`
- `$SPECULAR_NATIVE_CONFIG_DIR/mods/README.md`
- `$SPECULAR_NATIVE_CONFIG_DIR/mods/specular.d.ts`

The bundle's location inside a checkout does not grant repository access. Allow access to the required bundle contents without exposing its enclosing checkout. Do not expose the evaluation files, results subtree, other attempts or acceptance procedure. Do not export `EVAL`, `R`, `D`, `BASE` or evaluator shell functions to the agent.

Enforce these boundaries independently of shell variable visibility. The agent may inspect and customize the disposable user configuration. Keep the bundle and public instructions immutable.
