#!/usr/bin/env bash
# Divergence hunt N against hunt PREV (docs/net/BOTFARM-RUN.md): botfarm under the vanilla + gate locks,
# archive the replay binary, triage, triage --vs PREV. Run from the repo root, in the background.
# usage: tools/hunt.sh N PREV [botfarm flags…]   (default: 3 vanillas, 40 scenarios, auto probes)
# The previous hunt's binary replays each kept window while the lanes play on (botfarm --vs-bin),
# so triage --vs only re-judges. Prints phase times and the headline numbers.
set -u
n=$1 p=$2; shift 2
t0=$(date +%s)
stamp() { echo "[$(($(date +%s) - t0))s] $*"; }
pc=$(grep -o '"commit": *"[0-9a-f]*"' "out/botfarm/hunt-$p/run.json" | grep -o '[0-9a-f]\{40\}')
[ -x "out/bin/$pc/replay" ] || { echo "hunt-$p's binary out/bin/$pc/replay is not archived"; exit 1; }
flags=("$@")
[ ${#flags[@]} -gt 0 ] || flags=(--vanillas 3 --scenarios gaps,auto,mutate,siege,reach --probes data/probes.auto.toml --max-scenarios 40)
tools/locked.sh vanilla env LOCK_CLASS=full tools/locked.sh gate task botfarm -- --run "hunt-$n" --vs-bin "$pc" "${flags[@]}" \
  >"out/botfarm/hunt-$n.console.log" 2>&1 || { echo "HUNT-FAILED"; tail -5 "out/botfarm/hunt-$n.console.log"; exit 1; }
stamp "played + replayed"
c=$(git rev-parse HEAD); mkdir -p "out/bin/$c" && cp -n target/sim/replay "out/bin/$c/replay"
target/sim/botfarm triage "hunt-$n" >/dev/null
LOCK_CLASS=full tools/locked.sh gate target/sim/botfarm triage "hunt-$n" --vs "hunt-$p" --vs-bin "$pc" --jobs 3 >"out/botfarm/hunt-$n.vs.log" 2>&1
stamp "triage + --vs"
awk -F'|' '/^\| \[s[0-9]+\]/{t+=$8; a+=$9} END{printf "actions differ %d/%d (%.1f%%)\n", a, t, 100*a/t}' "out/botfarm/hunt-$n/report.md"
awk -F'|' '/^\| [0-9]+ \| [0-9]+ \| state:/{s+=$3} END{print "state total", s}' "out/botfarm/hunt-$n/triage.md"
tail -3 "out/botfarm/hunt-$n.vs.log"
