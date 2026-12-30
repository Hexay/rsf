#!/usr/bin/env bash
# Every vector test, one combined per-fn status (docs/net/VECTOR-LINE.md): rsf-server's bench (RSF_VECTORS_STATUS,
# against the merge base's baseline, so a caller's lost pass fails it) and the engine-free crates' tests.
# Seconds once built. Prints the combined status path (tools/vector-status.py) last; exit 1 when a test fails.
# VECTOR_CHECK_EMIT=1 also runs the emitted bodies (status.emit.json). A clean HEAD's statuses go to out/vectors-status/.
# usage: tools/vector-check.sh <out dir>   (from the checkout root)
set -uo pipefail
out=${1:?usage: tools/vector-check.sh <out dir>}
mkdir -p "$out" || exit 2
out=$(realpath "$out")
rc=0
base=
if s=$(git merge-base HEAD origin/master 2>/dev/null); then
  for _ in $(seq 0 200); do
    [ -f "out/vectors-baseline/$s.json" ] && { base=$PWD/out/vectors-baseline/$s.json; break; }
    s=$(git rev-parse -q --verify "$s^") || break
  done
fi
# gotcha (fixgate.sh): with CARGO_BUILD_BUILD_DIR set, a test linking libsteam_api.so needs its OUT_DIR on the path
bdir=$(cargo metadata -q --format-version 1 --no-deps | python3 -I -c 'import json,sys; d=json.load(sys.stdin); print(d.get("build_directory") or d["target_directory"])')
steam=$(ls -td "$bdir"/sim/build/steamworks-sys-*/out/libsteam_api.so 2>/dev/null | head -n 1)
[ -n "$steam" ] && export LD_LIBRARY_PATH="$(dirname "$steam")${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
# fnlocal --baseline reads the same file: a changed fn may pass strictly more than there (fnproof.rs)
[ -n "$base" ] && export RSF_VECTORS_BASELINE=$base && cp "$base" "$out/baseline.json"
RSF_VECTORS_STATUS=$out/server.json tools/locked.sh build nice -n 10 \
  cargo test -q -j 4 --profile sim --no-default-features -p rsf-server --test vectors -- --nocapture >"$out/server.log" 2>&1 ||
  { echo "vector-check: rsf-server vectors FAIL ($out/server.log)" >&2; rc=1; }
for c in io farm deploy vehicle npc; do
  nice -n 10 cargo test -q -j 4 -p "rsf-$c" --test vectors -- --nocapture >"$out/ef-$c.log" 2>&1 ||
    { echo "vector-check: rsf-$c vectors FAIL ($out/ef-$c.log)" >&2; rc=1; }
done
[ -f "$out/server.json" ] || { echo "vector-check: no rsf-server status ($out/server.log)" >&2; exit 1; }
python3 -I tools/vector-status.py "$out/server.json" "$out" >"$out/status.json" || exit 1
# the emitted bodies' status (tests/emit_vectors.rs RSF_EMIT_STATUS), for `porttags progress`: a slow emit build
if [ -n "${VECTOR_CHECK_EMIT:-}" ]; then
  for c in server io; do
    RSF_EMIT_STATUS=$out/emit-$c.json tools/locked.sh build nice -n 10 \
      cargo test -q -j 4 --profile sim --no-default-features --features emit -p "rsf-$c" --test emit_vectors -- --nocapture >"$out/emit-$c.log" 2>&1 ||
      { echo "vector-check: rsf-$c emit_vectors FAIL ($out/emit-$c.log)" >&2; rc=1; }
  done
  python3 -I tools/vector-status.py --sum "$out"/emit-server.json "$out"/emit-io.json >"$out/status.emit.json" || exit 1
fi
# porttags progress reads a clean HEAD's statuses from here (tools/porttags/src/passing.rs)
if [ -z "$(git status --porcelain --untracked-files=no)" ]; then
  h=$(git rev-parse HEAD) && mkdir -p out/vectors-status
  for s in status status.emit; do
    [ -f "$out/$s.json" ] && cp "$out/$s.json" "out/vectors-status/.$h.$s.$$" && mv "out/vectors-status/.$h.$s.$$" "out/vectors-status/$h${s#status}.json"
  done
  ls -t out/vectors-status/*.json 2>/dev/null | tail -n +401 | xargs -r tools/rm-out.sh
  # a landed tip that passed is the next gates' baseline (tools/fixgate.sh)
  if [ $rc = 0 ] && git merge-base --is-ancestor "$h" origin/master; then
    mkdir -p out/vectors-baseline && cp "$out/server.json" "out/vectors-baseline/.$h.$$" && mv "out/vectors-baseline/.$h.$$" "out/vectors-baseline/$h.json"
    ls -t out/vectors-baseline/*.json 2>/dev/null | tail -n +201 | xargs -r tools/rm-out.sh
  fi
fi
echo "$out/status.json"
exit $rc
