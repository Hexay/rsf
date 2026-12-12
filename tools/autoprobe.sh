#!/usr/bin/env bash
# Vector probes for fns no hand-written data/vector-probes toml names: first PRIORITY's (fix-emit's near.tsv:
# group, Type.Method, ready|near) as auto-emit-ready-<n> / auto-emit-near-<n>, then the vector queue's bucket c
# (tools/vector-queue.py) as auto-<group>[-hot]-<n>, all in data/vector-probes/server/. Each file is
# `replay probes-gen --vectors --wide`, so every key comes from the fn's rsre packet (docs/net/PROBES.md
# § Vectors), a cut closure records the superset, and iterator/async fns are left out. Hot fns (> HOT census
# calls) get a tighter cap/max: arm those for short windows only. One file again: tools/probes-regen.sh <file>.
# Capture: docs/net/PASSIVE-CAPTURE.md § Queue probes.
# usage (env): [ONLY=emit-ready,…] [PRIORITY=out/emit/scale-emitscale/near.tsv|none] [QUEUE=out/vecfirst/queue.tsv]
#   [OUT=out/autoprobe] [CHUNK=250] [HOT=2000000] [CAP=4] [MAX=24] [HOTCAP=1] [HOTMAX=8]
#   [DEST=data/vector-probes/server] tools/autoprobe.sh
#   ONLY: (re)write just those file groups; the other auto-*.toml stay.
set -uo pipefail
top=$(git rev-parse --show-toplevel) || exit 2
cd "$top" || exit 2
queue=${QUEUE:-out/vecfirst/queue.tsv}
prio=${PRIORITY:-out/emit/scale-emitscale/near.tsv}
out=${OUT:-out/autoprobe}
dest=${DEST:-data/vector-probes/server}
only=${ONLY:-}
# every file this writes lives in $out or $dest: an input there would be read while it is rewritten
for in in "$queue" "$prio"; do
  r=$(realpath -m "$in")
  for d in "$out" "$dest"; do
    case "$r/" in "$(realpath -m "$d")"/*) echo "autoprobe: input $in is inside output dir $d" >&2; exit 2 ;; esac
  done
done
mkdir -p "$out" "$out/parts" || exit 1
rm -f "$out"/parts/* "$out"/plan.tsv
# probed: hand tomls, plus the auto files of groups this run keeps (a fn stays in its first group's file)
{ grep -rhoP '^fn = "\K[^"]+' data/vector-probes --include='*.toml' --exclude='auto-*.toml'
  for f in "$dest"/auto-*.toml; do
    [ -e "$f" ] || continue
    g=$(basename "$f" .toml); g=${g#auto-}; g=${g%-*}
    { [ -z "$only" ] || [[ ",$only," == *",$g,"* ]]; } || grep -hoP '^fn = "\K[^"]+' "$f"
  done
} | sort -u > "$out/probed.txt"
# plan.tsv: fn, file group; queue.tsv's columns by its header (group, bucket, census_calls, tag)
{ [ "$prio" = none ] || awk -F'\t' '$3 == "ready" || $3 == "near" { print $2 "\temit-" $3 }' "$prio"
  awk -F'\t' -v h="${HOT:-2000000}" 'NR == 1 { for (i = 1; i <= NF; i++) c[$i] = i; next }
    $c["bucket"] == "c" { g = $c["group"]; gsub(/[^a-z0-9]+/, "-", g); print $c["tag"] "\t" g ($c["census_calls"] > h ? "-hot" : "") }' "$queue"
} | awk -F'\t' -v only="$only" 'NR == FNR { done[$1] = 1; next }
    only != "" && index("," only ",", "," $2 ",") == 0 { next } !done[$1]++' "$out/probed.txt" - > "$out/plan.tsv"
# an iterator/async fn's body is its compiler `<Name>d__#` state machine (rsre folds it into the fn's
# packet): a probe on the fn records only the machine's creation, so its vectors would check nothing
jq -r '.Methods[].Type | select(test("/<[^>]+>d__#$")) | capture("^(?<t>.*)/<(?<m>[^>]+)>d__#$") | (.t | gsub("/"; "+")) + "." + .m' \
  "out/decomp/26139947/index.json" | sort -u > "$out/state-machines.txt" || exit 1
cut -f1 "$out/plan.tsv" | grep -vxF -f "$out/state-machines.txt" > "$out/fns.txt"
echo "autoprobe: $(wc -l < "$out/fns.txt") fns no hand toml names, $(cut -f1 "$out/plan.tsv" | grep -cxF -f "$out/state-machines.txt") iterator/async ones left out"
tools/packets-ensure.sh "$out/fns.txt" "$out/packet-failed.txt" || exit 1
# a nested type spelled with a dot (`AutoTurret.UpdateAutoTurretTick.ShouldAdd`): retry as `AutoTurret+…`
if [ -s "$out/packet-failed.txt" ]; then
  awk '{ n = split($0, p, "."); s = p[1]; for (i = 2; i <= n; i++) s = s (i == n - 1 ? "+" : ".") p[i]; print $0 "\t" s }' \
    "$out/packet-failed.txt" > "$out/nested.map"
  cut -f2 "$out/nested.map" > "$out/nested.txt"
  tools/packets-ensure.sh "$out/nested.txt" "$out/nested-failed.txt" || exit 1
  awk -F'\t' -v OFS='\t' 'NR == FNR { ok[$1] = 1; next } FILENAME ~ /map$/ { if (ok[$2]) to[$1] = $2; next }
    ($1 in to) { $1 = to[$1] } { print $1, $2 }' "$out/nested.txt" "$out/nested.map" "$out/plan.tsv" > "$out/plan.fixed"
  mv "$out/plan.fixed" "$out/plan.tsv"
  cut -f1 "$out/plan.tsv" | grep -vxF -f "$out/packet-failed.txt" | grep -vxF -f "$out/state-machines.txt" > "$out/fns.txt"
fi
awk -F'\t' -v o="$out/parts" 'NR == FNR { keep[$1] = 1; next } keep[$1] && !seen[$1]++ { print $1 > (o "/" $2 ".all") }' "$out/fns.txt" "$out/plan.tsv"
gen() {
  # cargo run, not target/sim/replay: it puts steamworks-sys' libsteam_api.so on the library path
  cargo run -q --profile sim -p replay -- probes-gen --vectors "$1" --fns "$(paste -sd, "$2")" --wide \
    --cap "$3" --max "$4" --out "$dest/$1.toml" >> "$out/probes-gen.log" 2>&1 || { tail -n 5 "$out/probes-gen.log"; return 1; }
}
: > "$out/probes-gen.log"
fail=0 files=0
for all in "$out"/parts/*.all; do
  g=$(basename "$all" .all)
  rm -f "$dest/auto-$g"-[0-9]*.toml
  sort "$all" > "$out/parts/$g.sorted"
  split -d -a 2 -l "${CHUNK:-250}" "$out/parts/$g.sorted" "$out/parts/$g.c" || exit 1
  for c in "$out/parts/$g".c??; do
    n=$((10#${c##*.c} + 1))
    if [[ $g == *-hot ]]; then gen "auto-$g-$n" "$c" "${HOTCAP:-1}" "${HOTMAX:-8}"; else gen "auto-$g-$n" "$c" "${CAP:-4}" "${MAX:-24}"; fi || fail=1
    files=$((files + 1))
  done
done
echo "autoprobe: $files files written, $(grep -ho '^fn = ' "$dest"/auto-*.toml | wc -l) probes in all auto files ($(grep -h '^state = .*"@' "$dest"/auto-*.toml | wc -l) with a superset), $(du -ch "$dest"/auto-*.toml | tail -n 1 | cut -f1)"
exit $fail
