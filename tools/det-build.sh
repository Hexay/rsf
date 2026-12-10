#!/bin/bash
# The det entries' child (tools/replay/src/det/mod.rs physx_exe): <bin>-physx, the checkout's replay
# built with rsf-server/physx, then the plain build again so <checkout>/target/sim/replay stays the
# gate's. Builds only when <checkout>/data/regress holds det entries (`[replay.det]`); else exit 0.
# A failure leaves <bin>-physx.failed (the det entries report it; the others run) and exits 1.
# usage: tools/det-build.sh <checkout> <bin>   (callers ignore rc; env passes through, e.g. RSF_LTO)
set -u
[ $# = 2 ] || { sed -n '6p' "$0" >&2; exit 2; }
co=$1 bin=$2
here=$(cd "$(dirname "$0")" && pwd)
grep -qsl '^\[replay\.det\]' "$co"/data/regress/*.toml || exit 0
rm -f "$bin-physx" "$bin-physx.failed"
log=$bin-physx.build.txt
t=${CARGO_TARGET_DIR:-target}
[[ $t = /* ]] || t=$co/$t
t=$t/sim
build() { (cd "$co" && nice -n 10 "$here/locked.sh" build cargo build -q -j 4 --profile sim -p replay "$@") >>"$log" 2>&1; }
if build --features rsf-server/physx && cp "$t/replay" "$bin-physx.tmp" && mv "$bin-physx.tmp" "$bin-physx" && build; then
  rm -f "$log"
  exit 0
fi
rm -f "$bin-physx" "$bin-physx.tmp"
echo "physx build failed in $co ($log)" >"$bin-physx.failed"
echo "det-build: FAILED, det entries will report it: $(cat "$bin-physx.failed")" >&2
exit 1
