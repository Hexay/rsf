#!/usr/bin/env bash
# Prune the shared cargo build-dir cache (CARGO_BUILD_BUILD_DIR's {workspace-path-hash} dirs; nothing else prunes it
# since the GC timer went off, 2026-12-11).
# usage: tools/cache-prune.sh [--dry-run|--apply] [--min-free <GB>] [-v]
#   1) orphans: dirs no existing workspace maps to, untouched 24 h (a workspace outside CACHE_PRUNE_WORK may be live)
#   2) dirs of worktrees whose HEAD is in origin/master or whose branch isn't on origin, untouched 24 h
#   3) only while the disk has under --min-free (80) GB free: the oldest of the rest untouched 6 h, until it has
# Owner = `cargo metadata`'s build_directory for every [workspace] Cargo.toml under CACHE_PRUNE_WORK (the hash isn't
# reversible; dep-info paths are relative). Never a slot's (rf-slot-*) or a main checkout's dir, nor one any of our
# processes holds open or sits in. Dry run by default; prints freed and remaining GB.
set -uo pipefail
mode=dry minfree=80 v=
cache=${CACHE_PRUNE_ROOT:-/srv/agents/cache/cargo}
work=${CACHE_PRUNE_WORK:-/srv/agents/work}
while [ $# -gt 0 ]; do
  case $1 in
    --dry-run) mode=dry ;;
    --apply) mode=apply ;;
    --min-free) minfree=$2; shift ;;
    -v) v=1 ;;
    *) sed -n 4p "$0" >&2; exit 2 ;;
  esac
  shift
done
[ -d "$cache" ] || { echo "cache-prune: no $cache" >&2; exit 2; }
tmp=$(mktemp -d) && trap 'rm -rf "$tmp"' EXIT
# `<build dir> <worktree>` per existing workspace (worktree = its first dir under $work)
find "$work" -maxdepth 6 \( -name target -o -name out -o -name .git -o -name node_modules \) -prune -o -name Cargo.toml -print 2>/dev/null |
  xargs -r grep -l '^\[workspace\]' 2>/dev/null |
  xargs -r -P 4 -I{} sh -c 'b=$(cargo metadata -q --offline --format-version 1 --no-deps --manifest-path "$1" 2>/dev/null |
    grep -o "\"build_directory\":\"[^\"]*\"" | cut -d\" -f4); [ -n "$b" ] && echo "$(realpath -m "$b") $1"' _ {} |
  awk -v w="$work/" '{ r = substr($2, length(w) + 1); sub(/\/.*/, "", r); print $1, w r }' | sort -u >"$tmp/owned"
# `<worktree> slot|main|landed|gone|active`
for wt in $(awk '{ print $2 }' "$tmp/owned" | sort -u); do
  s=active
  if [[ ${wt##*/} == rf-slot-* ]]; then s=slot
  elif ! git -C "$wt" rev-parse -q --verify HEAD >/dev/null 2>&1; then s=active
  elif [ "$(git -C "$wt" rev-parse --path-format=absolute --git-common-dir 2>/dev/null)" = "$wt/.git" ]; then s=main
  elif git -C "$wt" merge-base --is-ancestor HEAD refs/remotes/origin/master 2>/dev/null; then s=landed
  else
    b=$(git -C "$wt" branch --show-current 2>/dev/null)
    [ -n "$b" ] && ! git -C "$wt" rev-parse -q --verify "refs/remotes/origin/$b" >/dev/null && s=gone
  fi
  echo "$wt $s"
done >"$tmp/wt"
# cache dirs our processes hold (fd or cwd)
find /proc/[0-9]*/fd /proc/[0-9]*/cwd -maxdepth 1 -user "$(id -u)" -printf '%l\n' 2>/dev/null |
  awk -v c="$cache/" 'index($0, c) == 1 { split(substr($0, length(c) + 1), p, "/"); print c p[1] "/" p[2] }' | sort -u >"$tmp/held"
now=$(date +%s)
for d in "$cache"/??/*/; do
  d=${d%/}
  [ -d "$d" ] || continue
  echo "$(du -sm "$d" 2>/dev/null | cut -f1) $(find "$d" -maxdepth 2 -type d -printf '%T@\n' 2>/dev/null | sort -n | tail -n 1 | cut -d. -f1) $d"
done >"$tmp/dirs"
total=$(awk '{ s += $1 } END { print s + 0 }' "$tmp/dirs")
avail=${CACHE_PRUNE_AVAIL_MB:-$(df -m --output=avail "$cache" | tail -n 1 | tr -d ' ')}
# plan: `<pass> <MB> <age h> <dir> <owner|-> <status|->`
awk -v now="$now" -v avail="$avail" -v minfree="$((minfree * 1024))" '
  FILENAME == ARGV[1] { own[$1] = $2; next }
  FILENAME == ARGV[2] { st[$1] = $2; next }
  FILENAME == ARGV[3] { held[$1] = 1; next }
  { mb = $1; age = (now - $2) / 3600; d = $3
    if (held[d]) next
    o = (d in own) ? own[d] : "-"; s = (d in own) ? st[o] : "-"
    if (s == "slot" || s == "main") next
    if (o == "-" && age >= 24) { printf "1 %d %d %s - -\n", mb, age, d; freed += mb; next }
    if ((s == "landed" || s == "gone") && age >= 24) { printf "2 %d %d %s %s %s\n", mb, age, d, o, s; freed += mb; next }
    if (age >= 6) { c[++n] = sprintf("%d %d %s %s %s", mb, age, d, o, s); t[n] = $2 } }
  END {
    for (i = 1; i <= n; i++) for (j = i + 1; j <= n; j++) if (t[j] < t[i]) { x = t[i]; t[i] = t[j]; t[j] = x; y = c[i]; c[i] = c[j]; c[j] = y }
    for (i = 1; i <= n && avail + freed < minfree; i++) { split(c[i], f, " "); print "3 " c[i]; freed += f[1] }
  }' "$tmp/owned" "$tmp/wt" "$tmp/held" "$tmp/dirs" >"$tmp/plan"
gb() { awk -v m="$1" 'BEGIN { printf "%.0f", m / 1024 }'; }
for p in 1 2 3; do
  read -r n mb < <(awk -v p=$p '$1 == p { n++; s += $2 } END { print n + 0, s + 0 }' "$tmp/plan")
  echo "pass $p: $n dirs, $(gb "$mb") GB"
done
[ -n "$v" ] && awk '{ printf "  pass %s %6.1f GB %5d h %s %s %s\n", $1, $2 / 1024, $3, $4, $5, $6 }' "$tmp/plan"
freed=$(awk '{ s += $2 } END { print s + 0 }' "$tmp/plan")
echo "cache-prune ($mode): $(wc -l <"$tmp/dirs") dirs, $(gb "$total") GB, $(gb "$avail") GB free (min $minfree); $(wc -l <"$tmp/owned") workspaces map to them; $(wc -l <"$tmp/held") held"
if [ $mode = apply ]; then
  while read -r _ _ _ d _; do rm -rf "$d"; done <"$tmp/plan"
  echo "freed $(gb "$freed") GB; remaining $(gb "$(du -sm "$cache" | cut -f1)") GB"
else
  echo "would free $(gb "$freed") GB; remaining $(gb $((total - freed))) GB (dry run; --apply deletes)"
fi
