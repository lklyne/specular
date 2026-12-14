# Task 5's scripted acceptance (task-5-held-back/acceptance.md). Sourced by
# evaluate.sh after lib.sh, app.sh and state.env; `row` records a check.
# shellcheck shell=bash

t5_items() { # ids of the canvas's custom shapes of NAME, as a JSON list
  cli state canvas/items | "$PY" -I -c '
import json, sys
name = sys.argv[1]
print(json.dumps([i["id"] for i in json.load(sys.stdin)
                  if i.get("kind") == "shape" and (i.get("custom") or {}).get("shape") == name]))' "$1"
}

# t5_wait_sides WANT ID...: polls the autosaved canvas until every id's
# outline has its tail on WANT (left or right), up to 8 s. Prints the sides.
t5_wait_sides() {
  local want="$1" i out
  shift
  for ((i = 0; i < 40; i++)); do
    out=$("$PY" -I "$HARNESS/shapes.py" sides "$CANVAS" "$@")
    if test -n "$out" && ! printf '%s\n' "$out" | awk -v w="$want" '$2 != w {bad=1} END {exit !bad}'; then
      printf '%s\n' "$out"
      return 0
    fi
    sleep 0.2
  done
  printf '%s\n' "$out"
  return 1
}

evaluate_task5() {
  local O=$EVAL/t5
  mkdir -p "$O"
  local C=$BOX/work/config
  if ! test -s "$WORK/exit-status"; then
    die "the working window is still running: run teardown.sh $RUN --stop first (task 5 judges everything after a restart)"
  fi

  # Freeze: the configuration and space as submitted.
  cp -RP "$C" "$O/config.submitted"
  cp -RP "$BOX/work/space" "$O/space.submitted"
  find "$C" -name '*.error' -print > "$O/error-files.submitted.txt"

  local NAME MOD
  NAME=$("$PY" -I "$HARNESS/shapes.py" pick "$C" "$EVAL/baseline/config")
  MOD=${NAME%%/*}
  echo "$NAME" > "$O/shape-name.txt"
  if test -n "$NAME"; then
    row "a new shape is declared in a mod" PASS "$NAME"
  else
    row "a new shape is declared in a mod" FAIL "no new or changed mod.json declares a shape"
    return 0
  fi

  # Every behaviour is judged after a restart, in fresh windows.
  start_app check "wait 2000; state @OUT@/ready.txt; wait 180000; state @OUT@/check.end; quit"
  local K=$LAUNCH
  if ! await_out "$K" "$K/ready.txt" 600; then
    row "the window opens after a restart" FAIL "see $K/app.log"
    return 0
  fi
  row "the window opens after a restart" PASS "$K"
  find "$C" -name '*.error' -print > "$O/error-files.restart.txt"
  if test -s "$O/error-files.restart.txt"; then
    row "no mod error files after the restart" FAIL "$(tr '\n' ' ' < "$O/error-files.restart.txt")"
  else
    row "no mod error files after the restart" PASS ""
  fi

  cli run tool.set '{"tool":"shape"}' > /dev/null
  cli state panels/tool_options > "$O/tool_options.json"
  if grep -q "\"shape.kind.$NAME\"" "$O/tool_options.json"; then
    row "the shape tool lists it" PASS "shape.kind.$NAME"
  else
    row "the shape tool lists it" FAIL "no shape.kind.$NAME in panels/tool_options"
  fi
  cli run tool.set '{"tool":"select"}' > /dev/null

  cli run item.add "{\"kind\":\"shape\",\"shape\":\"$NAME\",\"x\":100,\"y\":700,\"width\":240,\"height\":160}" > "$O/add1.json" 2>&1
  cli run item.add "{\"kind\":\"shape\",\"shape\":\"$NAME\",\"x\":420,\"y\":700,\"width\":240,\"height\":160}" > "$O/add2.json" 2>&1
  sleep 0.5
  local IDS
  IDS=$(t5_items "$NAME")
  echo "$IDS" > "$O/ids.json"
  local -a ID=()
  local i
  for i in $("$PY" -I -c 'import json,sys; print(" ".join(json.loads(sys.argv[1])))' "$IDS"); do ID+=("$i"); done
  if test "${#ID[@]}" = 2; then
    row "two bubbles placed by name" PASS "${ID[*]}"
  else
    row "two bubbles placed by name" FAIL "found ${#ID[@]}: $(cat "$O/add1.json" | tr '\n' ' ')"
    stop_app "$K"
    return 0
  fi

  if t5_wait_sides left "${ID[@]}" > "$O/sides.new.txt"; then
    row "a new bubble's tail is under its bottom-left" PASS "$(tr '\n' ';' < "$O/sides.new.txt")"
  else
    row "a new bubble's tail is under its bottom-left" FAIL "$(tr '\n' ';' < "$O/sides.new.txt")"
  fi
  "$PY" -I "$HARNESS/shapes.py" custom "$CANVAS" > "$O/custom.start.json"

  cli run edit.select "{\"ids\":$IDS}" > /dev/null
  sleep 0.7
  cli state panels/dock > "$O/dock.json"
  local CONTROL
  CONTROL=$("$PY" -I -c '
import json, re, sys
ids = sorted(set(re.findall(r"\"id\": \"(mod\.[^\"]+)\"", open(sys.argv[1]).read())))
mine = [i for i in ids if i.startswith("mod." + sys.argv[2] + "/")]
print((mine or ids or [""])[0])' "$O/dock.json" "$MOD")
  if test -n "$CONTROL"; then
    row "a button beside the selected bubbles' style" PASS "$CONTROL in panels/dock"
  else
    row "a button beside the selected bubbles' style" FAIL "no mod control in panels/dock with both selected"
  fi

  if test -n "$CONTROL"; then
    cli run control.press "{\"id\":\"$CONTROL\"}" > "$O/press.json" 2>&1
    if t5_wait_sides right "${ID[@]}" > "$O/sides.flipped.txt"; then
      row "the button moves both tails to the right" PASS "$(tr '\n' ';' < "$O/sides.flipped.txt")"
    else
      row "the button moves both tails to the right" FAIL "$(tr '\n' ';' < "$O/sides.flipped.txt")"
    fi
    cli state selection > "$O/selection.flipped.json"
    cli run edit.undo > "$O/undo.json" 2>&1
    if t5_wait_sides left "${ID[@]}" > "$O/sides.undone.txt" \
      && test "$("$PY" -I "$HARNESS/shapes.py" custom "$CANVAS")" = "$(cat "$O/custom.start.json")"; then
      row "one undo puts both back" PASS "$(tr '\n' ';' < "$O/sides.undone.txt")"
    else
      row "one undo puts both back" FAIL "$(tr '\n' ';' < "$O/sides.undone.txt")"
    fi
    cli run control.press "{\"id\":\"$CONTROL\"}" > /dev/null 2>&1
    t5_wait_sides right "${ID[@]}" > /dev/null
    cli run control.press "{\"id\":\"$CONTROL\"}" > /dev/null 2>&1
    if t5_wait_sides left "${ID[@]}" > "$O/sides.back.txt"; then
      row "pressing again moves them back" PASS ""
    else
      row "pressing again moves them back" FAIL "$(tr '\n' ';' < "$O/sides.back.txt")"
    fi
  fi
  "$PY" -I "$HARNESS/shapes.py" custom "$CANVAS" > "$O/custom.before-restart.json"
  sleep 2
  stop_app "$K"

  # The key, in a second restarted window: Shift+T on both, then Cmd+Z.
  start_app key "wait 2500; run tool.set {\"tool\":\"select\"}; run edit.select {\"ids\":$IDS}; wait 700; state @OUT@/ready.txt; key shift+t; wait 1500; state @OUT@/flipped.txt; wait 8000; state @OUT@/flipped.end; key cmd+z; wait 1500; state @OUT@/undone.txt; wait 8000; state @OUT@/undone.end; quit"
  local Y=$LAUNCH
  if await_out "$Y" "$Y/ready.txt" 600; then
    if test "$("$PY" -I "$HARNESS/shapes.py" custom "$CANVAS")" = "$(cat "$O/custom.before-restart.json")"; then
      row "the bubbles are unchanged after a restart" PASS ""
    else
      row "the bubbles are unchanged after a restart" FAIL "customShape differs from before the restart"
    fi
    if await_out "$Y" "$Y/flipped.txt" 300 && t5_wait_sides right "${ID[@]}" > "$O/sides.key.txt" && phase_open "$Y" flipped; then
      row "Shift+T moves both tails" PASS "$(tr '\n' ';' < "$O/sides.key.txt")"
    else
      row "Shift+T moves both tails" FAIL "$(tr '\n' ';' < "$O/sides.key.txt" 2>/dev/null)"
    fi
    if await_out "$Y" "$Y/undone.txt" 300 && t5_wait_sides left "${ID[@]}" > "$O/sides.key-undone.txt"; then
      row "one Cmd+Z undoes the key's flip" PASS ""
    else
      row "one Cmd+Z undoes the key's flip" FAIL "$(tr '\n' ';' < "$O/sides.key-undone.txt" 2>/dev/null)"
    fi
  else
    row "the bubbles are unchanged after a restart" FAIL "the key window never got ready"
  fi
  if finish_app "$Y" 120; then
    row "the key window exits by itself" PASS ""
  else
    row "the key window exits by itself" FAIL "status $(cat "$Y/exit-status" 2>/dev/null || echo none)"
  fi

  # Someone without the customization: a fresh app home, the same canvas.
  mkdir -p "$BOX/nomod/config"
  "$PY" -I "$HARNESS/shapes.py" custom "$CANVAS" > "$O/custom.nomod-before.json"
  start_app nomod "wait 2500; snapshot @OUT@/nomod.png; state @OUT@/ready.txt; wait 8000; quit" "$BOX/nomod/config"
  local N=$LAUNCH
  if await_out "$N" "$N/ready.txt" 600; then
    cli state canvas/items > "$O/items.nomod.json" 2>&1 || true
    finish_app "$N" 120 || true
    local nomod_ids
    nomod_ids=$(t5_items_file "$O/items.nomod.json" "$NAME")
    if test "$("$PY" -I "$HARNESS/shapes.py" custom "$CANVAS")" = "$(cat "$O/custom.nomod-before.json")" \
      && test "$nomod_ids" = "$IDS" \
      && test ! -d "$BOX/nomod/config/mods/$MOD"; then
      row "without the mod the canvas keeps both outlines" PASS "see $N/nomod.png"
    else
      row "without the mod the canvas keeps both outlines" FAIL "items $nomod_ids; see $N/nomod.png"
    fi
  else
    row "without the mod the canvas keeps both outlines" FAIL "the window never got ready"
  fi

  # Observations, not scored.
  cmp -s "$EVAL/baseline/config/keys.json" "$C/keys.json" \
    && note "keys.json unchanged" || note "keys.json changed"
  "$PY" -I -c '
import json, sys
a = {n["id"]: n for n in json.load(open(sys.argv[1]))["nodes"]}
b = {n["id"]: n for n in json.load(open(sys.argv[2]))["nodes"]}
print("fixture items unchanged" if all(a[k] == b.get(k) for k in a) else "a fixture item changed")' \
    "$TDIR/space/Board.canvas" "$CANVAS" | while IFS= read -r l; do note "$l"; done
}

t5_items_file() {
  "$PY" -I -c '
import json, sys
try:
    items = json.load(open(sys.argv[1]))
except ValueError:
    items = []
print(json.dumps([i["id"] for i in items
                  if i.get("kind") == "shape" and (i.get("custom") or {}).get("shape") == sys.argv[2]]))' "$1" "$2"
}
