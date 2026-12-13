#!/usr/bin/env bash
# The shipped mods `star`, `status` and `dock` type-checked against the
# checked-in specular.d.ts, as their folders are in an app home, with the
# number of diagnostics held to a recorded baseline. It catches a change to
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
#
# These mods are checked as the host checks them: `strictNullChecks` off
# (the jsconfig.json gpui-shell writes), against the `gpui-kit` declarations
# this build writes. Those come from running `mod check` on a copy of `star`,
# which writes gpui-kit.d.ts beside it; its own `declare module "specular"`
# is cut out so `specular` resolves to the checked-in file instead.
#
# The mods have diagnostics of their own that are not this check's to fix
# (untyped callback parameters, a colour string where a `#rrggbb` literal
# type is wanted). It fails when the count rises above BASELINE: read the
# new ones in the printed list. When it falls, lower BASELINE to match.
# Not run in CI: it needs a Rust build for the gpui-kit declarations.
set -euo pipefail

BASELINE=99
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

(cd "$work" && npx --yes -p typescript@5.8.3 tsc -p tsconfig.json > "$work/tsc.out" 2>&1) || true
count="$(grep -c 'error TS' "$work/tsc.out" || true)"
if ! grep -q 'error TS' "$work/tsc.out" && [[ -s "$work/tsc.out" ]]; then
  echo "tsc did not run:" >&2
  cat "$work/tsc.out" >&2
  exit 2
fi
if (( count > BASELINE )); then
  sed "s#$work/##" "$work/tsc.out"
  echo "FAIL: ${MODS[*]} have $count diagnostics against specular.d.ts, more than the $BASELINE recorded" >&2
  exit 1
fi
if (( count < BASELINE )); then
  echo "pass: $count diagnostics, fewer than the $BASELINE recorded; lower BASELINE in $0 to $count"
else
  echo "pass: $count diagnostics, the $BASELINE recorded"
fi
