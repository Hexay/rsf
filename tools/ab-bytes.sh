#!/usr/bin/env bash
# Byte-compare two replay binaries' regress run dirs per entry (docs/net/replay/REGRESS.md § Selective gate, perf-only changes).
# usage: [AB_J=7] [AB_CACHE=0] tools/ab-bytes.sh [--keep-runs] [--out DIR] [--trial-truth STAGED_DIR] <replay-A> <replay-B> <entry>…   (run inside a checkout; copy the binaries first)
#        tools/ab-bytes.sh --seed <replay> <regress-log>…   (in the checkout the logged runs ran in; no gate lock)
# Prints `same|DIFF <file>` per output and statediff --ab; exit 1 if any output differs. Not DIFFs, as in wave-hashes.sh:
# randlog "at" (file:line) and det-spawns "site" line numbers (a site moving to another fn is one) and coverage.json (its +/- fns are listed);
# probe.fns.json isn't compared.
# Output-digest cache (out/ab-cache, REGRESS.md § Perf-only changes): A's replay is skipped for an entry when this A
# binary already produced its outputs (same `regress key`): `cached` when B's hash the same, else DIFF with the
# per-file list and no statediff; `tools/ab-bytes.sh --explain DIR [entry…]` (≤12, small lane) replays both sides of
# those with statediff into DIR/explain-<stamp>. A key miss replays A.
# An entry whose cached A coverage reaches no fn A..B changes replays on neither side: `unreached` (tools/ab-covsel.sh;
# AB_COVSEL=0 opts out).
# Kept (DIR, default out/ab-runs/<stamp>-<pid>; tools/README.md § A/B run dirs): report.txt (this output),
# summary.txt (`<verdict> <entry>`), <entry>.diff and {a,b}/<entry>/ run dirs of DIFF/ERROR entries only; a `same`
# entry's run dirs are deleted at the end (~20 GB per full A/B otherwise). --keep-runs keeps every entry's.
# {a,b}.regress.txt keep each side's regress output; the report's `regress non-PASS` line names its FAIL/MISSING/ERROR
# entries (a FAIL on both sides with equal bytes is still `same`).
# --seed (merge-wave.sh, after its regress): store each logged run dir's digests as that binary's cached A outputs,
# keyed by `regress key` in the run's own cwd and env, so the first A/B or control on a new master skips A's replay.
# tools/ab-bytes.sh --base <replay-B> <entry>…: A = HEAD's merge base's wave archive, its outputs that wave's seed: no A build or replay
#   (refused unless the merge base is a seeded wave tip; A replays only misses the branch causes: its data/ or re-pins)
set -u
seed= preflight= judge_dir= explain= base=
while [ $# -gt 0 ]; do
  case $1 in
    --keep-runs) export AB_KEEP_RUNS=1; shift ;;
    --out) AB_OUT=$(realpath -m "$2") && export AB_OUT; shift 2 ;;
    --seed) seed=$(realpath "$2") || exit 2; shift 2 ;;
    --trial-truth) AB_TRIAL_TRUTH=$(realpath "$2") && export AB_TRIAL_TRUTH || exit 2; shift 2 ;;
    # tools/locked.sh runs this before queueing a wrapped ab-bytes: the binary refusals below, nothing else
    --preflight) preflight=1; shift ;;
    # internal: the queueing process judges a split run's replays after the hold (see "Split hold" below)
    --judge) judge_dir=$2; shift 2 ;;
    --explain) explain=$(realpath -m "$2"); shift 2 ;;
    --base) base=1; shift ;;
    *) break ;;
  esac
done
cache=out/ab-cache
# randlog without "at" (file:line; site, order and values still compared): see tools/wave-hashes.sh header
at_file() { sed -E 's/"at":"[^"]*",?//g' "$1"; }
# src_rev <replay>: the commit its source is read at for fn_sites (- = this checkout's worktree: a dirty build)
src_rev() {
  local i
  i=$("$1" --build-info 2>/dev/null) || return 1
  if grep -q '"dirty":false' <<<"$i"; then grep -o '"commit":"[0-9a-f]*"' <<<"$i" | cut -d'"' -f4; else echo -; fi
}
# fn_sites <det-spawns.jsonl> <rev|->: each "site" file:line as file::fn at that source (porttags fn-at), so a
# line shift compares equal and a move to another fn doesn't
fn_sites() {
  local map
  map=$(fn_map "$2" "$1") || return 1
  fn_apply <(echo "$map") "$1"
}
# fn_map <rev|-> <det-spawns.jsonl>…: `file:line file::fn` per site in any of them, one porttags fn-at call
fn_map() {
  local pt rev=$1; shift
  pt=${PORTTAGS:-$(tools/porttags-build.sh 2>/dev/null)} || return 1
  cat "$@" 2>/dev/null | grep -o '"site":"[^"]*"' | cut -d'"' -f4 | sort -u | "$pt" fn-at $([ "$rev" = - ] || echo --rev "$rev")
}
# fn_apply <map> <det-spawns.jsonl>: its sites rewritten through a fn_map, "callers" dropped (see tools/wave-hashes.sh)
fn_apply() {
  awk 'NR == FNR { m[$1] = $2; next }
       { gsub(/"callers":"[^"]*",?/, "") }
       match($0, /"site":"[^"]*"/) { s = substr($0, RSTART + 8, RLENGTH - 9); if (s in m) s = m[s]
         $0 = substr($0, 1, RSTART + 7) s substr($0, RSTART + RLENGTH - 1) }
       { print }' "$1" "$2"
}
# site_map <out file> <rev> <run dir>…: fn_map over their det-spawns into <out file> (empty when unknown)
site_map() {
  local out=$1 rev=$2 d fs=(); shift 2
  for d in "$@"; do [ -f "$d/det-spawns.jsonl" ] && fs+=("$d/det-spawns.jsonl"); done
  : >"$out"
  [ -n "$rev" ] && [ ${#fs[@]} -gt 0 ] && fn_map "$rev" "${fs[@]}" >"$out" 2>/dev/null || : >"$out"
}
# cov_delta <A coverage.json> <B coverage.json>: `+N -M fns` between the hit lists
cov_delta() {
  local x y
  x=$(jq -r '.hits[]?' "$1" | sort -u) y=$(jq -r '.hits[]?' "$2" | sort -u)
  echo "+$(comm -13 <(echo "$x") <(echo "$y") | grep -c .) -$(comm -23 <(echo "$x") <(echo "$y") | grep -c .) fns"
}
# same_fns <A det-spawns> <B det-spawns>: equal under fn_sites (false when either side's source is unknown)
same_fns() {
  local x y
  [ -n "$rev_a" ] && [ -n "$rev_b" ] && x=$(fn_sites "$1" "$rev_a") && y=$(fn_sites "$2" "$rev_b") && [ "$x" = "$y" ]
}
# probe.fns.json: configured/instrumented fn lists, not replay output (UNHASHED in tools/wave-hashes.sh)
outputs() { (cd "$1" && ls) | grep -E '\.(jsonl|sav|json)$' | grep -vxE 'report\.json|probe\.fns\.json'; }
# `<file> <sha256>` per compared output of run dir $1, then randlog's without "at" as `randlog.jsonl@`
# and, given a site_map $2, det-spawns' with sites as fns as `det-spawns.jsonl@`: the judge's own equivalences
sums() {
  local f
  for f in $(outputs "$1"); do echo "$f $(sha256sum <"$1/$f" | cut -c1-64)"; done
  if [ -f "$1/randlog.jsonl" ]; then echo "randlog.jsonl@ $(at_file "$1/randlog.jsonl" | sha256sum | cut -c1-64)"; fi
  if [ -s "${2:-}" ] && [ -f "$1/det-spawns.jsonl" ]; then echo "det-spawns.jsonl@ $(fn_apply "$2" "$1/det-spawns.jsonl" | sha256sum | cut -c1-64)"; fi
}
# store <entry> <key> <run dir> [site map]: newest 200 per entry; 12 lasted ~2 h, evicting merge bases' wave seeds (research/speed/gate-throughput.md)
store() {
  [ -n "$2" ] && [ -n "$3" ] || return 0
  local dir=$cache/$1
  mkdir -p "$dir" && sums "$3" "${4:-}" >"$dir/.$2.$$" && mv "$dir/.$2.$$" "$dir/$2.sums"
  # the hit list itself, by content (keys share most), for tools/ab-covsel.sh
  local h
  h=$(awk '$1 == "coverage.json" { print $2 }' "$dir/$2.sums")
  [ -z "$h" ] || [ -s "$dir/$h.cov.gz" ] || { gzip -c "$3/coverage.json" >"$dir/.$h.$$" && mv "$dir/.$h.$$" "$dir/$h.cov.gz"; }
  ls -t "${dir:?}"/*.sums | tail -n +201 | xargs -r tools/rm-out.sh
  ls "$dir"/*.cov.gz 2>/dev/null | grep -vF -f <(awk '$1 == "coverage.json" { print $2 }' "$dir"/*.sums) | xargs -r tools/rm-out.sh
}
# timeouts: `<entry> <s>` per entry with ≥5 `[Ns]` in the last 30 waves' regress logs: max(120, 5 × p95), which
# regress caps at its global 600 s (run.rs limit_in); others keep the 600 s. 20 local timeouts held 600 s slots on 2026-12-08 (research/speed/gate-sinks.md)
timeouts() {
  ls -d out/merge-wave/*/ 2>/dev/null | sort | tail -n 30 | while read -r w; do
    [ -f "$w/regress.txt" ] && awk '$1 ~ /^(PASS|FAIL|WARN)$/ { for (i = 3; i <= NF; i++) if ($i ~ /^\[[0-9.]+s\]$/) print $2, substr($i, 2, length($i) - 3) }' "$w/regress.txt"
  done | LC_ALL=C sort -k1,1 -k2,2g | awk '
    function out() { if (n >= 5) { i = int(0.95 * n + 0.999999); t = int(5 * v[i] + 0.999999); print e, (t > 120 ? t : 120) } }
    $1 != e { if (e != "") out(); e = $1; n = 0 }
    { v[++n] = $2 }
    END { if (e != "") out() }'
}
# keys <array> <binary> <entry>…: none from a binary older than `regress key` (no caching then); AB_KEYS=<dir>
# holds the requester's, as <dir>/<array> (tools/remote-gate.sh: a remote run caches under the requester's inputs)
keys() {
  local -n into=$1
  local e k
  # Gotcha: RSF_LTO (build-time only, crates/rsf-server/build.rs) is in a waves' env and in the key's RSF_* part:
  # every wave seed missed every agent's A (2026-12-03); the binary's bytes already carry its LTO
  while read -r e k; do into[$e]=$k; done < <(if [ -n "${AB_KEYS:-}" ]; then cat "$AB_KEYS/$1"; else (cd "${rt:-.}" && env -u RSF_LTO "$2" regress key "${@:3}") 2>/dev/null; fi)
}
# a_missed <replay> <entry>…: the entries with no cached outputs under that binary's key
a_missed() {
  local -A ak=()
  local e
  keys ak "$1" "${@:2}"
  for e in "${@:2}"; do [ -s "$cache/$e/${ak[$e]:-none}.sums" ] || echo "$e"; done
}
a_misses() { a_missed "$@" | wc -l; }
# key_data <commit>: data/ paths this checkout changes vs <commit> that every key hashes (regress/cache.rs inputs)
key_data() {
  local u=data/replay-unread.txt
  [ -f "$u" ] || u=/dev/null
  { git diff --name-only "$1" -- data; git ls-files -o --exclude-standard -- data; } | sort -u |
    awk -v u="$u" 'BEGIN { while ((getline l <u) > 0) if (l !~ /^#/ && l ~ /[^ ]/) { gsub(/ /, "", l); p[++n] = l } }
      /^data\/regress\// || /^data\/regress-framed\// || $0 == "data/replay-sendcount-known.toml" { next }
      { for (i = 1; i <= n; i++) if (index($0, p[i]) == 1) next; print }'
}
# stale_cause <seed file>: why a seed misses that no branch input explains (bakes since the seed, else this env)
stale_cause() {
  local b
  b=$(find out/truth/ out/physics/ out/building/ out/combat/ out/climate/ out/occlusion/ out/ledger/ out/nav/ -type f -newer "$1" \
    ! -name '*.lock' ! -name '*-shm' -print 2>/dev/null | head -n 1)
  if [ -n "$b" ]; then echo "bakes changed after the seed (e.g. $b)"; return; fi
  b=$(env | grep -o '^RSF_[A-Za-z0-9_]*' | grep -vx RSF_LTO | sort | tr '\n' ' ')
  echo "no bake or branch input changed; ${b:+this env sets ${b% } (keys hash RSF_* vars), else }the binary or its det child differs from the seed's"
}
# seeded_master: the newest wave head whose regress seeded out/ab-cache (merge-wave.sh `--seed`)
seeded_master() {
  local w
  for w in $(ls -d out/merge-wave/*/ 2>/dev/null | sort -r); do
    [ -s "$w/head" ] && grep -q '^ab-bytes --seed: [1-9]' "$w/ab-seed.txt" 2>/dev/null && { head -n 1 "$w/head"; return; }
  done
}
# seeded_note <sha> <entry>…: a warning when that master's archive misses too (the bakes changed since its wave)
seeded_note() {
  local r=out/bin/$1/replay n
  [ -x "$r" ] || return 0
  n=$(a_misses "$r" "${@:2}")
  [ $((n * 2)) -ge $(($# - 1)) ] || return 0
  local w
  w=$(ls -d out/merge-wave/*/ 2>/dev/null | sort | tail -n 1)
  if [ -n "$w" ] && [ ! -e "$w/ab-seed.txt" ] && [ $(($(date +%s) - $(stat -c %Y "$w"))) -lt 7200 ]; then
    printf ' (its archive misses %s too: wave %s is running and changed the bakes; its seed hits once it pushes, so merge that head then)' "$n" "$(basename "$w")"
  else
    printf ' (its archive misses %s too: bakes changed since that wave, e.g. a truth install)' "$n"
  fi
}
if [ -n "$seed" ]; then
  [ -n "$preflight" ] && exit 0
  [ -x "$seed" ] && [ $# -ge 1 ] || { sed -n '4p' "$0" >&2; exit 2; }
  declare -A sdir skey
  # `<verdict> <entry> … <run dir>` lines, the last log's winning (tools/wave-hashes.sh run_dirs)
  while read -r e d; do sdir[$e]=$d; done < <(awk '$1 ~ /^(PASS|FAIL|WARN)$/ && $NF ~ /^out\/regress\/[^\/]+\/last-/ { split($NF, p, "/"); d[p[3]] = $NF }
    END { for (e in d) print e, d[e] }' "$@")
  [ ${#sdir[@]} -gt 0 ] && keys skey "$seed" "${!sdir[@]}"
  smap=$(mktemp)
  trap 'rm -f "$smap"' EXIT
  site_map "$smap" "$(src_rev "$seed")" "${sdir[@]}"
  n=0
  for e in "${!sdir[@]}"; do
    [ -d "${sdir[$e]}" ] && [ -n "${skey[$e]:-}" ] && store "$e" "${skey[$e]}" "${sdir[$e]}" "$smap" && n=$((n + 1))
  done
  echo "ab-bytes --seed: $n of ${#sdir[@]} run dirs stored in $cache for $seed"
  exit 0
fi
# --explain: both sides of DIFF-from-sums entries (default: all of them in DIR) replayed with statediff, small lane only
if [ -n "$explain" ]; then
  [ -s "$explain/binaries.txt" ] || { echo "ab-bytes --explain: no $explain/binaries.txt (not an A/B dir, or one from before --explain)" >&2; exit 2; }
  mapfile -t ab <"$explain/binaries.txt"
  if [ $# = 0 ]; then
    mapfile -t sel < <(grep -l 'A from cached sums' "$explain"/*.diff 2>/dev/null | sed 's#.*/##; s#\.diff$##')
    set -- "${sel[@]}"
  fi
  [ $# -gt 0 ] || { echo "ab-bytes --explain: no DIFF from cached sums in $explain"; exit 0; }
  [ $# -le 12 ] || { echo "ab-bytes --explain: at most 12 entries (the small lane), got $#: name them" >&2; exit 2; }
  for x in "${ab[@]}"; do
    [ -x "$x" ] || { echo "ab-bytes --explain: $x is gone (out/bin pruned); take it again from tools/replay-at.sh <its commit>" >&2; exit 2; }
  done
  AB_CACHE=0 AB_OUT=$explain/explain-$(date +%Y%m%d-%H%M%S) exec "$(realpath "$0")" "${ab[0]}" "${ab[1]}" "$@"
fi
if [ -n "$base" ]; then
  [ $# -ge 2 ] || { sed -n '21,22p' "$0" >&2; exit 2; }
  btop=$(git rev-parse --show-toplevel) || exit 2
  mb=$(git -C "$btop" merge-base HEAD origin/master) || exit 2
  # seeded <wave head file> <sha>: that wave seeded the cache and <sha>'s archive exists
  seeded() { grep -q '^ab-bytes --seed: [1-9]' "$(dirname "$1")/ab-seed.txt" 2>/dev/null && [ -x "$btop/out/bin/$2/replay" ]; }
  w=$(grep -lx "$mb" "$btop"/out/merge-wave/*/head 2>/dev/null | tail -n 1)
  if [ -z "$w" ] || ! seeded "$w" "$mb"; then
    # a non-wave commit on master since the last wave: its newest seeded ancestor serves when what's between
    # can't change a replay (no crates/, tools/replay or data/ path)
    w= h=
    for d in $(ls -d "$btop"/out/merge-wave/*/ 2>/dev/null | sort -r | head -n 60); do
      h=$(head -n 1 "$d/head" 2>/dev/null) && [ -n "$h" ] && seeded "$d/head" "$h" &&
        git -C "$btop" merge-base --is-ancestor "$h" "$mb" 2>/dev/null && { w=$d/head; break; }
    done
    if [ -z "$w" ]; then
      echo "ab-bytes --base: merge base ${mb:0:9} is not a seeded wave tip with an archive, nor descends from one; merge the newest, $(cd "$btop" && seeded_master | cut -c1-9) (\`git merge origin/master\`)" >&2
      exit 2
    fi
    touched=$(git -C "$btop" diff --name-only "$h" "$mb" -- crates tools/replay data | head -n 8 | paste -sd' ')
    if [ -n "$touched" ]; then
      echo "ab-bytes --base: merge base ${mb:0:9} is no seeded wave tip and differs from the newest below it, ${h:0:9} (wave $(basename "$(dirname "$w")")), in: $touched" >&2
      exit 2
    fi
    echo "ab-bytes --base: merge base ${mb:0:9} is no wave tip; A = ${h:0:9}, the newest seeded wave tip below it (nothing a replay reads between)"
    mb=$h
  fi
  a=$btop/out/bin/$mb/replay
  wn=$(basename "$(dirname "$w")")
  mapfile -t missed < <(cd "$btop" && a_missed "$a" "${@:2}")
  # misses the branch's own inputs cause hit no wave's seed: A is still the archive, replayed for them
  kd=$(cd "$btop" && key_data "$mb" | tr '\n' ' ')
  if [ ${#missed[@]} = 0 ]; then
    echo "ab-bytes --base: A = wave $wn's ${mb:0:9} (all $(($# - 1)) entries seeded)"
  elif [ -n "$kd" ]; then
    echo "ab-bytes --base: A = wave $wn's ${mb:0:9}, replayed for ${#missed[@]} of $(($# - 1)): this branch changes ${kd% } (every key hashes data/)"
  else
    repin=() stale=()
    for e in "${missed[@]}"; do
      if git -C "$btop" diff --quiet "$mb" -- "data/regress/$e.toml" && [ -z "$(git -C "$btop" ls-files -o -- "data/regress/$e.toml")" ]; then stale+=("$e"); else repin+=("$e"); fi
    done
    if [ ${#stale[@]} != 0 ]; then
      echo "ab-bytes --base: ${#stale[@]} of $(($# - 1)) entries miss wave $wn's seed (e.g. ${stale[0]}): $(cd "$btop" && stale_cause "$(dirname "$w")/ab-seed.txt"); merge a newer seeded master, or pass A explicitly" >&2
      exit 2
    fi
    echo "ab-bytes --base: A = wave $wn's ${mb:0:9}, replayed for ${#repin[@]} entries this branch re-pins: ${repin[*]}"
  fi
  set -- "$a" "$@"
fi
[ $# -ge 3 ] || { sed -n '3p' "$0" >&2; exit 2; }
for x in "$1" "$2"; do [ -x "$x" ] || { echo "ab-bytes: no replay binary at $x" >&2; exit 2; }; done
a=$(realpath "$1") b=$(realpath "$2") self=$(realpath "$0"); shift 2
# a private lto=off A never hits the wave's cache seed, which is keyed by the archived binary's bytes
if [ $# -gt 12 ] && "$a" --build-info 2>/dev/null | grep -q '"lto":"off"'; then
  echo "ab-bytes: A ($a) was built with lto=off; for a full A/B take A from \`tools/replay-at.sh <merge base>\` (the wave's archive: its outputs are cached)" >&2
  exit 2
fi
. "$(dirname "$self")/rm-out.sh"
top=$(git rev-parse --show-toplevel) || exit 2
cd "$top" || exit 2
# a full A/B's A built apart from its commit's archive (a thin build isn't byte-reproducible) misses every cache seed
ca=$("$a" --build-info 2>/dev/null | grep -v '"dirty":true' | sed -n 's/.*"commit":"\([0-9a-f]*\)".*/\1/p')
# a feature build's archive key (tools/replay-at.sh REPLAY_AT_FEATURES); build-info doesn't name features
feat=${REPLAY_AT_FEATURES:-}
ca_key=$ca${feat:++${feat//\//_}}
if [ $# -gt 12 ] && [ -n "$ca" ] && [ -x "out/bin/$ca_key/replay" ] && ! cmp -s "$a" "out/bin/$ca_key/replay"; then
  echo "ab-bytes: A ($a) is not the archive of its commit ${ca:0:9}; take A = $top/out/bin/$ca_key/replay (tools/replay-at.sh): its outputs are cached" >&2
  exit 2
fi
# no agent full A/Bs: the targeted set (tools/ab-needed.sh), the wave measures the rest; controls (A = B) are exempt.
# Any call, AB_HELD or not (a direct AB_HELD=1 skipped it); the remote gate host gets AB_FULL_OK (tools/remote-gate.sh)
if [ $# -ge "$(ls data/regress/*.toml | wc -l)" ] && ! cmp -s "$a" "$b" && [ "${AB_FULL_OK:-}" != 1 ]; then
  echo "ab-bytes: refused: no agent full A/Bs. A/B the set \`tools/ab-needed.sh --tripwire 10 \$(git merge-base origin/master HEAD) HEAD\` prints; the wave measures the rest (FIX-AGENT-BRIEF.md § Before pushing). AB_FULL_OK=1: main only" >&2
  exit 2
fi
# one gate hold for the whole compare, small class up to 12 entries (tools/locked.sh header)
if [ -z "${AB_HELD:-}" ]; then
  # inside someone's gate hold: its wait is over, so A/B would be pinned too late (locked.sh refuses a direct wrap)
  [ -z "${RSF_GATE_HELD:-}" ] || { echo "ab-bytes: run unwrapped, not inside a gate hold: it queues itself and pins A/B at queue time" >&2; exit 2; }
  # refused before queueing, not after hours for the gate (fix-car-sim's entry "6")
  bad=$(for e in "$@"; do [ -f "data/regress/$e.toml" ] || printf ' %s' "$e"; done)
  [ -z "$bad" ] || { echo "ab-bytes: no data/regress/<name>.toml for:$bad" >&2; exit 2; }
  # one full A/B per pushed HEAD
  if [ $# -ge "$(ls data/regress/*.toml | wc -l)" ] && ! cmp -s "$a" "$b"; then
    br=$(git symbolic-ref --short -q HEAD || echo detached) sha=$(git rev-parse HEAD)
    export AB_FULL_REC=out/ab-full/${br//\//_}@$sha
    if [ -s "$AB_FULL_REC" ]; then
      echo "ab-bytes: $br@${sha:0:9} already has a full A/B ($(cut -d' ' -f2- "$AB_FULL_REC")); one per push: commit, merge origin/master, or FULL_AGAIN=1" >&2
      [ "${FULL_AGAIN:-}" = 1 ] || exit 2
      [ -n "$preflight" ] || echo "full-again $(date +%s) $(basename "$top") $br $sha prev=$(cut -d' ' -f2- "$AB_FULL_REC")" >>out/.locks.log
    fi
    # an A built from another commit misses the wave's cached A outputs and isn't the proof's base (2 of 15 A-side
    # replays, 2026-12-04: research/speed/iteration-2026-12-04.md § A-side misses)
    mb=$(git merge-base HEAD origin/master 2>/dev/null) ins=$(tools/replay-at.sh --inputs 2>/dev/null)
    # shellcheck disable=SC2086
    if [ -z "$preflight" ] && [ -n "$ca" ] && [ -n "$mb" ] && [ -n "$ins" ] && ! git diff --quiet "$ca" "$mb" -- $ins 2>/dev/null; then
      echo "ab-bytes: warning: A is ${ca:0:9}'s binary, not the merge base's (${mb:0:9}); a proof's A is \`tools/replay-at.sh $mb\`" >&2
    fi
    # an A without cached outputs is replayed inside the gate (3064 s in three full A/Bs on 2026-12-08:
    # research/speed/gate-sinks.md); refused at half its entries or more
    if [ -z "$preflight" ] && [ "${AB_CACHE:-1}" != 0 ] && [ "${FULL_A_MISS:-}" != 1 ]; then
      nmiss=$(a_misses "$a" "$@")
      if [ $((nmiss * 2)) -ge $# ]; then
        sm=$(seeded_master)
        if [ -n "$sm" ]; then
          echo "ab-bytes: refused: A has no cached outputs for $nmiss of $# entries, so the gate would replay A too; merge the newest seeded master ${sm:0:9} (\`git merge $sm\`) and take A = \`tools/replay-at.sh \$(git merge-base HEAD origin/master)\`$(seeded_note "$sm" "$@"), or FULL_A_MISS=1 to run anyway" >&2
        else
          echo "ab-bytes: refused: A has no cached outputs for $nmiss of $# entries and no wave has seeded a master (out/merge-wave/*/ab-seed.txt); FULL_A_MISS=1 to run anyway" >&2
        fi
        exit 2
      fi
    fi
  fi
  [ -n "$preflight" ] && exit 0
  export AB_OUT=${AB_OUT:-$top/out/ab-runs/$(date +%Y%m%d-%H%M%S)-$$}
  mkdir -p "$AB_OUT" || exit 2
  # the unpinned binaries, for a later --explain (pins go with the compare)
  printf '%s\n' "$a" "$b" >"$AB_OUT/binaries.txt"
  # entries no changed fn reaches replay on neither side (tools/ab-covsel.sh): med and full A/Bs only, the select costs
  # ~25 s; not with --trial-truth, whose B truth differs
  if [ $# -gt 12 ] && [ "${AB_COVSEL:-1}" != 0 ] && [ -z "${AB_TRIAL_TRUTH:-}${AB_COVSEL_FILE:-}" ] && [ "${AB_CACHE:-1}" != 0 ]; then
    tools/ab-covsel.sh "$AB_OUT/covsel.txt" "$a" "$b" "$@" && export AB_COVSEL_FILE=$AB_OUT/covsel.txt
  fi
  # a full A/B splits across the local and the remote gate slot (tools/ab-shard.sh); its halves come back here
  # off by default until the rf-wallrt false pass (2026-12-08) is proven fixed on real runs: AB_SHARD=1 opts in
  if [ -n "${AB_FULL_REC:-}" ] && [ "${AB_SHARD:-0}" = 1 ] && [ "${GATE_REMOTE:-1}" != 0 ] && [ -z "${AB_TRIAL_TRUTH:-}${LOCK_PRIO:-}" ]; then
    exec tools/ab-shard.sh "$a" "$b" "$@"
  fi
  # pinned while queued: out/bin's pruner deleted a waiting A/B's A (fix-subsorder, 2026-12-03)
  pin=$AB_OUT/bin
  mkdir -p "$pin" || exit 2
  # det entries run <bin>-physx (tools/det-build.sh): built here for this checkout's own binary, before the queue
  det=$(for e in "$@"; do grep -qs '^\[replay\.det\]' "data/regress/$e.toml" && echo 1; done | head -n 1)
  for s in a b; do
    x=${!s}
    ln -f "$x" "$pin/$s" 2>/dev/null || cp --reflink=auto "$x" "$pin/$s" || exit 2
    [ -n "$det" ] || continue
    [ -x "$x-physx" ] || [ -e "$x-physx.failed" ] || [ "$(realpath "$x")" != "$(realpath "${CARGO_TARGET_DIR:-target}/sim/replay")" ] ||
      tools/det-build.sh "$top" "$x"
    if [ -x "$x-physx" ]; then
      ln -f "$x-physx" "$pin/$s-physx" 2>/dev/null || cp --reflink=auto "$x-physx" "$pin/$s-physx" || exit 2
    elif [ -e "$x-physx.failed" ]; then
      cp "$x-physx.failed" "$pin/$s-physx.failed" || exit 2
    else
      echo "ab-bytes: $s ($x) has no det child $x-physx; take it from tools/replay-at.sh or run tools/det-build.sh <checkout> $x" >&2
      exit 2
    fi
  done
  # and data/ (entry tomls, allow-lists, schema): a master merge while queued retired an entry (fix-queue ab8b).
  # The replay reads only data/ and out/ under its cwd (research/speed/gate-throughput.md § Unread data's strace).
  export AB_TREE=$AB_OUT/tree
  mkdir -p "$AB_TREE" && cp -a --reflink=auto data "$AB_TREE/" && ln -sfn "$(realpath out)" "$AB_TREE/out" || exit 2
  # Split hold: the held run replays and stores, saves its state and exits, freeing the gate; this process (its pid
  # leases the run dirs) then judges. Post-replay work held the gate 164-475 s per full A/B (research/speed/gate-sinks.md).
  # one det A/B on the box at a time: two at once (main slot + lane2) hit the 50 GB cap and timed out B (2026-12-11 02:30)
  hold=()
  [ -n "$det" ] && hold=(tools/locked.sh detab)
  AB_DET=$det LOCK_NO_LANE2=$det AB_HELD=1 AB_SPLIT=$$ LOCK_ENTRIES=$# "${hold[@]}" tools/locked.sh gate nice -n 10 "$self" "$pin/a" "$pin/b" "$@"
  rc=$?
  # judged here unless the run never split (remote, refused, failed early): then it has said everything itself
  split=
  if [ -s "$AB_OUT/.ab-state/state.sh" ]; then
    split=1
    if [ $rc = 0 ]; then
      AB_HELD=1 AB_JUDGE=1 "$self" "$pin/a" "$pin/b" "$@"
      rc=$?
    else
      rc=2
    fi
  fi
  # a verdict (0 same, 1 DIFF) always comes with the trailer line; anything else is no verdict and no record
  if [ $rc -le 1 ] && ! grep -q '^ab-bytes: trailer' "$AB_OUT/report.txt" 2>/dev/null; then rc=2; fi
  if [ $rc -gt 1 ]; then
    grep -q '^ab-bytes: FAILED' "$AB_OUT/report.txt" 2>/dev/null ||
      echo "ab-bytes: FAILED (rc $rc, no verdict line): no verdict, no trailer; kept in $AB_OUT" | tee -a "$AB_OUT/report.txt" >&2
    [ -n "${AB_FULL_REC:-}" ] && grep -qF " $AB_OUT" "$AB_FULL_REC" 2>/dev/null && rm_out "$AB_FULL_REC" >/dev/null
    rm_out "$AB_OUT/bin" "$AB_OUT/tree" "$AB_OUT/.ab-state" >/dev/null
    [ -n "$split" ] && exit 2
    exit $rc
  fi
  exit $rc
fi
[ -n "$preflight" ] && exit 0
cache=out/ab-cache
keep=${AB_OUT:-$top/out/ab-runs/$(date +%Y%m%d-%H%M%S)-$$}
mkdir -p "$keep" || exit 2
# the hold has begun: tools/ab-shard.sh moves only a half that hasn't
: >"$keep/.held"
# replays run in the queue-time snapshot (out/ links back to the shared one); none: this checkout
rt=${AB_TREE:-$top}
# the queue-time pins go with the compare (a remote one's too)
unpin() { rm_out "$keep/bin" "$keep/tree" >/dev/null; }
trap unpin EXIT
# full_rec: the record the one-per-HEAD check above reads
full_rec() { if [ -n "${AB_FULL_REC:-}" ]; then mkdir -p out/ab-full && echo "$(date +%s) $keep" >"$AB_FULL_REC"; fi; }
nall=$# short=
# queue-time covsel entries whose A key still matches: dropped here, `unreached` in the summary
unreached=()
[ -z "${AB_JUDGE:-}" ] && [ -s "${AB_COVSEL_FILE:-}" ] && mapfile -t unreached < <(cd "$rt" && "$top/tools/ab-covsel.sh" --held "$AB_COVSEL_FILE" "$a" "$@")
if [ ${#unreached[@]} -gt 0 ]; then
  mapfile -t left < <(printf '%s\n' "$@" | grep -vxF -f <(printf '%s\n' "${unreached[@]}"))
  set -- "${left[@]}"
fi
unreached_note() {
  [ ${#unreached[@]} -gt 0 ] || return 0
  printf 'unreached %s\n' "${unreached[@]}" >>"$keep/summary.txt"
  echo "covsel: ${#unreached[@]} entries not replayed, their cached A coverage reaches no changed fn (tools/ab-covsel.sh): ${unreached[*]}"
}
# locked.sh's remote gate slot: the whole A/B on buildbox; 74 = never started there, locked.sh queues it again
if [ -n "${AB_REMOTE:-}" ] && [ $# -gt 0 ]; then
  AB_OUT=$keep tools/remote-gate.sh "$a" "$b" "$@"
  rc=$?
  # 74: locked.sh reruns this same command on a local slot, so its pins (<out>/bin, tree) must stay (fix-clocks abbb2)
  [ $rc = 74 ] && trap - EXIT
  [ $rc = 74 ] && exit 74
  # a run that never replayed came back rc 1 with no results (rf-wallrt, 2026-12-08): no verdict, no record
  if [ $rc -gt 1 ] || [ "$(cat "$keep/summary.txt" 2>/dev/null | grep -c .)" != $# ]; then
    echo "ab-bytes: FAILED on buildbox (rc $rc, $(cat "$keep/summary.txt" 2>/dev/null | grep -c .) results of $# entries): no verdict, no trailer" | tee -a "$keep/report.txt" >&2
    exit 2
  fi
  unreached_note | tee -a "$keep/report.txt"
  full_rec
  exit $rc
fi
# a split run's state outlives the held process: kept under the run dir, not tmpfs
if [ -n "${AB_SPLIT:-}${AB_JUDGE:-}" ]; then
  log=$keep/.ab-state
  [ -n "${AB_JUDGE:-}" ] || rm_out "$log" >/dev/null
  mkdir -p "$log" || exit 2
  drop_log() { rm_out "$log" >/dev/null; }
else
  log=$(mktemp -d)
  drop_log() { rm -rf "$log"; }
fi
if [ -n "${AB_JUDGE:-}" ]; then
  exec > >(tee -a "$keep/report.txt")
else
  exec > >(tee "$keep/report.txt")
fi
teepid=$!
if [ -z "${AB_JUDGE:-}" ]; then
  : >"$keep/summary.txt"
  unreached_note
fi
# other runs' prunes keep our dirs until the compare ends (tools/replay/src/regress/lease.rs); split: the queueing pid,
# which judges after the hold
export RSF_REGRESS_LEASE=${AB_SPLIT:-$$}
release() { local d; for d in "${dir_a[@]}" "${dir_b[@]}"; do rm -f "$d/.lease"; done; }
trap 'release; drop_log; unpin' EXIT
# --trial-truth: B replays on installed truth + the staged files, overlaid only now, inside the hold (tools/truth-trial.sh)
if [ -n "${AB_TRIAL_TRUTH:-}" ] && [ -z "${AB_JUDGE:-}" ]; then
  t=$(tools/truth-trial.sh "$AB_TRIAL_TRUTH" "$log/trial") || exit 2
  printf '#!/bin/sh\nRSF_REGRESS_TRUTH=%q exec %q "$@"\n' "$t" "$b" >"$log/b-trial" && chmod +x "$log/b-trial" || exit 2
  echo "trial truth: B on $(ls "$AB_TRIAL_TRUTH" | tr '\n' ' ')over $(realpath "${TRUTH_DIR:-out/truth/26139947}")"
  b=$log/b-trial
fi
declare -A dir_a dir_b key_a key_b
# each entry replays in its own child process, so -j can't change its bytes (tools/replay/src/regress/run.rs)
run() {
  local side=$1 bin=$2 d e; shift 2
  local j=${AB_J:-7} gb mb mj= cj why= rss=${AB_DET_RSS_MB:-2700}
  [ "$j" -gt "${LOCK_GATE_JMAX:-$j}" ] && j=$LOCK_GATE_JMAX
  # det replays peak 1.85-2.7 GB each (out/speed/detrss, 2026-12-11): -j fits the slice's headroom under AB_MEM_GB and
  # the caller's own cgroup chain, where the replays run (an ~8 GB session scope thrashed fix-emit into 7 B timeouts)
  if [ -n "${AB_DET:-}" ]; then
    gb=$(tools/slice-gb.sh) && [ -n "$gb" ] && mj=$(((${AB_MEM_GB:-40} - gb) * 1024 / rss)) why="user slice ${gb} GB of ${AB_MEM_GB:-40}"
    if mb=$(tools/cgroup-headroom-mb.sh) && [ -n "$mb" ]; then
      cj=$((mb / rss))
      { [ -z "$mj" ] || [ "$cj" -lt "$mj" ]; } && mj=$cj why="own cgroup ${mb} MB free"
    fi
    if [ -n "$mj" ]; then
      [ "$mj" -lt 1 ] && mj=1
      [ "$j" -gt "$mj" ] && echo "ab-bytes: $side at -j $mj, not $j: $why, det replays up to $rss MB" && j=$mj
    fi
  fi
  (cd "$rt" && "$bin" regress run --fresh -j "$j" --keep 200 "$@") >>"$log/$side" 2>&1
  echo "$side: $(tail -n 1 "$log/$side")"
  local got
  got=$(awk '$1 ~ /^(PASS|FAIL|MISSING|ERROR)$/' "$log/$side" | wc -l)
  [ "$got" -ge $# ] || { echo "ab-bytes: $side's regress reported $got of $# entries"; short=1; }
  cp "$log/$side" "$keep/$side.regress.txt"
  # an ERROR line names its run's log, not a dir
  while read -r d; do
    e=${d#out/regress/}; e=${e%%/*}
    if [ "$side" = a ]; then dir_a[$e]=$d; else dir_b[$e]=$d; fi
  done < <(grep -v '^ERROR' "$log/$side" | grep -o 'out/regress/[^/ ]*/last-[^ ]*')
}
# same_lines <A sums> <B sums>: the `same` lines when every A output matches under judge()'s equivalences, else exit 1.
# Gotcha: exact-only matching rejected nearly every hit: a code change shifts det-spawns lines and coverage (ab9, 2026-12-03)
same_lines() {
  local at ds
  at=$(awk '$1 == "randlog.jsonl@" { print $2 }' "$1") ds=$(awk '$1 == "det-spawns.jsonl@" { print $2 }' "$1")
  awk -v at="$at" -v ds="$ds" 'NR == FNR { b[$1] = $2; next }
       $1 ~ /@$/ || $1 == "probe.fns.json" { next }
       b[$1] != "" && b[$1] == $2 { print "  same " $1; next }
       $1 == "randlog.jsonl" && at != "" && b["randlog.jsonl@"] == at { print "  same " $1 " (except \"at\")"; next }
       $1 == "det-spawns.jsonl" && ds != "" && b["det-spawns.jsonl@"] == ds { print "  same " $1 " (except \"site\" line numbers; same fns)"; next }
       $1 == "coverage.json" { print "  coverage not compared (cached A; a hit list, not a byte DIFF)"; next }
       { bad = 1; exit }
       END { exit bad }' "$2" "$1"
}
# sum_lines <A sums> <B sums>: same_lines' lines for every output, each mismatch as `DIFF <file>`
sum_lines() {
  local at ds
  at=$(awk '$1 == "randlog.jsonl@" { print $2 }' "$1") ds=$(awk '$1 == "det-spawns.jsonl@" { print $2 }' "$1")
  awk -v at="$at" -v ds="$ds" 'NR == FNR { b[$1] = $2; next }
       { seen[$1] = 1 }
       $1 ~ /@$/ || $1 == "probe.fns.json" { next }
       b[$1] != "" && b[$1] == $2 { print "  same " $1; next }
       $1 == "randlog.jsonl" && at != "" && b["randlog.jsonl@"] == at { print "  same " $1 " (except \"at\")"; next }
       $1 == "det-spawns.jsonl" && ds != "" && b["det-spawns.jsonl@"] == ds { print "  same " $1 " (except \"site\" line numbers; same fns)"; next }
       $1 == "coverage.json" { print "  coverage not compared (cached A; a hit list, not a byte DIFF)"; next }
       { print "  DIFF " $1 (b[$1] == "" ? " (no B output)" : "") }
       END { for (f in b) if (!(f in seen) && f !~ /@$/ && f != "probe.fns.json") print "  DIFF " f " (no A output)" }' "$2" "$1"
}
# control <entry>: A and B share a key (a `<base> <base>` run); passed <entry>: that control came out all same
control() { [ -n "${key_a[$1]:-}" ] && [ "${key_a[$1]}" = "${key_b[$1]:-}" ]; }
passed() {
  mkdir -p "$cache/$1" && : >"$cache/$1/${key_a[$1]}.ctl"
  ls -t "${cache:?}/$1"/*.ctl | tail -n +13 | xargs -r tools/rm-out.sh
}
if [ -n "${AB_JUDGE:-}" ]; then
  # the held run's state (below); without it there is nothing to judge: no verdict, no record
  # shellcheck disable=SC1091
  [ -s "$log/state.sh" ] && . "$log/state.sh" || { echo "ab-bytes: FAILED: no saved state in $log: no verdict, no trailer"; exit 2; }
else
  if [ "${AB_CACHE:-1}" != 0 ]; then keys key_a "$a" "$@"; keys key_b "$b" "$@"; fi
  rev_a=$(src_rev "$a") rev_b=$(src_rev "$b")
  # per-entry limits (tools/replay/src/regress/run.rs RSF_REGRESS_TIMEOUTS; older binaries ignore it)
  timeouts >"$log/timeouts.txt" && export RSF_REGRESS_TIMEOUTS=$log/timeouts.txt
  echo "limits: $(grep -cxFf <(printf '%s\n' "$@") <(cut -d' ' -f1 "$log/timeouts.txt")) of $# entries from wave history (max(120 s, 5 × p95), capped at the global timeout); the rest the global timeout"
  # hits are picked before B stores anything: a same-binary control compares against an earlier run, never itself
  declare -A skip=()
  hit=() miss=() todo_b=()
  for e in "$@"; do
    k=${key_a[$e]:-}
    if control "$e" && [ -f "$cache/$e/$k.ctl" ]; then skip[$e]=1; continue; fi
    todo_b+=("$e")
    if [ -n "$k" ] && [ -s "$cache/$e/$k.sums" ]; then hit+=("$e"); else miss+=("$e"); fi
  done
  [ ${#skip[@]} -gt 0 ] && echo "control: ${#skip[@]} entries already passed for these keys, not replayed"
  if [ ${#todo_b[@]} -gt 0 ]; then run b "$b" "${todo_b[@]}"; fi
  site_map "$log/map.b" "$rev_b" "${dir_b[@]}"
  for e in "$@"; do
    [ -n "${dir_b[$e]:-}" ] && sums "${dir_b[$e]}" "$log/map.b" >"$log/$e.b.sums"
  done
  # a hit whose B differs is DIFF from the sums, A not replayed: statediff on demand (--explain; REGRESS.md § Output-digest cache)
  declare -A cached=() sumdiff=() berr=()
  rerun=()
  for e in "${hit[@]}"; do
    if [ -s "$log/$e.b.sums" ] && same_lines "$cache/$e/${key_a[$e]}.sums" "$log/$e.b.sums" >"$log/$e.same"; then
      cached[$e]=1
    elif [ -s "$log/$e.b.sums" ]; then
      sum_lines "$cache/$e/${key_a[$e]}.sums" "$log/$e.b.sums" >"$log/$e.sumdiff"
      sumdiff[$e]=1
    # B's ERROR is the verdict whatever A gives: replaying A only held the gate (300-450 s, 2026-12-11)
    elif awk -v e="$e" '$1 == "ERROR" && $2 == e { f = 1 } END { exit !f }' "$log/b"; then
      berr[$e]=1
    else
      rerun+=("$e")
    fi
  done
  todo=("${miss[@]}" "${rerun[@]}")
  if [ ${#todo[@]} -gt 0 ]; then run a "$a" "${todo[@]}"; fi
  echo "a: ${#cached[@]} of ${#todo_b[@]} entries same from cached outputs (out/ab-cache; ${#hit[@]} had A's outputs; ${#sumdiff[@]} DIFF from cached sums), ${#todo[@]} replayed${berr[*]:+, ${#berr[@]} not (B ERRORed)}"
  site_map "$log/map.a" "$rev_a" "${dir_a[@]}"
  for e in "$@"; do
    [ -s "$log/$e.b.sums" ] && [ -n "${key_b[$e]:-}" ] && store "$e" "${key_b[$e]}" "${dir_b[$e]}" "$log/map.b"
    [ -n "${dir_a[$e]:-}" ] && store "$e" "${key_a[$e]:-}" "${dir_a[$e]}" "$log/map.a"
  done
  if [ -n "${AB_SPLIT:-}" ]; then
    # pins, leases and $log stay for the judge; state.sh last, so a partial save is no state
    { declare -p dir_a dir_b key_a key_b skip cached sumdiff berr unreached rev_a rev_b nall short a b
      printf 'set --'; printf ' %q' "$@"; echo; } >"$log/state.sh.tmp" && mv "$log/state.sh.tmp" "$log/state.sh" || exit 2
    echo "ab-bytes: replays stored after ${SECONDS}s; gate released, judging outside it"
    trap - EXIT
    exec >&-
    wait "$teepid" 2>/dev/null
    exit 0
  fi
fi
# cause <ERROR line>: the reason, from the per-entry log it names (regress/run.rs, child.rs)
cause() {
  local text l p
  text=$(sed -E 's/^ERROR +[^ ]+ +//' <<<"$1")
  l=$(grep -o '(see [^)]*)' <<<"$1" | tail -n 1); l=${l#(see }; l=${l%)}
  if [ -z "$l" ] || [ ! -f "$l" ]; then echo "$text"
  elif grep -q '^regress: timeout' "$l"; then echo "timeout: $text"
  elif p=$(grep -m 1 -A 1 'panicked at' "$l"); then echo "panic: $(tr '\n' ' ' <<<"$p" | cut -c1-300) ($l)"
  else echo "$text: $(grep -v '^[[:space:]]*$' "$l" | tail -n 1 | cut -c1-300)"; fi
}
# judge <entry>: its block of the report; sets verdict[<entry>] = control|cached|same|DIFF|ERROR
declare -A verdict
judge() {
  local e=$1 da=${dir_a[$1]:-} db=${dir_b[$1]:-} side v f same=1
  if [ -n "${skip[$e]:-}" ]; then
    echo "== $e control:${key_a[$e]}"
    echo "  same: this key's control passed earlier, not replayed"
    verdict[$e]=control
    return
  fi
  if [ -n "${cached[$e]:-}" ]; then
    echo "== $e cached:${key_a[$e]} $db"
    cat "$log/$e.same"
    echo "  statediff: skipped (A outputs cached, all same)"
    control "$e" && passed "$e"
    verdict[$e]=cached
    return
  fi
  if [ -n "${sumdiff[$e]:-}" ]; then
    echo "== $e sums:${key_a[$e]} $db"
    cat "$log/$e.sumdiff"
    echo "  statediff: not run (A from cached sums, not replayed): tools/ab-bytes.sh --explain $keep $e"
    verdict[$e]=DIFF
    return
  fi
  if [ -z "$da" ] || [ -z "$db" ]; then
    echo "== $e: no run dir from $([ -z "$da" ] && echo "$a" || echo "$b")"
    for side in a b; do
      v=$(awk -v e="$e" '$2 == e' "$log/$side" 2>/dev/null | tail -n 1)
      case $v in
        ERROR*) echo "  $side ERROR: $(cause "$v")" ;;
        PASS*) ;;
        '') [ "$side" = a ] && [ -n "${berr[$e]:-}" ] && echo "  a: not replayed (B ERRORed; A's outputs cached)" || echo "  $side: no verdict line" ;;
        *) echo "  $side: ${v:0:300}" ;;
      esac
    done
    verdict[$e]=ERROR
    return
  fi
  echo "== $e $da $db"
  # report.txt/report.json carry run-dir paths and timings: statediff covers their content
  for f in $(outputs "$da"); do
    if cmp -s "$da/$f" "$db/$f"; then echo "  same $f"
    # randlog "at" is the draw's caller file:line, which moves with any edit above it
    elif cmp -s <(at_file "$da/$f") <(at_file "$db/$f"); then echo "  same $f (except \"at\")"
    elif [ "$f" = det-spawns.jsonl ] && same_fns "$da/$f" "$db/$f"; then echo "  same $f (except \"site\" line numbers; same fns)"
    # hit lists, not bytes (as wave-hashes.sh): 1969 of 4783 DIFF entries in 46 full A/Bs differed only here or in det-spawns lines
    elif [ "$f" = coverage.json ]; then echo "  coverage $(cov_delta "$da/$f" "$db/$f") (hit list, not a byte DIFF)"
    else echo "  DIFF $f"; same=; fi
  done
  (cd "$rt" && "$b" statediff --ab "$da" "$db") 2>&1 | tail -n 4
  [ -n "$same" ] && control "$e" && passed "$e"
  verdict[$e]=$([ -n "$same" ] && echo same || echo DIFF)
}
# settle <entry>: DIFF/ERROR (or --keep-runs) run dirs move to $keep/{a,b}/<entry>; a same entry's are deleted
settle() {
  local e=$1 side d
  for side in a b; do
    if [ $side = a ]; then d=${dir_a[$e]:-}; else d=${dir_b[$e]:-}; fi
    [ -n "$d" ] && [ -d "$d" ] || continue
    rm -f "$d/.lease"
    case ${verdict[$e]}/${AB_KEEP_RUNS:-} in
      DIFF/* | ERROR/* | */1) mkdir -p "$keep/$side" && mv "$d" "$keep/$side/$e" && mv "$d.log" "$keep/$side/$e.log" 2>/dev/null ;;
      *) rm_out "${d:?}" "$d.log" ;;
    esac
  done
  # an ERROR side has no run dir, only the per-entry log its line names
  if [ "${verdict[$e]}" = ERROR ]; then
    for side in a b; do
      d=$(awk -v e="$e" '$1 == "ERROR" && $2 == e' "$log/$side" 2>/dev/null | grep -o '(see [^)]*)' | tail -n 1)
      d=${d#(see }; d=${d%)}
      [ -f "$d" ] && mkdir -p "$keep/$side" && cp "$d" "$keep/$side/$e.log"
    done
  fi
  [ -d "$keep/a/$e" ] || [ -d "$keep/b/$e" ] && echo "  runs: $keep/{a,b}/$e"
}
bad=0
for e in "$@"; do
  judge "$e" >"$log/$e.block"
  cat "$log/$e.block"
  echo "${verdict[$e]} $e" >>"$keep/summary.txt"
  case ${verdict[$e]} in DIFF | ERROR) bad=1; cp "$log/$e.block" "$keep/$e.diff" ;; esac
  settle "$e"
done
[ -n "${AB_JUDGE:-}" ] && echo "ab-bytes: judged outside the gate in ${SECONDS}s"
np=$(for side in a b; do awk -v s=$side '$1 ~ /^(FAIL|MISSING|ERROR)$/ { print s, $1, $2 }' "$log/$side" 2>/dev/null; done)
if [ -n "$np" ]; then
  n=$(wc -l <<<"$np")
  echo "ab-bytes: regress non-PASS $n: $(head -n 20 <<<"$np" | paste -sd, | sed 's/,/, /g')$([ "$n" -gt 20 ] && echo ", ...") (all: $keep/{a,b}.regress.txt)"
fi
if [ -n "$short" ] || [ "$(grep -c . "$keep/summary.txt")" != "$nall" ]; then
  echo "ab-bytes: FAILED ($(grep -c . "$keep/summary.txt") results of $nall entries$([ -n "$short" ] && echo ", a side's regress output short"; true)): no verdict, no trailer; kept in $keep"
  exec >&-
  wait "$teepid" 2>/dev/null
  exit 2
fi
echo "ab-bytes: $(grep -c '^DIFF' "$keep/summary.txt") DIFF, $(grep -c '^ERROR' "$keep/summary.txt") ERROR of $nall entries; kept in $keep"
echo "ab-bytes: trailer (tools/wave-declared.sh): AB-Entries: $nall selected, $(grep -c '^DIFF' "$keep/summary.txt") changed: $(awk '$1 == "DIFF" { print $2 }' "$keep/summary.txt" | paste -sd,)"
full_rec
# report.txt and the caller's log complete before we exit
exec >&-
wait "$teepid" 2>/dev/null
exit $bad
