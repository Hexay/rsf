#!/usr/bin/env bash
# Nightly: the full regress on origin/master's tip, wire-judged; each new failure bisected (docs/net/replay/NIGHTLY.md).
# usage: tools/nightly.sh [--dry] [<sha>]   (from any checkout; the systemd user timer rsf-nightly runs it)
# In its own detached worktree ../rf-nightly at the tip, with the archived master binary (tools/replay-at.sh; a build,
# if any, on buildbox only): `regress run` over every entry (no --update), timeouts rerun once, then per entry that
# didn't fail last night:
#   internal (state≠/probes≠)   tracked item + --accept, shipped as branch nightly-<stamp> (tools/ship.sh; the fast gate
#                               lands it when enabled)
#   wire / error                tools/regress-bisect.sh from the last nightly's tip (first 5): FIRST BAD → a revert
#                               proposal for main; no FIRST BAD (it fails there too) → quarantine, in the same branch
# Beside them: the tip's baseline and every report (out/ab-runs/<stamp>-nightly), actions newly wrong since the last night
# (tools/newly-wrong.py), and the ratchet of entries the pushes' samples skipped.
# Then clippy over rsf-server's physx,steam (tools/clippy-features.sh) and tools/nightly-suites.sh, which no push runs; a
# failure is reported every night.
# Results: out/nightly/<stamp>/ (regress.txt, verdicts.tsv, payload.tsv, fields.tsv, bisect-<e>.txt, report.txt); one line per finding in
# out/fastgate/events.log (NIGHTLY …) and the report's path last. --dry: no accept, branch or ship.
set -uo pipefail
top=$(git -C "$(dirname "$0")" rev-parse --show-toplevel) || exit 2
base=$(dirname "$(git -C "$top" rev-parse --path-format=absolute --git-common-dir)")
# Gotcha: landings reset the main checkout under a running script, and bash reads it lazily: run a copy
if [ -z "${NIGHTLY_COPY:-}" ]; then
  mkdir -p "$base/out/nightly" && cp "$0" "$base/out/nightly/.nightly-run.sh" || exit 2
  NIGHTLY_COPY=1 exec bash "$base/out/nightly/.nightly-run.sh" "$@"
fi
dry=
[ "${1:-}" = --dry ] && { dry=1; shift; }
cd "$base" || exit 2
git fetch -q origin || exit 2
tip=$(git rev-parse "${1:-origin/master}^{commit}") || exit 2
stamp=$(date +%Y%m%d-%H%M%S) day=$(date +%Y%m%d)
log=$base/out/nightly/$stamp
mkdir -p "$log" || exit 2
exec 9>"$base/out/nightly/.lock"
flock -n 9 || { echo "nightly: another run holds out/nightly/.lock" >&2; exit 1; }
ev() { echo "$(date -Is) NIGHTLY $*" | tee -a "$log/report.txt" >>"$base/out/fastgate/events.log"; }
say() { echo "[$(date +%T)] $*" | tee -a "$log/report.txt"; }
# a night that ends before clippy does must not read as a pass
lint="not run" suites="not run"
trap '[ "$lint" != "not run" ] || ev "CLIPPY rsf-server physx,steam not run: the nightly ended first"
  [ "$suites" != "not run" ] || ev "SUITES not run: the nightly ended first"' EXIT
trap 'exit 143' TERM
wt=${NIGHTLY_WT:-$(dirname "$base")/rf-nightly}
[ -d "$wt" ] || tools/worktree-add.sh "$wt" --detach "$tip" >/dev/null || exit 2
git -C "$wt" checkout -q -f --detach "$tip" || exit 2
cd "$wt" || exit 2
git ls-files -z --others --exclude-standard -- data/tracked | xargs -0 -r rm -f --
# the tests' scratch directories (<name>-<pid>): /tmp ran out of inodes on 2027-01-01
find /tmp -xdev -mindepth 1 -maxdepth 1 -type d -user "$(id -un)" -mmin +720 -regextype posix-extended \
  -regex '/tmp/(porttags|replay|rsf)-[a-z-]+-[0-9]+' -exec rm -rf -- {} + 2>/dev/null
bin=$(tools/replay-at.sh "$tip" 2>"$log/replay-at.txt") || { ev "FAIL no binary for ${tip:0:9} ($log/replay-at.txt)"; exit 1; }
say "tip ${tip:0:9}, binary $bin"
export RSF_REGRESS_LEASE=$$
# Gotcha: without --fresh a tip that landed by proof is served from that proof's outcome cache: nothing is replayed
tools/locked.sh gate "$bin" regress run --fresh -j 7 >"$log/regress.txt" 2>&1
mapfile -t slow < <(awk '$1 == "ERROR" && /timed out/ { print $2 }' "$log/regress.txt")
[ ${#slow[@]} -gt 0 ] && tools/locked.sh gate "$bin" regress run --fresh -j 2 "${slow[@]}" >"$log/regress-retry.txt" 2>&1
say "$(grep -m1 '^regress:' "$log/regress.txt")"
python3 -I tools/wire-judge.py verdicts "$log"/regress*.txt >"$log/verdicts.tsv"
python3 -I tools/wire-judge.py payload "$base/out/regress" "$(basename "$wt")" >"$log/payload.tsv"
say "payload≠: $(wc -l <"$log/payload.tsv") actions in $(cut -f1 "$log/payload.tsv" | sort -u | wc -l) entries ($log/payload.tsv)"
# the tip's baseline from this run, then every entry's report beside its sums, laid out as a full proof's ab-run
tools/baseline.sh harvest "$tip" "$log" >"$log/baseline.txt" 2>&1
tools/baseline.sh after "$tip" >>"$log/baseline.txt" 2>&1
ab=out/ab-runs/$stamp-nightly
before=$(ls -d "$base"/out/ab-runs/*-nightly 2>/dev/null | sort | tail -n 1)
mkdir -p "$base/$ab/b" "$base/out/prove/nightly/$stamp"
. tools/rundir-lib.sh
cat "$log"/regress*.txt >"$base/$ab/b.regress.txt"
while IFS=$'\t' read -r e _; do
  d=$(last_run_dir "$e" "$log"/regress*.txt)
  [ -n "$d" ] && [ -f "$base/$d/report.json" ] || continue
  mkdir -p "$base/$ab/b/$e" && cp --reflink=auto "$base/$d"/report.{json,txt} "$base/$ab/b/$e/"
  cp "$base/out/baseline/$tip/sums/$e.sums" "$base/$ab/b/" 2>>"$log/baseline.txt"
done < <(regress_table "$log"/regress*.txt)
kept=$(ls "$base/$ab"/b/*/report.json 2>/dev/null | wc -l)
echo "nightly ${tip:0:9}: of $kept ($ab)" >"$base/out/prove/nightly/$stamp/ab.txt"
say "reports kept: $kept ($ab)"
if [ -n "$before" ]; then
  python3 -I tools/newly-wrong.py "$before" "$base/$ab" >"$log/newly-wrong.txt" 2>&1
  say "since ${before##*/}: $(tail -n 1 "$log/newly-wrong.txt") ($log/newly-wrong.txt)"
  ! grep -q '^NEWLY ' "$log/newly-wrong.txt" || ev "NEWLY-WRONG $(grep -c '^NEWLY ' "$log/newly-wrong.txt") actions ($log/newly-wrong.txt)"
fi
# a report only: whatever it ends with, the night goes on
known=$(ls "$base"/out/nightly/2*/fields.tsv 2>/dev/null | sort | tail -n 1)
if timeout 1800 "$bin" fields mine --out "$log/fields.tsv" ${known:+--since "$known"} >"$log/fields.txt" 2>&1; then
  say "$(grep -m1 '^fields: [0-9]' "$log/fields.txt") ($log/fields.tsv)"
  [ -z "$known" ] || say "fields new since $known: $(grep -c '^NEW ' "$log/fields.txt")"
  grep '^NEW ' "$log/fields.txt" | head -n "${NIGHTLY_FIELDS_MAX:-20}" | tee -a "$log/report.txt"
else
  say "fields: not measured: $(tail -n 1 "$log/fields.txt") ($log/fields.txt)"
fi
# the union of every run's port fn hits: tools/ab-needed.sh's and `porttags progress`'s coverage of this tip
# gotcha: a cached outcome names no run dir (306 of 306, 2026-12-12); its entry's last coverage.json stands in
awk '$1 !~ /^(PASS|FAIL)$/ { next } $NF ~ /^out\/regress\// { print $NF "/coverage.json" }
  $NF == "cached]" { print "out/regress/" $2 "/coverage.json" }' "$log"/regress*.txt |
  while read -r f; do [ -s "$f" ] && printf '%s\0' "$f"; done |
  xargs -0 -r cat | jq -s '{entries: length, hits: (map(.hits // []) | add | unique)}' >"$log/coverage.json"
[ -s "$log/coverage.json" ] || { rm -f "$log/coverage.json"; ev "FAIL no coverage.json from this run"; }
echo "$tip" >"$log/head"
# idle for an hour at most: gates may be queued all night
res=$(LOCK_IDLE=1 LOCK_IDLE_S=${NIGHTLY_CLIPPY_IDLE_S:-3600} tools/clippy-features.sh "$log/clippy-features.txt")
lint=${res:-no result}
[[ $lint == ok\ * ]] || ev "CLIPPY rsf-server physx,steam $lint ($log/clippy-features.txt)"
mapfile -t quar < <(python3 -I tools/wire-judge.py quarantined data/tracked 2>/dev/null)
prev=$(ls -d "$base"/out/nightly/2*/ 2>/dev/null | grep -v "/$stamp/" | sort | tail -n 1)
prev=${prev%/}
internal=() quarantine=()
# suspects <entry> <good>: the fast-gate merges since <good> that capped <entry> out of their sample (FASTGATE.md)
suspects() {
  local h b es
  while read -r h b es; do
    [[ ,$es, == *",$1,"* ]] || continue
    { [ -z "$2" ] || ! git merge-base --is-ancestor "$h" "$2" 2>/dev/null; } && git merge-base --is-ancestor "$h" "$tip" 2>/dev/null &&
      echo "$b@${h:0:9}"
  done <"$base/out/fastgate/capped.log" 2>/dev/null | paste -sd' ' -
}
while IFS=$'\t' read -r e st cls why; do
  printf '%s\n' "${quar[@]}" | grep -qxF "$e" && continue
  # known since last night: reported then
  [ -n "$prev" ] && awk -F'\t' -v e="$e" '$1 == e { f = 1 } END { exit !f }' "$prev/verdicts.tsv" 2>/dev/null && continue
  if [ "$cls" = internal ]; then internal+=("$e"); ev "INTERNAL $e: $why"; continue; fi
  good=$(cat "$prev/tip" 2>/dev/null)
  sus=$(suspects "$e" "$good")
  [ -z "$sus" ] || why="$why; the fast gate skipped it in $sus"
  if [ -z "$good" ]; then ev "WIRE $e: $why (no earlier nightly to bisect from)"; continue; fi
  # one regression often fails many entries: the first few bisects name it
  bisects=$((${bisects:-0} + 1))
  [ "$bisects" -le "${NIGHTLY_BISECT_MAX:-5}" ] || { ev "WIRE $e: $why (not bisected: over NIGHTLY_BISECT_MAX)"; continue; }
  tools/regress-bisect.sh "$e" "$good" "$tip" >"$log/bisect-$e.txt" 2>&1
  if bad=$(grep -m1 '^FIRST BAD ' "$log/bisect-$e.txt"); then
    ev "REVERT? $e: $why; ${bad#FIRST BAD } (revert proposal for main: git revert -m 1 <that merge>; $log/bisect-$e.txt)"
  elif grep -q ' already fails$' "$log/bisect-$e.txt"; then
    quarantine+=("$e"); ev "UNATTRIBUTED $e: $why; ${good:0:9} fails it too: quarantined"
  else
    ev "UNBISECTED $e: $why; $(tail -n 1 "$log/bisect-$e.txt" | cut -c1-160) ($log/bisect-$e.txt)"
  fi
done <"$log/verdicts.tsv"
echo "$tip" >"$log/tip"
# the pushes ratchet only their samples: this run's outcomes, from the cache, lower the rest
mapfile -t pass < <(regress_table "$log"/regress*.txt | awk -F'\t' '$2 == "PASS" { print $1 }')
[ ${#pass[@]} = 0 ] || "$bin" regress run --update --cached-only -j 7 "${pass[@]}" >"$log/ratchet.txt" 2>&1
moved=$(git diff --name-only -- data/regress | wc -l)
say "ratchet: $moved entries improved"
n=$((${#internal[@]} + ${#quarantine[@]} + moved))
if [ "$n" -gt 0 ] && [ -z "$dry" ]; then
  for e in "${internal[@]}"; do
    why=$(awk -F'\t' -v e="$e" '$1 == e { print $4 }' "$log/verdicts.tsv")
    python3 -I tools/wire-judge.py track "$e" internal "$why" --wave "nightly-$stamp" --commit "${tip:0:9}" >/dev/null
  done
  [ ${#internal[@]} -gt 0 ] && tools/locked.sh gate "$bin" regress run --accept "internal-only move, wire-exact bar: data/tracked/<entry>.toml" -j 7 "${internal[@]}" >"$log/accept.txt" 2>&1
  for e in "${quarantine[@]}"; do
    why=$(awk -F'\t' -v e="$e" '$1 == e { print $4 }' "$log/verdicts.tsv")
    python3 -I tools/wire-judge.py track "$e" quarantine "$why" --wave "nightly-$stamp" --commit "${tip:0:9}" \
      --cause "fails on every master the bisect could judge" >/dev/null
  done
  # a new name per run (a rerun the same day must not push onto a queued branch); ship.sh queues it when enabled
  nb=nightly-$stamp line=
  git switch -q -c "$nb" && git add data/regress data/tracked &&
    git commit -q -m "nightly $day: ${#internal[@]} internal, ${#quarantine[@]} quarantined (tracked items), $moved ratcheted" &&
    line=$(tools/ship.sh 2>&1 | tail -n 1)
  ev "SHIP ${line:-not shipped: branch $nb failed}"
fi
git -C "$wt" checkout -q -f --detach "$tip"
suites=$(tools/nightly-suites.sh "$log" "$tip" | tee -a "$log/report.txt")
! grep -q ' FAIL ' <<<"$suites" || ev "SUITES $(grep ' FAIL ' <<<"$suites" | paste -sd';' | cut -c1-600) ($log)"
say "nightly done: $(wc -l <"$log/verdicts.tsv") failing, ${#internal[@]} new internal, ${#quarantine[@]} quarantined, $moved ratcheted; clippy physx,steam: $lint"
echo "$log/report.txt"
