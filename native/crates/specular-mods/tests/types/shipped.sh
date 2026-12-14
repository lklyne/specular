#!/usr/bin/env bash
# The shipped mods `star`, `status` and `dock` type-checked against the
# checked-in specular.d.ts, as their folders are in an app home, with their
# diagnostics held to a recorded baseline. It catches a change to
# specular.d.ts that breaks a real mod, which the fixtures beside this
# script (jsconfig.json) cannot see.
#
# Run from native/:
#
#   crates/specular-mods/tests/types/shipped.sh
#
#   MOD_CHECK=path  a built specular-mod-check (default: build it with
#                   cargo and use target/debug/specular-mod-check)
#   KEEP=1          keep the scratch folder (tsc.out, the tsconfig) to read
#   UPDATE=1        write what tsc found as the new shipped.baseline
#
# These mods are checked as the host checks them: `strictNullChecks` off
# (the jsconfig.json gpui-shell writes), against the `gpui-kit` declarations
# this build writes. Those come from running `mod check` on a copy of `star`,
# which writes gpui-kit.d.ts beside it; its own `declare module "specular"`
# is cut out so `specular` resolves to the checked-in file instead.
#
# The mods have diagnostics of their own that are not this check's to fix
# (untyped callback parameters, a colour string where a `#rrggbb` literal
# type is wanted). shipped.baseline records each diagnostic by its file,
# its code and the first line of its message, without its line and column,
# and how many times each of those comes; it fails on any other set or
# count, so a new error is hidden by one that went only when both have the
# same file, code and message. Lines are not compared, so a diagnostic
# that moved within its file passes. No diagnostics at all is a baseline
# like any other. UPDATE=1 rewrites the baseline. It
# fails too when tsc could not run, printed something other than
# diagnostics, or reported a configuration error (TS5xxx, TS6xxx, TS18xxx).
# Not run in CI: it needs a Rust build for the gpui-kit declarations.
set -euo pipefail

BASELINE="$(cd "$(dirname "$0")" && pwd)/shipped.baseline"
MODS=(star status dock)

here="$(cd "$(dirname "$0")" && pwd)"
native="$(cd "$here/../../../.." && pwd)"
declarations="$native/crates/specular-mods/specular.d.ts"
if [[ -z "${MOD_CHECK:-}" ]]; then
  (cd "$native" && cargo build -q -p specular-mod-check)
  MOD_CHECK="${CARGO_TARGET_DIR:-$native/target}/debug/specular-mod-check"
fi
[[ -x "$MOD_CHECK" ]] || { echo "missing $MOD_CHECK" >&2; exit 2; }

tmp="${TMPDIR:-/tmp}"
work="$(mktemp -d "${tmp%/}/specular-shipped-types.XXXXXX")" || work=""
case "$work" in
  "${tmp%/}"/specular-shipped-types.?*) [[ -d "$work" ]] ;;
  *) false ;;
esac || { echo "could not make a scratch folder under $tmp" >&2; exit 2; }
trap 'rm -rf "$work"' EXIT
if [[ -n "${KEEP:-}" ]]; then trap 'echo "kept $work"' EXIT; fi
mkdir -p "$work/tmp" "$work/home" "$work/kit"

for name in "${MODS[@]}"; do
  cp -R "$native/crates/specular-mods/mods/$name" "$work/$name"
done
cp -R "$work/star" "$work/kit/star"
HOME="$work/home" TMPDIR="$work/tmp" "$MOD_CHECK" "$work/kit/star" > "$work/kit/check.log" 2>&1 || {
  echo "mod check could not load star; see below" >&2
  cat "$work/kit/check.log" >&2
  exit 2
}
written="$work/kit/star/gpui-kit.d.ts"
[[ -s "$written" ]] || { echo "mod check wrote no gpui-kit.d.ts" >&2; exit 2; }
awk 'skip && /^}$/ { skip = 0; next } /^declare module "specular" \{$/ { skip = 1 } !skip' \
  "$written" > "$work/kit.d.ts"
grep -q '^declare module "gpui-kit" {$' "$work/kit.d.ts" || { echo "no gpui-kit module in $written" >&2; exit 2; }
if grep -q '^declare module "specular"' "$work/kit.d.ts"; then
  echo "the specular module was not cut out of $written" >&2
  exit 2
fi

files='"kit.d.ts"'
for name in "${MODS[@]}"; do files="$files, \"$name/main.js\""; done
cat > "$work/tsconfig.json" <<JSON
{
  "compilerOptions": {
    "target": "ES2022",
    "module": "ES2022",
    "moduleResolution": "bundler",
    "lib": ["ES2022"],
    "checkJs": true,
    "allowJs": true,
    "strict": true,
    "strictNullChecks": false,
    "noEmit": true,
    "skipLibCheck": true,
    "paths": { "specular": ["$declarations"] }
  },
  "files": [$files]
}
JSON

status=0
(cd "$work" && npx --yes -p typescript@5.8.3 tsc -p tsconfig.json > "$work/tsc.out" 2>&1) || status=$?
# tsc exits 0 clean, 1 or 2 with diagnostics; anything else, or output
# that is not diagnostics, is a compiler that did not check the mods.
diagnostic='^[^ (][^(]*\([0-9]+,[0-9]+\): error TS[0-9]+: '
if (( status > 2 )) || { (( status != 0 )) && ! grep -Eq "$diagnostic" "$work/tsc.out"; } \
  || grep -Ev "$diagnostic|^[[:space:]]|^$" "$work/tsc.out" | grep -q .; then
  echo "tsc did not check the mods (exit $status):" >&2
  sed "s#$work/##" "$work/tsc.out" >&2
  exit 2
fi
if grep -Eq 'error TS(5|6|18)[0-9]{3}:' "$work/tsc.out"; then
  echo "tsc reported a configuration error:" >&2
  grep -E 'error TS(5|6|18)[0-9]{3}:' "$work/tsc.out" | sed "s#$work/##" >&2
  exit 2
fi
# Each file, code and message with how many times it comes, sorted: one
# line `file code count message`. A clean run has none.
{ grep -E "$diagnostic" "$work/tsc.out" || true; } \
  | sed -E -e "s#$work/##g" \
      -e 's/^([^(]+)\([0-9]+,[0-9]+\): error (TS[0-9]+): (.*)$/\1 \2 \3/' \
  | LC_ALL=C sort | uniq -c \
  | sed -E 's/^ *([0-9]+) ([^ ]+) (TS[0-9]+) (.*)$/\2 \3 \1 \4/' > "$work/found"
if [[ -n "${UPDATE:-}" ]]; then
  cp "$work/found" "$BASELINE"
  echo "wrote $BASELINE"
  exit 0
fi
if ! diff -u "$BASELINE" "$work/found" > "$work/diff"; then
  sed "s#$work/##" "$work/tsc.out"
  cat "$work/diff"
  echo "FAIL: ${MODS[*]} have other diagnostics against specular.d.ts than $BASELINE records (- recorded, + now). Fix the new ones; when ones go, run again with UPDATE=1." >&2
  exit 1
fi
echo "pass: $(awk '{ n += $3 } END { print n + 0 }' "$work/found") diagnostics, each file, code and message as $BASELINE records"
