#!/bin/bash
# Copies an evaluated run, without its build folders, to
# native/runs/study2/<run name>/ (not in git), where the record links it.
#
#   harness/archive.sh <run-dir>
set -euo pipefail
. "$(dirname "$0")/lib.sh"
test $# = 1 || die "usage: archive.sh <run-dir>"
RUN=$(run_path "$1")
test -f "$RUN/RESULT.md" || die "$RUN has no RESULT.md: evaluate it first"
DEST=$NATIVE/runs/study2/$(basename "$RUN")
test ! -e "$DEST" || die "$DEST exists"
mkdir -p "$DEST"
rsync -a --exclude 'box/work/repo/native/target/' --exclude 'eval/sub/' --exclude 'box/cargo/' \
  --exclude '*.sock' "$RUN/" "$DEST/"
say "archived to $DEST ($(du -sh "$DEST" | cut -f1)); the run's build folders can go: rm -rf $RUN/box/work/repo/native/target $RUN/eval/sub $RUN/box/cargo"
