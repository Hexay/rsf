#!/usr/bin/env bash
# tools/ab-bytes.sh's A-key miss refusal: a full A/B whose A has no cached outputs for half its entries or more is
# refused at queue time and names the newest seeded master. Sourced by tools/wave-tools-test.sh after
# tools/ab-split-test.sh (needs its $h toy and stub locked.sh, $d's stub replays, check).
mc=$(git -C "$h" rev-parse HEAD)
mkdir -p "$h/out/merge-wave/20261208-000000" "$h/out/bin/$mc"
echo "$mc" >"$h/out/merge-wave/20261208-000000/head"
echo "ab-bytes --seed: 3 of 3 run dirs stored in out/ab-cache for x" >"$h/out/merge-wave/20261208-000000/ab-seed.txt"
cp "$d/repA" "$h/out/bin/$mc/replay"
rm -rf "${h:?}/out/ab-cache" "$h/out/ab-full"
abm() { (cd "$h" && AB_OUT=$h/$1 tools/ab-bytes.sh "$d/repA" "$d/repB" s x e 2>"$h/$1.err" >/dev/null); }
check "ab-amiss: a full A/B with no cached A outputs is refused (2)" 2 abm am1
check "ab-amiss: ... before queueing (no hold, no run dir)" 0 test ! -e "$h/am1/at-release.txt"
check "ab-amiss: ... naming the newest seeded master to merge" 0 grep -q "merge the newest seeded master ${mc:0:9}" "$h/am1.err"
check "ab-amiss: ... saying its archive misses too" 0 grep -q 'its archive misses 3 too: bakes changed' "$h/am1.err"
mkdir -p "$h/out/merge-wave/20261208-010000"
abm am1b
check "ab-amiss: a newer wave without a seed is named as running" 0 grep -q 'wave 20261208-010000 is running' "$h/am1b.err"
rmdir "$h/out/merge-wave/20261208-010000"
check "ab-amiss: FULL_A_MISS=1 runs it anyway" 1 env FULL_A_MISS=1 bash -c "$(declare -f abm); h='$h' d='$d'; abm am2"
# repA's stub key is ka<entry>: seed two of three
mkdir -p "$h/out/ab-cache/s" "$h/out/ab-cache/x"
echo 'ours.jsonl 0' >"$h/out/ab-cache/s/kas.sums"; echo 'ours.jsonl 0' >"$h/out/ab-cache/x/kax.sums"
rm -rf "${h:?}/out/ab-full"
check "ab-amiss: under half missing runs" 1 abm am3
check "ab-amiss: AB_CACHE=0 is not checked" 1 bash -c "rm -rf '$h/out/ab-cache' '$h/out/ab-full'; cd '$h' && AB_CACHE=0 AB_OUT='$h/am4' tools/ab-bytes.sh '$d/repA' '$d/repB' s x e >/dev/null 2>&1"
check "ab-amiss: a small A/B is not checked" 1 bash -c "cd '$h' && AB_OUT='$h/am5' tools/ab-bytes.sh '$d/repA' '$d/repB' x >/dev/null 2>&1"
