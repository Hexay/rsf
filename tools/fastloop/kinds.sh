#!/usr/bin/env bash
# Does fn-check recognise every kind of edit? Each edit of kinds.toml on <sha>'s artifact (docs/net/FN-CHECK.md § Trust):
# a `refuse` one is refused, a `same` one changes what some vector observes, and all `same` ones together give the
# normal build's outcome and reason for every vector.
# usage: tools/fastloop/kinds.sh <sha> [--no-normal]   (one rsf-server build in a push's class, ../rf-fnverify; background it)
# Run it when tools/fastloop changes. Results and differences as compare.sh's: out/fn-check/{compare.tsv,DIFFERS.*}
set -uo pipefail
[ $# -ge 1 ] || { sed -n '5p' "$0" >&2; exit 2; }
here=$(cd "$(dirname "$0")/.." && pwd)
base=$(dirname "$(git -C "$here" rev-parse --path-format=absolute --git-common-dir)")
sha=$(git -C "$base" rev-parse -q --verify "$1^{commit}") || exit 2
area=$base/out/fn-check
art=$area/art/$sha
[ -f "$art/ready" ] || { echo "kinds: no artifact for ${sha:0:9}" >&2; exit 2; }
exec 7<"$art/ready" && flock -s 7
w=$area/kinds/${sha:0:9}
"$here/rm-out.sh" "$w" && mkdir -p "$w/tool" || exit 2
kinds=$here/fastloop/kinds.toml
py() { python3 -I "$here/fastloop/kinds.py" "$@"; }
export FASTLOOP_PORT=$here/../crates/rsf-port/src
# this checkout's tool, not the artifact's: it is what is being tested
cargo build -q --release --manifest-path "$here/fastloop/Cargo.toml" || exit 2
tool=$(cargo metadata -q --format-version 1 --no-deps --manifest-path "$here/fastloop/Cargo.toml" | python3 -I -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')/release/fastloop
rc=0
note() { # note <kind> <result>
  printf '%s\t%s\tkind %s\t%s\n' "$(date -Is)" "${sha:0:9}" "$1" "$2" | tee -a "$area/compare.tsv"
  case $2 in DIFFERS*) rc=1; printf '%s\n%s\n' "$2" "$w" >"$area/DIFFERS.${sha:0:9}.kind_$1" ;; esac
}
tree() { # tree <dir> <kind>: the artifact's source with that edit
  mkdir -p "$1" && cp -r --reflink=auto "$art/src" "$1/src" && chmod -R u+w "$1/src" && py apply "$kinds" "$1/src" "$2"
}
run() { # run <dir>: its overlay, built and run over every vector
  "$here/locked.sh" light "$here/fastloop/ov-build.sh" "$art" "$here/.." "$1/ov.rs" "$1/ov" 2>"$1/build.log" &&
    "$here/locked.sh" light env FASTLOOP_ROOT="$art" FASTLOOP_VECTORS="$art/data/vectors/server" RSF_VECTORS= \
      RSF_VECTORS_OUTCOMES="$1/new.jsonl" FASTLOOP_OBS="$1/new.obs" "$1/ov" >"$1/new.log" 2>&1
}
overlay() { # overlay <dir> <file>…
  local d=$1; shift
  "$tool" overlay "$art/modmap.tsv" "$art/src" "$d/src" "$d/ov.rs" "$@" >"$d/log" 2>&1
}

same=()
while IFS=$'\t' read -r kind expect file seen; do
  d=$w/$kind
  tree "$d" "$kind" || { note "$kind" "DIFFERS: the edit doesn't apply"; continue; }
  overlay "$d" "$file"; got=$?
  if [ "$expect" = refuse ]; then
    [ $got = 3 ] && grep -q '^FULL ' "$d/log" && note "$kind" "refused" || note "$kind" "DIFFERS: not refused"
  elif [ $got != 0 ]; then
    note "$kind" "DIFFERS: $(grep -m1 -E '^(FULL|fastloop)' "$d/log")"
  elif ! run "$d" </dev/null; then
    note "$kind" "DIFFERS: no build or no run"
  elif [ "$seen" = seen ] && py unseen "$art/all.obs" "$d/new.obs"; then
    note "$kind" "DIFFERS: no vector sees this edit"
  else
    same+=("$file")
    note "$kind" "runs"
  fi
  "$here/rm-out.sh" "$d/ov" "$d/ov.inc" "$d/src"
done < <(py list "$kinds")
[ "${2:-}" != --no-normal ] || exit $rc

d=$w/all
tree "$d" same && overlay "$d" $(printf '%s\n' "${same[@]}" | sort -u) && run "$d" || { note all "DIFFERS: the combined overlay doesn't run"; exit 1; }
wt=$(dirname "$base")/rf-fnverify
[ -d "$wt" ] || "$here/worktree-add.sh" "$wt" --detach "$sha" >/dev/null || exit 2
git -C "$wt" checkout -q -f --detach "$sha" && py apply "$kinds" "$wt/crates/rsf-server/src" same || exit 2
bdir=$(cd "$wt" && cargo metadata -q --format-version 1 --no-deps | python3 -I -c 'import json,sys; d=json.load(sys.stdin); print(d.get("build_directory") or d["target_directory"])')
# gotcha (vector-check.sh): a test linking libsteam_api.so needs its OUT_DIR on the path
steam=$(ls -td "$bdir"/sim/build/steamworks-sys-*/out/libsteam_api.so 2>/dev/null | head -n 1)
[ -z "$steam" ] || export LD_LIBRARY_PATH=$(dirname "$steam")
(cd "$wt" && LOCK_PUSH=1 RSF_VECTORS_OUTCOMES=$d/normal.jsonl tools/locked.sh build nice -n 10 \
  cargo test -q -j 4 --profile sim --no-default-features -p rsf-server --test vectors -- --nocapture) >"$d/normal.log" 2>&1
# the test itself fails on the edits' lost passes
[ -s "$d/normal.jsonl" ] || { note all "DIFFERS: no normal run ($d/normal.log)"; exit 1; }
r=$(py diff "$d/new.jsonl" "$d/normal.jsonl") && note all "same: ${r##*$'\n'}" || { echo "$r" >"$d/diff.txt"; note all "DIFFERS ${r##*$'\n'} ($d/diff.txt)"; }
exit $rc
