#!/usr/bin/env bash
# Downloads the agent-browser release the CLI's browse verbs run, as
# upstream ships it, checks it against the pinned hashes and prints the
# binary's path on its last line. Does nothing when it is already there.
#
# Beside the binary it keeps the release's core skill, which the binary does
# not embed: `<dir>/bin/agent-browser` finds it at `<dir>/skill-data/core`,
# and bundle-app.sh copies it into the app. Upstream publishes no checksums,
# so these are computed from the assets: the binaries' SHA-256, and for the
# skill the SHA-256 of `shasum -a 256` over its files, sorted by path, as
# `tree_hash` below prints it. GitHub's source tarball is not byte-stable,
# so the skill is checked after it is unpacked.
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
SKILL_TREE_SHA256="e098756107507673cc1961c931ade37fd935628bc8104f6fc880b57afb98595e"
REPO="https://github.com/vercel-labs/agent-browser"

case "$(uname -m)" in
  arm64) arch=arm64 sha="$SHA256_ARM64" ;;
  x86_64) arch=x64 sha="$SHA256_X64" ;;
  *) echo "agent-browser ships no macOS build for $(uname -m)" >&2; exit 1 ;;
esac

dir="${AGENT_BROWSER_HOME:-$HOME/.cache/specular/agent-browser-$VERSION}"
bin="$dir/bin/agent-browser"
skill="$dir/skill-data/core"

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

if [[ ! -f "$skill/SKILL.md" ]] || [[ "$(tree_hash "$skill")" != "$SKILL_TREE_SHA256" ]]; then
  echo "Downloading agent-browser $VERSION's core skill..." >&2
  work="$(mktemp -d)"
  trap 'rm -rf "$work"' EXIT
  curl -fsSL -o "$work/source.tar.gz" "$REPO/archive/refs/tags/$VERSION.tar.gz"
  root="agent-browser-${VERSION#v}"
  tar -xzf "$work/source.tar.gz" -C "$work" "$root/skill-data/core"
  [[ "$(tree_hash "$work/$root/skill-data/core")" == "$SKILL_TREE_SHA256" ]] \
    || { echo "agent-browser $VERSION's core skill does not match its pinned hash" >&2; exit 1; }
  rm -rf "$skill"
  mkdir -p "$dir/skill-data"
  mv "$work/$root/skill-data/core" "$skill"
fi

echo "$bin"
