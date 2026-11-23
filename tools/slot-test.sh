#!/usr/bin/env bash
# Build-slot gate test (tools/rustc-wrap.sh, tools/locked.sh) on private copies of both, no real slots
# or builds touched. Toy crates rsf-server (w1-w3) and rsf-other (o1-o2), rustc slowed 15 s; peak
# concurrency comes from the slow rustc's own start/end stamps. Wants:
#   gated (w1 in a slot holder, w2+w3 bare) 1; held (two holders, the 2026-11-23 case) 1;
#   before (994b0daf5's gate, w2+w3 bare) 2; control (gate off) 3; other (rsf-other, two holders) 2;
#   deadlock-old (0098dfd88's locked.sh) DEADLOCK; deadlock-new completes.
# usage: tools/slot-test.sh <scratch dir>   (~5 min)
set -u
wt=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$1" || exit 2
d=$(cd "$1" && pwd)
t=$d/t
rm -rf "$t" "$d"/w? "$d"/o? && mkdir -p "$t/tools" "$t/out" "$d/old"
git -C "$wt" show 0098dfd88:tools/locked.sh >"$d/old/locked-0098.sh"
git -C "$wt" show 994b0daf5:tools/locked.sh >"$d/old/locked-994b.sh"
git -C "$wt" show 994b0daf5:tools/rustc-wrap.sh >"$d/old/rustc-wrap-994b.sh"
cat >"$t/slow-rustc" <<'EOF'
#!/bin/bash
case " $* " in *" --crate-name rsf_server "* | *" --crate-name rsf_other "*)
  echo "start $(date +%s.%N) $PWD" >>"$SLOT_LOG"; sleep 15; echo "end $(date +%s.%N) $PWD" >>"$SLOT_LOG" ;; esac
exec rustc "$@"
EOF
chmod +x "$t/slow-rustc"
tree() {
  mkdir -p "$d/$1/src" "$d/$1/.cargo"
  printf '[package]\nname = "%s"\nversion = "0.1.0"\nedition = "2021"\n[workspace]\n' "$2" >"$d/$1/Cargo.toml"
  echo 'pub fn f() {}' >"$d/$1/src/lib.rs"
  printf '[build]\nrustc-wrapper = "%s"\n' "$t/tools/rustc-wrap.sh" >"$d/$1/.cargo/config.toml"
}
for i in 1 2 3; do tree "w$i" rsf-server; done
for i in 1 2; do tree "o$i" rsf-other; done
export RUSTC=$t/slow-rustc REMOTE_SLOTS=0 BUILD_SLOTS=2 LOCK_REPORT_S=3600
unset RSF_RUSTC_SLOT LOCK_PRIO LOCK_SAME_TREE HEAVY_SLOTS
# tools under test: <locked.sh> <rustc-wrap.sh>
use() { cp "$1" "$t/tools/locked.sh" && cp "$2" "$t/tools/rustc-wrap.sh" && chmod +x "$t"/tools/*.sh; }
peak() { sort -k2,2n -k1,1 "$1" | awk '$1 == "start" {n++; if (n > m) m = n} $1 == "end" {n--} END {print m + 0}'; }
running() { echo $(($(grep -c ^start "$1") - $(grep -c ^end "$1"))); }
# scenario <name> on|off <tree>:L|B…   L = inside `locked.sh build`, B = bare cargo
scenario() {
  local name=$1 gate=$2 spec tr pids=()
  shift 2
  export SLOT_LOG=$d/$name.times
  : >"$SLOT_LOG"
  for spec in "$@"; do touch "$d/${spec%:*}/src/lib.rs"; done
  for spec in "$@"; do
    tr=${spec%:*}
    (
      cd "$d/$tr" || exit
      [ "$gate" = off ] && export RSF_RUSTC_SLOT=remote
      if [ "${spec#*:}" = L ]; then "$t/tools/locked.sh" build cargo build -q --offline
      else cargo build -q --offline; fi
    ) >"$d/$name.$tr.log" 2>&1 &
    pids+=($!)
  done
  wait "${pids[@]}"
  echo "$name: peak $(peak "$SLOT_LOG") slowed rustc at once; starts $(grep -c ^start "$SLOT_LOG")/$#, $(cat "$d/$name".*.log | grep -c .) log lines; heavy holds $(awk '$1 == "heavy"' "$t/out/.locks.log" 2>/dev/null | wc -l) so far"
}
# Both slots busy; a bare cargo in w1 holds w1's build-dir lock and its rsf_server rustc queues; then two
# LOCK_PRIO cargos in w1 take both slots and block on that build-dir lock.
deadlock() {
  local name=$1 p pids=() t0 n c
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
    echo "$(date +%s) slots held: $(for l in "$t"/out/.build*.lock; do awk -v i="$(stat -L -c %i "$l")" '$2 != "->" && $6 ~ (":" i "$")' /proc/locks; done | wc -l), rsf_server rustc: $(running "$SLOT_LOG")" >>"$d/$name.ps"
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
use "$wt/tools/locked.sh" "$wt/tools/rustc-wrap.sh"
scenario gated on w1:L w2:B w3:B
scenario held on w1:L w2:L
scenario other on o1:L o2:L
scenario control off w1:B w2:B w3:B
use "$d/old/locked-994b.sh" "$d/old/rustc-wrap-994b.sh"
scenario before on w2:B w3:B
use "$d/old/locked-0098.sh" "$wt/tools/rustc-wrap.sh"
deadlock deadlock-old
use "$wt/tools/locked.sh" "$wt/tools/rustc-wrap.sh"
deadlock deadlock-new
