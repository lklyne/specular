#!/bin/sh
# Runs the scenario scripts and prints one pass or fail line each, then a
# summary. A suite this machine cannot run is not passed: it prints
# `unavailable: <suite>: <reason>`. Exits 0 when every run passed, 1 when
# any failed, 2 on a bad argument, and 3 when none failed but some could not
# run here.
#
#   fixtures/scenarios/run.sh                  # every scenario, headless
#   fixtures/scenarios/run.sh first-session    # one, by name
#   fixtures/scenarios/run.sh --kit [name..]   # in the Kit window
#   fixtures/scenarios/run.sh --cef [name..]   # the real-page suite, cef/
#   fixtures/scenarios/run.sh --cli [case..]   # the CLI end to end, cli/
#
# headless  `specular --script` with the synthetic pages and no panels
#           drawn. Steps only a window can do are skipped and listed. It
#           draws on the GPU: with no adapter each script is unavailable.
#           The CPU lane needs none:
#           cargo test -p specular-shell --test scenarios cpu_lane
#           `cargo test --workspace` runs the same scenarios
#           (crates/specular-shell/tests/scenarios/).
# --kit     the `specular` binary opens a window on a scratch copy of the
#           scenario's canvas and replays it with real events. It needs the
#           display: a covered window or a locked screen draws nothing, so
#           the window floats above the others, and with no login session
#           on the display or a locked screen (display.sh) the suite is
#           unavailable. KIT_APP names another build
#           (a bundle's inner binary), KIT_ARGS adds arguments
#           (`--source cef`), KIT_WRAP wraps each run (`lockf /tmp/w.lock`).
#           KIT_CONFIG names a folder copied into each run's settings
#           folder first: a `layouts/mine.json` there is the layout the
#           window opens with, a `preferences.json` its settings.
# --cef     cef/*.txt on real pages, then cef/cli-pages.sh and
#           cef/presence.sh when the `specular` CLI is installed. It needs a
#           bundled debug CEF build (see native/README.md), unavailable
#           without one; CEF_APP names its inner binary. `{site}` in a script is the address cef/ is served at.
# --cli     cli/run.sh: every `specular` CLI verb against the Kit app on a
#           scratch space, one case a line (cli/cases.py).
#
# Output goes to native/runs/scenarios/<mode>/<scenario>/: what the run
# saved and drew, and stderr.log. SCENARIO_OUT moves it.
set -u
# None of the caller's SPECULAR_ variables reach a run: the diagnostic ones
# (SPECULAR_RESIZE_TRACE, SPECULAR_FRAME_LOG, ...) name files outside it,
# and the rest change what runs. A Kit run sets the ones it needs, into the
# run's folder.
for name in $(env | sed -n 's/^\(SPECULAR_[A-Za-z0-9_]*\)=.*/\1/p'); do
    unset "$name"
done
here=$(cd "$(dirname "$0")" && pwd)
native=$(cd "$here/../.." && pwd)
target=${CARGO_TARGET_DIR:-$native/target}

mode=headless
case ${1:-} in
    --kit) mode=kit; shift ;;
    --cef) mode=cef; shift ;;
    --cli) shift; OUT=${SCENARIO_OUT:-$native/runs/scenarios/cli} exec "$here/cli/run.sh" "$@" ;;
    --headless) shift ;;
    -*) echo "unknown mode $1 (expected --kit, --cef or --cli)" >&2; exit 2 ;;
esac
out=${SCENARIO_OUT:-$native/runs/scenarios/$mode}

# A suite that cannot run here at all: says so and ends with 3.
unavailable_suite() {
    echo "unavailable: $mode: $1"
    echo "0 passed, unavailable: $mode"
    exit 3
}
folder=$here
[ "$mode" = cef ] && folder=$here/cef

case $mode in
    headless)
        (cd "$native" && cargo build -q -p specular-shell) || exit 1
        app=$target/debug/specular ;;
    kit)
        reason=$("$here/display.sh") || unavailable_suite "$reason"
        if [ -n "${KIT_APP:-}" ]; then
            app=$(cd "$(dirname "$KIT_APP")" && pwd)/$(basename "$KIT_APP")
        else
            (cd "$native" && cargo build -q -p specular-shell) || exit 1
            app=$target/debug/specular
        fi ;;
    cef)
        app=${CEF_APP:-$target/debug/specular.app/Contents/MacOS/specular}
        [ -x "$app" ] || unavailable_suite \
            "no CEF build at $app; build with --features cef and bundle it (native/README.md)"
        port=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])')
        (cd "$folder" && exec python3 -m http.server "$port" --bind 127.0.0.1 >/dev/null 2>&1) &
        server=$!
        trap 'kill "$server" 2>/dev/null || true' EXIT
        site=http://127.0.0.1:$port ;;
esac

[ $# -gt 0 ] || set -- $(cd "$folder" && ls *.txt | sed 's/\.txt$//')

# The canvas a script names on its first line, or the empty canvas.
canvas_of() {
    named=$(sed -n '1s/^# canvas: *//p' "$1")
    if [ -n "$named" ]; then
        echo "$(dirname "$1")/$named"
    else
        echo "$here/empty.canvas"
    fi
}

passed=0
failed=""
unavailable=""
for name in "$@"; do
    script=$folder/$name.txt
    run=$out/$name
    # The run folder is removed and remade: a name that is empty or climbs
    # out of $out would name something else.
    case $name in
        "" | /* | ../* | */../* | */.. | ..)
            echo "not a scenario name: '$name'" >&2
            exit 2 ;;
    esac
    case $out in
        "" | /) echo "no output folder" >&2; exit 2 ;;
    esac
    rm -rf "$run"
    mkdir -p "$run" "$run/tmp" || exit 2
    run=$(cd "$run" && pwd) || exit 2
    log=$run/stderr.log
    case $mode in
        headless)
            (cd "$run" && TMPDIR="$run/tmp" "$app" --script "$script" 2>"$log") ;;
        cef)
            sed "s#{site}#$site#g" "$script" > "$run/$name.txt"
            canvas=$(canvas_of "$script")
            # With no profile CEF keeps its root in TMPDIR
            # (specular-cef/src/source/start.rs), and Chromium makes its
            # sockets under it: a path in the run folder can pass macOS's
            # 104-byte socket limit, so the run gets a short folder of its
            # own under /private/tmp, removed after.
            cef_tmp=$(mktemp -d /private/tmp/spc.XXXXXX) || exit 2
            (cd "$run" && TMPDIR="$cef_tmp" SPECULAR_ERROR_LOG="$run/errors.log" \
                "$app" --source cef --snapshot-size 1400x800 \
                --script "$run/$name.txt" "$canvas" 2>"$log")
            status=$?
            case $cef_tmp in /private/tmp/spc.?*) rm -rf "$cef_tmp" ;; esac
            (exit $status) ;;
        kit)
            # The window saves into the canvas it opens and keeps its state
            # beside it, so it opens a copy, with the files the canvas names.
            # The copy is named as a headless run names its one canvas.
            canvas=$(canvas_of "$script")
            space=$run/space
            mkdir -p "$space" "$run/config"
            if [ -n "${KIT_CONFIG:-}" ] && ! cp -R "$KIT_CONFIG"/. "$run/config/"; then
                echo "KIT_CONFIG: could not copy $KIT_CONFIG into $run/config" >&2
                exit 2
            fi
            cp "$canvas" "$space/Canvas 1.canvas"
            for beside in "$(dirname "$canvas")"/*.md "$(dirname "$canvas")"/assets; do
                [ -e "$beside" ] && cp -R "$beside" "$space/"
            done
            (cd "$run" && SPECULAR_SHELL_SCRIPT_FILE="$script" \
                SPECULAR_FLOAT_WINDOW=1 TMPDIR="$run/tmp" \
                SPECULAR_NATIVE_CONFIG_DIR="$run/config" \
                SPECULAR_PORT=0 SPECULAR_DISCOVERY_FILE="$run/discovery.json" \
                SPECULAR_ERROR_LOG="$run/errors.log" \
                ${KIT_WRAP:-} perl -e 'alarm 300; exec @ARGV' \
                "$app" ${KIT_ARGS:-} "$space/Canvas 1.canvas" 2>"$log") ;;
    esac
    status=$?
    if [ $status -eq 0 ]; then
        passed=$((passed + 1))
        skipped=$(sed -n 's/^skipped \([0-9]*\) window-only steps:$/\1/p' "$log")
        # A Kit run says how many steps it went on from before the window
        # showed them; their lines are in the log.
        late=$(sed -n 's/^settle timeouts: \([1-9][0-9]*\) of .*/\1/p' "$log")
        echo "pass $name${skipped:+ (skipped $skipped window steps)}${late:+ ($late settle timeouts)}"
    elif [ "$mode" = headless ] && grep -q "no GPU to draw with" "$log"; then
        unavailable="$unavailable $name"
        echo "unavailable: headless: $name: no GPU adapter"
    else
        failed="$failed $name"
        reason=$(grep -E "^Error|^specular:|panicked" -A4 "$log" | grep -v "^$" | head -6)
        [ -n "$reason" ] || reason=$(tail -3 "$log")
        echo "FAIL $name"
        echo "$reason" | sed 's/^/    /'
    fi
done

if [ "$mode" = cef ] && command -v specular >/dev/null; then
    for verbs in cli-pages presence; do
        if "$here/cef/$verbs.sh" "$app" "$out/$verbs" >"$out/$verbs.log" 2>&1; then
            passed=$((passed + 1))
            echo "pass $verbs"
        else
            failed="$failed $verbs"
            echo "FAIL $verbs (see $out/$verbs.log)"
        fi
    done
fi

echo "$passed passed${unavailable:+, unavailable:$unavailable}${failed:+, failed:$failed}"
[ -n "$failed" ] && exit 1
[ -n "$unavailable" ] && exit 3
exit 0
