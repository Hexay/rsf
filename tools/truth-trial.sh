#!/usr/bin/env bash
# Trial truth for a data A/B: a symlink overlay of the installed truth with every file of STAGED_DIR over it.
# usage: [TRUTH_DIR=out/truth/26139947] tools/truth-trial.sh <staged-dir> <out-dir>   (prints out-dir)
# Build it inside the gate hold (ab-bytes.sh --trial-truth does): installs only happen in a wave's hold, so the
# overlay then can't go stale or split the sides (docs/truth/TRUTH-EXTRACTOR.md § Trial truth).
set -u
[ $# -eq 2 ] || { sed -n '3p' "$0" >&2; exit 2; }
truth=$(realpath "${TRUTH_DIR:-out/truth/26139947}") || exit 2
staged=$(realpath "$1") || exit 2
[ -d "$truth" ] && [ -d "$staged" ] || { echo "truth-trial: need dirs: $truth $staged" >&2; exit 2; }
[ -n "$(ls -A "$staged")" ] || { echo "truth-trial: $staged is empty" >&2; exit 2; }
[ -e "$2" ] && { echo "truth-trial: $2 exists" >&2; exit 2; }
mkdir -p "$2" || exit 2
for f in "$truth"/* "$staged"/*; do ln -sfn "$f" "$2/${f##*/}" || exit 2; done
realpath "$2"
