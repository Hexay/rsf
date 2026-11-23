#!/usr/bin/env bash
# Build-slot gate test (tools/rustc-wrap.sh): 3 cargo builds of a crate named rsf-server (rustc slowed
# 15 s) against private copies of locked.sh + rustc-wrap.sh, ps-sampled (want gated max 2, control 3),
# then the same-tree deadlock case on 0098dfd88's locked.sh (want DEADLOCK) and this tree's (completes).
# usage: tools/slot-test.sh <scratch dir>   (~4 min; no real slots or builds touched)
set -u
wt=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$1" || exit 2
d=$(cd "$1" && pwd)
t=$d/t
rm -rf "$t" "$d"/w? && mkdir -p "$t/tools" "$t/out"
cp "$wt/tools/locked.sh" "$wt/tools/rustc-wrap.sh" "$t/tools/"
cat >"$t/slow-rustc" <<'EOF'
#!/bin/bash
case " $* " in *" --crate-name rsf_server "*) echo "start $(date +%s.%N) $PWD" >>"$SLOT_LOG"; sleep 15; echo "end $(date +%s.%N) $PWD" >>"$SLOT_LOG" ;; esac
exec rustc "$@"
EOF
chmod +x "$t/slow-rustc"
for i in 1 2 3; do
  mkdir -p "$d/w$i/src" "$d/w$i/.cargo"
  printf '[package]\nname = "rsf-server"\nversion = "0.1.0"\nedition = "2021"\n[workspace]\n' >"$d/w$i/Cargo.toml"
  echo 'pub fn f() {}' >"$d/w$i/src/lib.rs"
  printf '[build]\nrustc-wrapper = "%s"\n' "$t/tools/rustc-wrap.sh" >"$d/w$i/.cargo/config.toml"
done
export RUSTC=$t/slow-rustc REMOTE_SLOTS=0 BUILD_SLOTS=2 LOCK_REPORT_S=3600
unset RSF_RUSTC_SLOT LOCK_PRIO
scenario() {
  local name=$1 gate=$2 i pids=() max=0 n
  export SLOT_LOG=$d/$name.times
  : >"$SLOT_LOG"
  for i in 1 2 3; do touch "$d/w$i/src/lib.rs"; done
  for i in 1 2 3; do
    (
      cd "$d/w$i" || exit
      [ "$gate" = off ] && export RSF_RUSTC_SLOT=remote
      # w1 starts inside a slot holder: its rustc must re-enter, not take a second slot
      if [ "$i" = 1 ] && [ "$gate" = on ]; then "$t/tools/locked.sh" build cargo build -q --offline
      else cargo build -q --offline; fi
    ) >"$d/$name.w$i.log" 2>&1 &
    pids+=($!)
  done
  while [ -n "$(jobs -rp)" ] || pgrep -x slow-rustc >/dev/null; do
    n=$(pgrep -c -x slow-rustc)
    echo "$(date +%s.%N) $n" >>"$d/$name.ps"
    [ "$n" -gt "$max" ] && max=$n
    sleep 0.5
  done
  wait "${pids[@]}"
  echo "$name: max $max rsf_server rustc at once (ps, $(wc -l <"$d/$name.ps") samples); starts $(grep -c ^start "$SLOT_LOG"), builds rc $(cat "$d/$name".w?.log | grep -c . ) err lines"
}
# Both slots busy; a bare cargo in w1 holds w1's build-dir lock and its rsf_server rustc queues; then two
# LOCK_PRIO cargos in w1 take both slots and block on that build-dir lock. <locked.sh> under test.
deadlock() {
  local name=$1 p pids=() t0 n c
  cp "$2" "$t/tools/locked.sh"
  pgrep -x slow-rustc >/dev/null && { echo "$name: stale rustc from an earlier scenario"; return 1; }
  export SLOT_LOG=$d/$name.times
  : >"$SLOT_LOG"
  touch "$d/w1/src/lib.rs"
  for i in 1 2; do (cd "$d/w3" && "$t/tools/locked.sh" build sleep 6) & done
  sleep 1
  (cd "$d/w1" && cargo build -q --offline) >"$d/$name.bare.log" 2>&1 &
  pids+=($!)
  sleep 3
  for i in 1 2; do (cd "$d/w1" && LOCK_PRIO=1 "$t/tools/locked.sh" build cargo build --offline) >"$d/$name.l$i.log" 2>&1 & pids+=($!); done
  t0=$(date +%s)
  while [ -n "$(jobs -rp)" ] && [ $(($(date +%s) - t0)) -lt 90 ]; do
    echo "$(date +%s) slots held: $(for l in "$t"/out/.build*.lock; do awk -v i="$(stat -L -c %i "$l")" '$2 != "->" && $6 ~ (":" i "$")' /proc/locks; done | wc -l), rsf_server rustc: $(pgrep -c -x slow-rustc)" >>"$d/$name.ps"
    sleep 1
  done
  if [ -n "$(jobs -rp)" ]; then
    echo "$name: DEADLOCK, still waiting after 90 s ($(grep -l 'Blocking waiting for file lock' "$d/$name".l?.log | wc -l) locked cargos blocked on the build dir)"
    # repeat: a cargo that survives one pass spawns new rustc once the bare cargo's build-dir lock drops
    for _ in $(seq 40); do
      n=0
      for p in /proc/[0-9]*; do c=$(readlink "$p/cwd" 2>/dev/null); case $c in "$d"/w*) kill -9 "${p#/proc/}" 2>/dev/null; n=1 ;; esac; done
      [ $n = 0 ] && break
      sleep 0.5
    done
    wait
  else
    wait "${pids[@]}"
    echo "$name: completed in $(($(date +%s) - t0)) s; bare rc in log: $(grep -c . "$d/$name.bare.log") err lines; locked cargos blocked on the build dir first: $(grep -l 'Blocking waiting for file lock' "$d/$name".l?.log | wc -l)"
  fi
  grep -E 'slots held: 2' "$d/$name.ps" | head -n 1
}
rm -f "$d"/*.ps
scenario gated on
scenario control off
awk '$1=="build"' "$t/out/.locks.log" | cut -c1-140
git -C "$wt" show 0098dfd88:tools/locked.sh >"$d/locked-old.sh"
deadlock deadlock-old "$d/locked-old.sh"
deadlock deadlock-new "$wt/tools/locked.sh"
