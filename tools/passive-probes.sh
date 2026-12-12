#!/bin/sh
# Passive vector capture's probe file (docs/net/PROBES.md § Passive capture): one `save = true` vector
# probe per wired, tagged method vanilla calls that no vector covers (`porttags unvectored`), minus the
# hot ones, each sampled by `cap` (records per second) and `max` (records per arm). Arm it on a loaded
# vanilla (`botfarm repro run --probes $OUT/probes.toml`; never at boot, docs/net/PASSIVE-CAPTURE.md),
# then `vectors <probe.jsonl> --out <private dir>` and `RSF_VECTORS_DIR=<dir> task vectors`.
# usage (env): [OUT=out/passive] [REV=origin/master] [HOT=2000000] [CAP=2] [MAX=24] [COVERAGE=<porttags --coverage>]
#   HOT: census calls per hour above which a method is left out (its prefix alone costs ~1 % of a core
#   per 30k calls/s); the left-out ones go to $OUT/hot.tsv. Needs target/sim/porttags.
out=${OUT:-out/passive}
rev=${REV:-origin/master}
hot=${HOT:-2000000}
mkdir -p "$out" || exit 1
target/sim/porttags unvectored --rev "$rev" ${COVERAGE:+--coverage "$COVERAGE"} > "$out/unvectored.tsv" || exit 1
awk -F'\t' -v h="$hot" '$2 > h' "$out/unvectored.tsv" > "$out/hot.tsv"
awk -F'\t' -v h="$hot" '$2 <= h { print $1 }' "$out/unvectored.tsv" > "$out/fns.txt"
echo "passive-probes: $(wc -l < "$out/fns.txt") fns, $(wc -l < "$out/hot.tsv") hot ones left out (> $hot calls/h)"
tools/packets-ensure.sh "$out/fns.txt" "$out/packet-failed.txt" || exit 1
# cargo run, not target/sim/replay: it puts steamworks-sys' libsteam_api.so on the library path
cargo run -q --profile sim -p replay -- probes-gen --vectors passive --fns "$(paste -sd, "$out/fns.txt")" \
  --cap "${CAP:-2}" --max "${MAX:-24}" --out "$out/probes.toml" > "$out/probes-gen.log" 2>&1 || { tail -n 5 "$out/probes-gen.log"; exit 1; }
tail -n 1 "$out/probes-gen.log"
