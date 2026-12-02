#!/usr/bin/env bash
# tools/truth-trial.sh on a toy truth dir, and ab-bytes.sh --trial-truth's B wrapper end to end on stub replays.
# usage: tools/truth-trial-test.sh
set -u
tools=$(cd "$(dirname "$0")" && pwd)
d=$(mktemp -d) && cd "$d" || exit 2
trap 'rm -rf "$d"' EXIT
export TRUTH_DIR=$d/truth
mkdir -p truth stage
fail=0
check() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; fail=1; fi; }
echo old >truth/a.json; echo kept >truth/k.json
echo A >stage/a.json; echo N >stage/n.json
t=$("$tools/truth-trial.sh" stage ov)
check "prints the overlay's absolute path" '[ "$t" = "$d/ov" ]'
check "a staged file wins" '[ "$(cat ov/a.json)" = A ]'
check "a new staged file is added" '[ "$(cat ov/n.json)" = N ]'
check "installed files show through" '[ "$(cat ov/k.json)" = kept ]'
check "installed truth untouched" '[ "$(cat truth/a.json)" = old ] && [ ! -e truth/n.json ]'
check "an existing out dir is refused" '! "$tools/truth-trial.sh" stage ov 2>/dev/null'
mkdir empty
check "an empty staged dir is refused" '! "$tools/truth-trial.sh" empty ov2 2>/dev/null'
check "a missing staged dir is refused" '! "$tools/truth-trial.sh" nope ov3 2>/dev/null'

# ab-bytes --trial-truth: a stub replay that records which truth each side's `regress run` saw
git init -q repo && mkdir -p repo/tools repo/data/regress && cp "$tools"/{ab-bytes.sh,truth-trial.sh,rm-out.sh} repo/tools/
printf '#!/bin/sh\n[ "$1 $2" = "regress run" ] && echo "${RSF_REGRESS_TRUTH:-installed}" >>%s/seen\nexit 0\n' "$d" >stub
chmod +x stub
(cd repo && AB_HELD=1 AB_CACHE=0 AB_OUT=$d/abo AB_TRIAL_TRUTH=$d/stage tools/ab-bytes.sh "$d/stub" "$d/stub" e1 >/dev/null 2>&1)
check "A saw installed truth" 'grep -qx installed seen'
check "B saw an overlay with the staged file" '[ "$(grep -vx installed seen | wc -l)" = 1 ]'
check "the overlay is gone after the run" '[ ! -e "$(grep -vx installed seen)" ]'
check "the report names the trial" 'grep -q "^trial truth: B on a.json n.json over $d/truth" abo/report.txt'
exit $fail
