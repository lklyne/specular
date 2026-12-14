#!/usr/bin/env bash
# The mod surface's audit, rerunnable: one folder of plain text that says
# what is shipped, what it names and binds, what the crates depend on, and
# which tests mention each mod.
#
#   native/scripts/mod-audit.sh            # into a fresh folder under TMPDIR
#   OUT=some/folder native/scripts/mod-audit.sh
#
# It writes, and prints the folder at the end:
#
#   mods.txt     the inventory `cargo test -p specular-mods --test inventory`
#                makes and holds to crates/specular-mods/tests/inventory.txt:
#                every command, state key, function and host component with
#                the revision that added it and where it is registered; each
#                shipped mod's manifest, the names its scripts use, the calls
#                whose name is built at run time (listed as unknown), and the
#                keys it read rendering over a fresh app (a runtime
#                observation); each shipped theme's bindings and what the app
#                draws there with the mod turned off (its native alternative).
#   crates.txt   every workspace crate's dependencies on the others, from
#                `cargo metadata`, by kind (normal, dev, build) and target.
#                specular-shell/tests/layers.rs is the check of these edges;
#                this is the list to read.
#   tests.txt    for each shipped mod, the test and scenario files that name
#                it in quotes. A static search: a file listed may not test
#                the mod, and a test that reaches it by another name is
#                missed.
#
# A drift between mods.txt and inventory.txt fails the inventory test, and
# this script says so and exits 1; mods.txt is still written. Nothing is
# written outside OUT, and no app is started.
set -euo pipefail

native="$(cd "$(dirname "$0")/.." && pwd)"
tmp="${TMPDIR:-/tmp}"
out="${OUT:-$(mktemp -d "${tmp%/}/specular-mod-audit.XXXXXX")}"
mkdir -p "$out"
out="$(cd "$out" && pwd)"
cd "$native"

status=0
INVENTORY_OUT="$out/mods.txt" cargo test -q -p specular-mods --test inventory \
  > "$out/inventory-test.log" 2>&1 || status=$?
[[ -s "$out/mods.txt" ]] || { cat "$out/inventory-test.log" >&2; echo "no inventory written" >&2; exit 2; }

cargo metadata --format-version 1 --no-deps 2> /dev/null | python3 -I -c '
import json, sys
meta = json.load(sys.stdin)
ours = {p["name"] for p in meta["packages"]}
print("# Each workspace crate and the workspace crates it depends on.")
print("# kind: normal, dev or build; target: a cfg when the edge is platform-only.")
for package in sorted(meta["packages"], key=lambda p: p["name"]):
    edges = sorted(
        (d["name"], d.get("kind") or "normal", d.get("target") or "")
        for d in package["dependencies"] if d["name"] in ours
    )
    print(f"\n{package['"'"'name'"'"']}")
    for name, kind, target in edges:
        print(f"  {kind:6} {name}" + (f"  [{target}]" if target else ""))
' > "$out/crates.txt"

{
  echo "# Test and scenario files that name each shipped mod in quotes (static search)."
  for dir in crates/specular-mods/mods/*/; do
    name="$(basename "$dir")"
    [[ -f "$dir/mod.json" ]] || continue
    echo
    echo "$name"
    { grep -rlE "[\"'\`]$name[\"'\`/]" crates/*/tests fixtures/scenarios 2> /dev/null || true; } \
      | LC_ALL=C sort | sed 's/^/  /'
  done
} > "$out/tests.txt"

echo "wrote $out: mods.txt crates.txt tests.txt"
if (( status != 0 )); then
  grep -A4 "drifted" "$out/inventory-test.log" >&2 || tail -20 "$out/inventory-test.log" >&2
  echo "FAIL: the inventory drifted from crates/specular-mods/tests/inventory.txt (see above)" >&2
  exit 1
fi
