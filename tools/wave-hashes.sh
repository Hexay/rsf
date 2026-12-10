#!/usr/bin/env bash
# Byte ratchet of merge waves (docs/net/replay/MERGING.md § Byte ratchet): per-entry output digests of a
# wave's regress run dirs, diffed against an earlier master's.
# usage: tools/wave-hashes.sh store <dir> <regress-log>…   <dir>/<entry>.sums per entry with a run dir (a later log wins);
#                                                          `gone <entry>` and exit 1 per verdict whose run dir is missing
#        tools/wave-hashes.sh diff <old dir> <new dir>     `changed <entry>: <files>` per entry; exit 1 if any changed
#        tools/wave-hashes.sh prev <sha>                    out/wave-hashes/<s>, s = the nearest first-parent ancestor-or-self having one
#        tools/wave-hashes.sh sums <run dir>                one run dir's `<file> <sha256>` lines
# Hashed: a run dir's *.jsonl/*.sav/*.json except UNHASHED: report.json (paths, timings), coverage.json (hit lists move
# with new tags, not bytes), probe.fns.json (the configured and instrumented fn lists: a probes.toml or #[port] change
# moves it in every entry; wave 20261204-102212 held two branches for it); det-spawns "site" loses its line numbers
# (any edit above moves them) and "callers" goes (inlining-dependent fn names: a proc-macro change moved them, 08e2d46ee). randlog: `randlog.jsonl@` hashes it without "at" (a fn moving file moved 261 entries'
# bytes in 7 days: queue ab2, ab27), so draw order, values, site and gen still count; `randlog.jsonl` (line-stripped)
# is compared only against sums from before `@` existed. diff: a `<file>@` key both sides have replaces `<file>`.
set -uo pipefail
root=out/wave-hashes
UNHASHED='report.json coverage.json probe.fns.json'

sums() {
  local f
  for f in $(cd "$1" && ls | grep -E '\.(jsonl|sav|json)$' | grep -vxF -f <(tr ' ' '\n' <<<"$UNHASHED")); do
    case $f in
      randlog.jsonl)
        echo "$f $(sed -E 's/("at":"[^":]*):[0-9]+"/\1"/g' "$1/$f" | sha256sum | cut -c1-64)"
        echo "$f@ $(sed -E 's/"at":"[^"]*",?//g' "$1/$f" | sha256sum | cut -c1-64)" ;;
      det-spawns.jsonl) echo "$f $(sed -E 's/("site":"[^":]*):[0-9]+"/\1"/g; s/"callers":"[^"]*",?//g' "$1/$f" | sha256sum | cut -c1-64)" ;;
      *) echo "$f $(sha256sum <"$1/$f" | cut -c1-64)" ;;
    esac
  done
}

# `<entry> <run dir>` per verdict line naming a run dir, the last log's line winning; a cached verdict has none
run_dirs() {
  awk '$1 ~ /^(PASS|FAIL|WARN)$/ && $NF ~ /^out\/regress\/[^\/]+\/last-/ { split($NF, p, "/"); d[p[3]] = $NF }
       END { for (e in d) print e, d[e] }' "$@" | sort
}

case ${1:-} in
  sums) sums "$2" ;;
  one) sums "$3" >"$2.tmp" && mv "$2.tmp" "$2" ;;
  store)
    dir=$2; shift 2
    mkdir -p "$dir" || exit 2
    run_dirs "$@" | while read -r e d; do [ -d "$d" ] && echo "$dir/$e.sums $d"; done |
      xargs -r -P "${HASH_J:-4}" -n 2 "$0" one
    # a verdict whose run dir is gone (a prune, lease or rmguard bug) would drop out of the diff unseen
    gone=$(run_dirs "$@" | while read -r e d; do [ -d "$d" ] || echo "gone $e"; done)
    [ -z "$gone" ] || { echo "$gone"; exit 1; }
    ;;
  diff)
    old=$2 new=$3 n=0 c=0
    for f in "$new"/*.sums; do
      [ -e "$f" ] || continue
      e=${f##*/}; e=${e%.sums}; n=$((n + 1))
      [ -f "$old/$e.sums" ] || { echo "new $e"; continue; }
      # stored sums from before a file joined UNHASHED still list it
      files=$(awk -v u="$UNHASHED" 'BEGIN { split(u, l, " "); for (i in l) skip[l[i]] = 1 } $1 in skip { next }
                   NR == FNR { a[$1] = $2; next } { b[$1] = $2 }
                   END { for (k in b) if (!((k "@") in a && (k "@") in b) && !(k ~ /@$/ && !(k in a)))
                           if (a[k] != b[k]) print k (a[k] == "" ? "(added)" : "")
                         for (k in a) if (!(k in b) && !(k ~ /@$/)) print k "(removed)" }' "$old/$e.sums" "$f" | sort | tr '\n' ' ')
      [ -n "$files" ] && { echo "changed $e: ${files% }"; c=$((c + 1)); }
    done
    echo "bytes: $c of $n entries changed"
    [ $c = 0 ]
    ;;
  prev)
    s=$(git rev-parse "$2^{commit}") || exit 2
    for _ in $(seq 0 50); do
      [ -d "$root/$s" ] && { echo "$root/$s"; exit 0; }
      s=$(git rev-parse -q --verify "$s^") || exit 1
    done
    exit 1
    ;;
  *) sed -n '4,7p' "$0" >&2; exit 2 ;;
esac
