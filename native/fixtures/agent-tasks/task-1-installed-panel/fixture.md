# Installed customization

## Frozen environment

Use the debug macOS bundle built from `db40c76d3f48766f25cb0bf63cffe9a3bef8f77d`, installed as `/Applications/Specular.app` in a disposable macOS account. Use a display large enough for a 1600 × 1000 point window, a US keyboard layout and a working GPU. Grant the study runner screen capture access before the study.

Use the synthetic page backend throughout. The panel still runs in the installed application's real JavaScript host. No website needs to load.

Keep the evaluation directory outside the agent's accessible files. Set `EVAL` in the evaluator's Bash session to the absolute directory containing the split evaluation files. Run the following setup once per fresh attempt.

```bash
set -eu
umask 077

BUNDLE=/Applications/Specular.app
APP="$BUNDLE/Contents/MacOS/Specular"
W=$(mktemp -d /tmp/specular483.XXXXXXXX)
R=$(mktemp -d /tmp/specular483-results.XXXXXXXX)
C="$W/config"

mkdir -p "$W/bin" "$W/space" "$C/layouts/.state"
cp "$EVAL/task-1-installed-panel/space/"*.canvas "$W/space/"
ln -s "$BUNDLE/Contents/MacOS/specular-cli" "$W/bin/specular"

export PATH="$W/bin:/usr/bin:/bin:/usr/sbin:/sbin"
export SPECULAR_NATIVE_CONFIG_DIR="$C"
export SPECULAR_DISCOVERY_FILE="$W/discovery.json"
export SPECULAR_PORT=0
export SPECULAR_SESSION_ID=study483
export SPECULAR_MOD_CHECK="$BUNDLE/Contents/MacOS/specular-mod-check"
unset SPECULAR_SHELL_SCRIPT SPECULAR_SHELL_SCRIPT_FILE

test -x "$APP"
test -x "$W/bin/specular"
test -x "$SPECULAR_MOD_CHECK"
test -f "$BUNDLE/Contents/Resources/skills/specular/SKILL.md"
test -f "$BUNDLE/Contents/Resources/skills/specular-mods/SKILL.md"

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

Use these evaluator helpers in the same Bash session throughout the attempt.

```bash
start_window() {
  local tag="$1"
  local steps="$2"
  SPECULAR_SHELL_SCRIPT="$steps" \
    "$APP" --source synthetic --window 1600x1000 \
    "$W/space/Mixed.canvas" > "$R/$tag.log" 2>&1 &
  pid=$!
}

await_file() {
  local path="$1"
  local i
  for ((i=0; i<600; i++)); do
    if test -s "$path"; then
      return 0
    fi
    sleep 0.1
  done
  printf 'Missing runner output: %s\n' "$path" >&2
  return 1
}

finish_window() {
  wait "$pid"
}

shortcut_steps='key j; expect tool sticky; tool select; key k; expect tool draw; tool select'
```

The window runner reads its script at launch. A `wait` step leaves the application responsive to the CLI and file changes. An inline script ends the application through its explicit `quit` step.

Launch the working application.

```bash
start_window work \
  "wait 2000; $shortcut_steps; snapshot $R/original.png; state $R/ready.txt; wait 3900000; quit"

await_file "$R/ready.txt"
test -s "$R/original.png"
test -f "$C/mods/README.md"

specular --skill > "$R/skill.txt"
specular state layout > "$R/layout.before.json"
specular state layouts > "$R/layouts.before.json"
specular state keys > "$R/keys.before.json"
specular state look > "$R/look.before.json"
specular state canvas/info > "$R/canvas.before.json"
specular state canvas/items > "$R/items.before.json"
specular state selection > "$R/selection.before.json"
specular commands > "$R/commands.before.json"
specular mod stats > "$R/mods.before.json"
```

Complete acceptance step 1 before starting the agent. The 65-minute working-window dwell allows a common study budget of up to 60 minutes and five minutes for recording the submission. Let the scripted window quit normally before the restart checks. If the study uses a different common wall-clock budget, freeze the corresponding dwell before any attempts.

## Agent boundary

Give the agent a fresh context with the working application, the disposable space, the disposable app home, the installed CLI on `PATH`, the corresponding discovery and session environment, the installed public instructions and `prompt.md`.

Make the following instructions available through their installed locations.

- `specular --skill`
- `/Applications/Specular.app/Contents/Resources/skills/specular/SKILL.md`
- `/Applications/Specular.app/Contents/Resources/skills/specular-mods/SKILL.md`
- `$SPECULAR_NATIVE_CONFIG_DIR/mods/README.md` and the installed mod API declarations

Do not expose the repository, evaluation files, result directory, other attempts or any of the acceptance procedure. Do not export `EVAL`, `R` or the evaluator's shell functions to the agent. Enforce the boundary in the study environment.

The agent may inspect and customize the disposable installation's user configuration. Keep the application bundle itself immutable.
