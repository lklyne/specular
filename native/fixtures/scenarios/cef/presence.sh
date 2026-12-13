#!/usr/bin/env bash
# Every agent-browser verb that sends input, driven through the `specular`
# CLI and the page's CDP proxy, checked three ways at once: what the page
# received (site/record.js), the act the app logged for the agent's cursor
# (kind, point, agent, ticket), and when the proxy let the input go
# (ADR 0064). The cases are in presence.py beside this script.
#
# Like cli-pages.sh it starts its own web server and its own app on a
# scratch space, with a discovery file and a port of its own, so it never
# touches the user's space or a Specular that is already running, and it
# stops only what it started. The app logs at debug for the shell and at
# trace for the CDP hub, which is what the checks read.
#
# Usage: presence.sh [app-binary] [out-dir]
#   CLI=path    the CLI (default target/debug/specular-cli), run as `specular`
#   app-binary  the inner binary of a debug CEF bundle
#               (default target/debug/specular.app/Contents/MacOS/specular)
#   out-dir     where report.txt, timing.json and app.log go
#               (default runs/scenarios/cef/presence)
#   CASES=a,b   run only the named cases (see presence.py)
set -uo pipefail
# None of the caller's SPECULAR_ variables reach the app or the CLI: the
# diagnostic ones name files outside the run, and the rest change what
# runs. The ones the run needs are set below, into its own folder.
while IFS= read -r name; do unset "$name"; done < <(compgen -e | grep '^SPECULAR_')

here="$(cd "$(dirname "$0")" && pwd)"
native="$(cd "$here/../../.." && pwd)"
app="${1:-$native/target/debug/specular.app/Contents/MacOS/specular}"
out="${2:-$native/runs/scenarios/cef/presence}"
[[ -x "$app" ]] || { echo "missing $app; build with --features cef and bundle it" >&2; exit 2; }
cli="${CLI:-$native/target/debug/specular-cli}"
[[ -x "$cli" ]] || { echo "missing $cli; cargo build -p specular-cli" >&2; exit 2; }
if [[ -z "${AGENT_BROWSER_PATH:-}" ]]; then
  AGENT_BROWSER_PATH="$("$native/scripts/fetch-agent-browser.sh" | tail -n 1)" || exit 2
fi
export AGENT_BROWSER_PATH

work="$(mktemp -d)" || work=""
# Every path below is made from $work: with no scratch folder they would
# be /space, /config and the rest, so the run stops instead.
[[ -n "$work" && "$work" != / && -d "$work" ]] || { echo "could not make a scratch folder" >&2; exit 2; }
mkdir -p "$out" "$work/space" "$work/config" "$work/bin" || exit 2
ln -s "$cli" "$work/bin/specular"
export PATH="$work/bin:$PATH"
out="$(cd "$out" && pwd)"
pids=()
cleanup() {
  for pid in "${pids[@]:-}"; do [[ -n "$pid" ]] && kill "$pid" 2>/dev/null; done
  wait 2>/dev/null
  rm -rf "$work"
}
trap cleanup EXIT

port="$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])')"
# The cross-origin frame is this server under the name `localhost`.
(cd "$here/site" && exec python3 -m http.server "$port" --bind 127.0.0.1 >/dev/null 2>&1) &
pids+=($!)
site="http://127.0.0.1:$port"
cat > "$work/space/Pages.canvas" <<JSON
{"nodes":[
{"id":"pa","type":"link","x":0,"y":0,"width":1000,"height":700,"url":"$site/input.html"},
{"id":"pb","type":"link","x":1100,"y":0,"width":600,"height":400,"url":"$site/other.html"}
],"edges":[]}
JSON

export SPECULAR_DISCOVERY_FILE="$work/discovery.json"
# What the app would keep in the person's folders goes into the run: its
# error log (else ~/Library/Logs/Specular), kept beside the transcript,
# and the repos file.
export SPECULAR_ERROR_LOG="$out/errors.log"
export SPECULAR_REPOS_FILE="$work/config/repos.json"
export PRESENCE_LOG="$out/app.log" PRESENCE_OUT="$out" PRESENCE_SITE="$site"
SPECULAR_NATIVE_CONFIG_DIR="$work/config" SPECULAR_PORT=0 \
  RUST_LOG="info,specular_shell=debug,specular_shell::cdp::hub=trace" \
  "$app" --source cef "$work/space/Pages.canvas" > "$PRESENCE_LOG" 2>&1 &
pids+=($!)
export PRESENCE_APP_PID=$!
for _ in $(seq 1 100); do [[ -s "$SPECULAR_DISCOVERY_FILE" ]] && break; sleep 0.2; done
[[ -s "$SPECULAR_DISCOVERY_FILE" ]] || { echo "the app wrote no discovery file; see $PRESENCE_LOG" >&2; exit 2; }

python3 -B "$here/presence.py" 2>&1 | tee "$out/report.txt"
exit "${PIPESTATUS[0]}"
