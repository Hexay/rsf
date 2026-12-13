#!/usr/bin/env bash
# Fix-branch / merge gate: build, test and clippy in ONE build-lock hold, then the regression set
# under the gate lock (docs/net/FIX-AGENT-BRIEF.md § Before pushing).
# usage: [FULL=1] tools/fixgate.sh [--no-regress] [--no-clippy] [regress-run args…]   (run inside the checkout to gate)
# One line per stage: `<stage> ok|FAIL <exit> <s>s`; logs in out/gate/<checkout>-<stamp>/. Exit 0 = all green.
# Without regress args only the entries `porttags select` picks for the diff against origin/master
# run (docs/net/replay/REGRESS.md § Selective gate); FULL=1 runs all and is the only stamped gate.
# REGRESS_J (default 7: p90 replay PSS 1.1 GB, research/speed/agent-time.md § Replay memory) = `regress run -j`. PKGS overrides the tested packages.
set -uo pipefail
if [ "${1:-}" = --cargo ]; then
  # clippy: 0 none, 1 clippy first (prepush), 2 clippy last (wave; it never caught a bug in prepush, 2026-11-24..12-08); both lint features
  log=$2; clippy=$3
  pk=${PKGS:--p rsf-server -p replay -p rsf-physics -p porttags -p rsf-ai -p rsf-npc -p rsf-nav -p rsf-vehicle -p rsf-plugins -p rsf-deploy -p rsf-farm -p rsf-io}
  # porttags' tests read other crates' sources as files: they run whatever PKGS names (wave 37)
  [[ " $pk " == *" -p porttags "* ]] || pk="-p porttags $pk"
  # tests build rsf-server with replay's physx (tools/replay/Cargo.toml), so its lib stays the build stage's unit
  px=
  [[ " $pk " == *" -p rsf-server "* || " $pk " == *" -p fuzz "* ]] && px="--features rsf-server/physx"
  bdir=$(cargo metadata -q --format-version 1 --no-deps | python3 -I -c 'import json,sys; d=json.load(sys.stdin); print(d.get("build_directory") or d["target_directory"])')
  run() {
    local name=$1 t=$(date +%s) rc gone; shift
    "$@" >"$log/$name.txt" 2>&1; rc=$?
    # Gotcha: build-dir rlibs vanish mid-build (cause open, out/.cargo-vanish.log); cargo rebuilds them on a rerun
    gone=$(grep -oE "E0463.*|no such file or directory: '$bdir/[^']*'|extern location for [a-z0-9_]+ does not exist" "$log/$name.txt" | sort -u | head -n 5)
    if [ $rc != 0 ] && [ -n "$gone" ]; then
      echo "$(date -Is) $(basename "$PWD") $name: $(echo "$gone" | tr '\n' ' ')" >>out/.cargo-vanish.log
      mv "$log/$name.txt" "$log/$name.vanish.txt"
      "$@" >"$log/$name.txt" 2>&1; rc=$?
    fi
    echo "$name $([ $rc = 0 ] && echo ok || echo FAIL) $rc $(($(date +%s) - t))s"
    [ -z "${PREPUSH_LOG:-}" ] || echo "$(date -Is) $(basename "$PWD") $name $rc $(($(date +%s) - t))" >>"$PREPUSH_LOG"
    [ $rc = 0 ] || { grep -E '^(error|warning)|panicked|FAILED|^test result|lacks|UNJUSTIFIED|^  section|^porttags:|^floatcast:|^crates/' "$log/$name.txt" | grep -v '^warning: casting `f' | head -n 12; exit 1; }
  }
  rcargo() { tools/rcargo.sh "$@"; }
  # the opt-in features (physx broke unnoticed once; steam), when rsf-server is in the set: prepush runs it too, so
  # it fails at the agent; the wave's right after its build (last, it failed wave 20261210-172001's try 1 at 956 s)
  features() {
    [[ " $pk " == *" -p rsf-server "* ]] || return 0
    run clippy-features rcargo clippy -q -j 4 --profile sim -p rsf-server --features physx,steam --all-targets -- -D warnings
  }
  [ -z "${PREPUSH_LOG:-}" ] || [ -z "${PREPUSH_REQ:-}" ] || echo "$(date -Is) $(basename "$PWD") lock-wait 0 $(($(date +%s) - PREPUSH_REQ))" >>"$PREPUSH_LOG"
  # prepush (level 1): clippy first, check-only (~84 s in a wave): it failed fix-monooracle3 at minute 41 when last
  # both levels lint alike: clippy force-warns floatcast's lint (stays a warning under -D warnings) and floatcast reads
  # its log (a second clippy pass cost 265-532 s per prepush; the wave ran no floatcast at all, 2026-12-11)
  lint() {
    # shellcheck disable=SC2086
    run clippy rcargo clippy -q -j 4 --profile sim $pk --all-targets -- -D warnings --force-warn clippy::cast_possible_truncation
    run floatcast python3 -I tools/floatcast.py . "$log/clippy.txt" --list
  }
  [ "$clippy" = 1 ] && lint
  [ "$clippy" = 1 ] && features
  # FIXGATE_NO_BINS: prepush.sh, when no input of replay and botfarm changed
  bins="-p replay -p botfarm"
  [ -z "${FIXGATE_NO_BINS:-}" ] || bins=
  # shellcheck disable=SC2086
  run build rcargo build -q -j 4 --profile sim $bins -p porttags
  [ "$clippy" = 2 ] && features
  # tools/wave-cargo.sh queues the wave's gate from here
  [ -n "${FIXGATE_BUILT:-}" ] && : >"$FIXGATE_BUILT"
  run porttags "${CARGO_TARGET_DIR:-target}/sim/porttags" lint
  run pins "${CARGO_TARGET_DIR:-target}/sim/porttags" pins
  # Without default features rsf-server's lib is the build stage's unit (replay's), so no second lib compile.
  # shellcheck disable=SC2086
  run test-build rcargo test -q -j 4 --profile sim --no-default-features $pk $px --no-run
  # Gotcha: cargo puts a -sys crate's OUT_DIR on the test loader path only inside the target dir, and
  # CARGO_BUILD_BUILD_DIR moves it out, so test binaries linking libsteam_api.so exit 127.
  steam=$(ls -td "$bdir"/sim/build/steamworks-sys-*/out/libsteam_api.so 2>/dev/null | head -n 1)
  [ -n "$steam" ] && export LD_LIBRARY_PATH="$(dirname "$steam")${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
  # Gotcha: a proc-macro crate's test binary (rsf-port) loads libstd-*.so, which this rustup toolchain ships only in the target libdir.
  export LD_LIBRARY_PATH="$(rustc --print target-libdir)${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
  # tests/vectors.rs writes per-fn outcomes for `porttags select --vectors` (test cwd = the crate)
  export RSF_VECTORS_STATUS="$PWD/$log/vectors.json"
  # every vector twice in two orders, failing on any changed outcome (a state leak, livestock SpawnPins): ~+15 s
  export RSF_VECTORS_SHUFFLE=${RSF_VECTORS_SHUFFLE:-1}
  # passes lost against the merge base's wave (tests/vectors.rs RSF_VECTORS_BASELINE): nearest first-parent one stored
  if [ -z "${RSF_VECTORS_BASELINE:-}" ] && s=$(git merge-base HEAD origin/master 2>/dev/null); then
    for _ in $(seq 0 50); do
      [ -f "out/vectors-baseline/$s.json" ] && { export RSF_VECTORS_BASELINE="$PWD/out/vectors-baseline/$s.json"; break; }
      s=$(git rev-parse -q --verify "$s^") || break
    done
  fi
  # shellcheck disable=SC2086
  run test rcargo test -q -j 4 --profile sim --no-default-features $pk $px
  [ "$clippy" = 2 ] && lint
  exit 0
fi

regress=1 clippy=2
while [ $# -gt 0 ]; do
  case $1 in
    --no-regress) regress=; shift ;;
    --no-clippy) clippy=0; shift ;;
    *) break ;;
  esac
done
top=$(git rev-parse --show-toplevel) || exit 2
cd "$top" || exit 2
log=out/gate/$(basename "$top")-$(date +%Y%m%d-%H%M%S)
mkdir -p "$log" out/gate/stamps
dirty=$([ -n "$(git status --porcelain --untracked-files=no; git status --porcelain -- crates tools data Cargo.toml Cargo.lock)" ] && echo -dirty)
echo "gate $(git rev-parse --short HEAD)$dirty → $log"
# A full green gate of a clean tree stamps (tree, out/ inputs); the same pair again is skipped
# (replays are deterministic). FORCE=1 re-runs.
stamp=
if [ -z "$dirty" ] && [ -n "$regress" ] && [ "$clippy" = 2 ] && [ $# = 0 ] && [ -z "${PKGS:-}" ]; then
  stamp=out/gate/stamps/$(git rev-parse HEAD^{tree})-$(find out/truth/26139947 out/physics/26139947 out/building/26139947 \
    out/combat/26139947 out/climate/26139947 out/occlusion/26139947 out/regress -type f ! -path '*/last-*' \
    ! -path '*/cache/*' ! -name 'coverage.json*' ! -name '*-shm' ! -name '*.lock' ! -name '*.got' -printf '%p %s %T@\n' 2>/dev/null | sort | sha1sum | cut -c1-16)
  [ -z "${FORCE:-}" ] && [ -n "${FULL:-}" ] && [ -f "$stamp" ] && { echo "gate ok: this tree and inputs passed already ($(head -n 1 "$stamp"))"; exit 0; }
fi
t0=$(date +%s)
LOCK_REMOTE_OK=1 tools/locked.sh build "$0" --cargo "$log" "$clippy" || { echo "gate FAIL after $(($(date +%s) - t0))s"; exit 1; }
if [ -n "$regress" ]; then
  t=$(date +%s)
  bin=${CARGO_TARGET_DIR:-target}/sim/replay
  # det entries' physx child, after the build stage's lock (no-op without det entries; a failure fails only those)
  tools/det-build.sh "$PWD" "$bin" || echo "det-build FAIL: det entries will error ($(cat "$bin-physx.failed" 2>/dev/null))"
  if [ $# = 0 ] && [ -z "${FULL:-}" ]; then
    vec=() && [ -f "$log/vectors.json" ] && vec=(--vectors "$log/vectors.json")
    sel=$("${CARGO_TARGET_DIR:-target}/sim/porttags" select -v "${vec[@]}" 2>"$log/select.txt") || { echo "select FAIL"; tail -n 3 "$log/select.txt"; exit 1; }
    tail -n 1 "$log/select.txt"
    # every changed fn passes its vectors (docs/net/replay/REGRESS.md § Selective gate): no regress
    [ "$sel" = VECTORS ] && { echo "regress skipped: vectors cover the diff"; echo "gate ok in $(($(date +%s) - t0))s"; exit 0; }
    # shellcheck disable=SC2086
    [ "$sel" = ALL ] || { set -- $sel; stamp=; }
  fi
  # every outcome cached for this binary (an accept/pin/doc re-gate): no replay, so no gate lock
  "$bin" regress run --cached-only -j "${REGRESS_J:-7}" "$@" >"$log/regress.txt" 2>&1
  rc=$?
  [ $rc = 3 ] && { tools/locked.sh gate "$bin" regress run -j "${REGRESS_J:-7}" "$@" >"$log/regress.txt" 2>&1; rc=$?; }
  grep -E '^(FAIL|ERROR|MISSING)' "$log/regress.txt" | cut -c1-240
  echo "regress $([ $rc = 0 ] && echo ok || echo FAIL) $rc $(($(date +%s) - t))s: $(tail -n 1 "$log/regress.txt")"
  [ $rc = 0 ] || { echo "gate FAIL after $(($(date +%s) - t0))s"; exit 1; }
fi
echo "gate ok in $(($(date +%s) - t0))s"
[ -n "$stamp" ] && echo "$(date -Is) $log" >"$stamp"
exit 0
