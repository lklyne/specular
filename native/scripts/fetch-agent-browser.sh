#!/usr/bin/env bash
# Downloads the agent-browser release the CLI's browse verbs run, as
# upstream ships it, checks it against the pinned hashes and prints the
# binary's path on its last line. Does nothing when it is already there.
#
# Beside the binary it keeps the release's skills named in SKILLS, which the
# binary does not embed: `<dir>/bin/agent-browser` finds them in
# `<dir>/skill-data`, and bundle-app.sh copies them into the app. Upstream
# publishes no checksums, so these are computed from the assets: the
# binaries' SHA-256, and for the skills the SHA-256 of `shasum -a 256` over
# their files, sorted by path, as `tree_hash` below prints it. GitHub's
# source tarball is not byte-stable, so the skills are checked after they
# are unpacked.
#
# A bump is VERSION, the three hashes, and a run of
# fixtures/scenarios/cef/cli-pages.sh.
#
# Usage: fetch-agent-browser.sh
#   AGENT_BROWSER_HOME  where to keep it (default ~/.cache/specular/agent-browser-<version>)
set -euo pipefail

VERSION="v0.45.0"
SHA256_ARM64="bdd665cddefcc61488e0ffe383d7aee33d47b7a6b5b36dc75ae10d1e827826f7"
SHA256_X64="4696167af4c90394c1cd1da78d461f39bd074d3e0d686ac57cf67b29e28b2171"
# `core` is the command reference; `modern-web-guidance` checks a built page
# against Chrome's guides.
SKILLS=(core modern-web-guidance)
SKILL_TREE_SHA256="78379c980a6d845fef5ac2c22096531658a891fed9850f8f4f2c310eb2a2b78d"
REPO="https://github.com/vercel-labs/agent-browser"

case "$(uname -m)" in
  arm64) arch=arm64 sha="$SHA256_ARM64" ;;
  x86_64) arch=x64 sha="$SHA256_X64" ;;
  *) echo "agent-browser ships no macOS build for $(uname -m)" >&2; exit 1 ;;
esac

dir="${AGENT_BROWSER_HOME:-$HOME/.cache/specular/agent-browser-$VERSION}"
bin="$dir/bin/agent-browser"
skills="$dir/skill-data"

tree_hash() {
  (cd "$1" && find . -type f -print0 | LC_ALL=C sort -z | xargs -0 shasum -a 256) \
    | shasum -a 256 | cut -d ' ' -f 1
}

matches() { echo "$sha  $1" | shasum -a 256 -c - >/dev/null 2>&1; }

if [[ ! -f "$bin" ]] || ! matches "$bin"; then
  echo "Downloading agent-browser $VERSION ($arch)..." >&2
  mkdir -p "$dir/bin"
  part="$bin.part"
  curl -fsSL -o "$part" "$REPO/releases/download/$VERSION/agent-browser-darwin-$arch"
  matches "$part" || { rm -f "$part"; echo "agent-browser $VERSION does not match its pinned hash" >&2; exit 1; }
  chmod +x "$part"
  mv "$part" "$bin"
fi

have_skills() {
  local name
  for name in "${SKILLS[@]}"; do [[ -f "$1/$name/SKILL.md" ]] || return 1; done
  [[ "$(tree_hash "$1")" == "$SKILL_TREE_SHA256" ]]
}

if ! have_skills "$skills"; then
  echo "Downloading agent-browser $VERSION's skills..." >&2
  work="$(mktemp -d)"
  trap 'rm -rf "$work"' EXIT
  curl -fsSL -o "$work/source.tar.gz" "$REPO/archive/refs/tags/$VERSION.tar.gz"
  root="agent-browser-${VERSION#v}"
  tar -xzf "$work/source.tar.gz" -C "$work" "${SKILLS[@]/#/$root/skill-data/}"
  have_skills "$work/$root/skill-data" \
    || { echo "agent-browser $VERSION's skills do not match their pinned hash" >&2; exit 1; }
  rm -rf "$skills"
  mv "$work/$root/skill-data" "$skills"
fi

echo "$bin"
