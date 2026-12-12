#!/bin/bash
# The det entries' child (tools/replay/src/det/mod.rs physx_exe): <bin>-physx, the checkout's replay with
# rsf-server/physx. Since replay carries physx itself (tools/replay/Cargo.toml; plain runs keep `+rsf.physx`
# off, byte-identical on all 300 entries 2026-12-11), the child is a reflink copy of the checkout's own
# <target>/sim/replay: no build, no lock. An older checkout (replay-at, bisect) still builds it into
# <target>/physx, so its plain <target>/sim/replay is never rebuilt. Runs only when <checkout>/data/regress
# holds det entries (`[replay.det]`); else exit 0.
# A failure leaves <bin>-physx.failed (the det entries report it; the others run) and exits 1.
# usage: tools/det-build.sh <checkout> <bin>   (callers ignore rc; env passes through, e.g. RSF_LTO)
set -u
[ $# = 2 ] || { sed -n '9p' "$0" >&2; exit 2; }
co=$1 bin=$2
here=$(cd "$(dirname "$0")" && pwd)
grep -qsl '^\[replay\.det\]' "$co"/data/regress/*.toml || exit 0
rm -f "$bin-physx" "$bin-physx.failed"
log=$bin-physx.build.txt
t=${CARGO_TARGET_DIR:-target}
[[ $t = /* ]] || t=$co/$t
if grep -qs '^rsf-server = .*features = \[[^]]*"physx"' "$co/tools/replay/Cargo.toml"; then
  # every caller has built <target>/sim/replay at this checkout's commit first (replay-at copies it to <bin> after)
  src=$t/sim/replay
  if cp --reflink=auto "$src" "$bin-physx.tmp" 2>>"$log" && mv "$bin-physx.tmp" "$bin-physx"; then
    rm -f "$log"
    exit 0
  fi
else
  build() { (cd "$co" && nice -n 10 "$here/locked.sh" build cargo build -q -j 4 --profile sim -p replay --target-dir "$t/physx" "$@") >>"$log" 2>&1; }
  if build --features rsf-server/physx && cp "$t/physx/sim/replay" "$bin-physx.tmp" && mv "$bin-physx.tmp" "$bin-physx"; then
    rm -f "$log"
    exit 0
  fi
fi
rm -f "$bin-physx" "$bin-physx.tmp"
echo "physx child failed in $co ($log)" >"$bin-physx.failed"
echo "det-build: FAILED, det entries will report it: $(cat "$bin-physx.failed")" >&2
exit 1
