#!/usr/bin/env bash
# The prebuilt rsf-server tools/fn-check.sh links its overlays against (docs/net/FN-CHECK.md): <sha>'s source, made pub and
# never-inlined, built in its own worktree ../rf-fnart → out/fn-check/art/<sha>/, read-only; the newest FN_ART_KEEP (6) stay.
# usage: tools/fn-artifact.sh <sha>   (one heavy rustc, up to 6 min, a push's lock class; background it)
# exit: 0 built, already there or nothing to build since an older one, 1 failed (out/fn-check/art.log), 2 usage, 75 another build runs
set -uo pipefail
[ $# = 1 ] || { sed -n '4p' "$0" >&2; exit 2; }
here=$(cd "$(dirname "$0")" && pwd)
base=$(dirname "$(git -C "$here" rev-parse --path-format=absolute --git-common-dir)")
sha=$(git -C "$base" rev-parse -q --verify "$1^{commit}") || { echo "fn-artifact: no commit $1" >&2; exit 2; }
area=$base/out/fn-check
art=$area/art/$sha
mkdir -p "$area/art" || exit 2
[ -f "$art/ready" ] && { echo "$art"; exit 0; }
exec 9>"$area/.art.lock"
flock -n 9 || { echo "fn-artifact: another artifact build runs" >&2; exit 75; }
t=$(date +%s)
log() { echo "$(date -Is) ${sha:0:9} $* ($(($(date +%s) - t))s)" | tee -a "$area/art.log"; }
die() { log "FAILED $*"; exit 1; }
# a gate's priority, remote slots and LTO are its own; this build has a push's class (LOCKS.md § Queue order)
unset LOCK_PRIO LOCK_IDLE REMOTE_SLOTS FG_LOCKED RSF_LTO

# nothing the bench compiles or reads changed since an ancestor's artifact: fn-check.sh uses that one
for a in "$area"/art/*/ready; do
  p=$(basename "$(dirname "$a")")
  [ -f "$a" ] && git -C "$base" merge-base --is-ancestor "$p" "$sha" 2>/dev/null || continue
  git -C "$base" diff --name-only --no-renames "$p" "$sha" | sort >"$area/.changed"
  grep -qE '^(crates/rsf-server/src/|data/)' <(grep -vE '^data/(vectors|regress|tracked|vector-probes|scenarios)/' "$area/.changed") && continue
  [ -n "$(sort "$area/art/$p/inputs.txt" | comm -12 - "$area/.changed")" ] && continue
  # its tool/ is a copy; the lib is reused, so this one is quick
  grep -q '^tools/fastloop/' "$area/.changed" && continue
  log "not built: nothing it compiles changed since ${p:0:9}"
  exit 0
done

wt=$(dirname "$base")/rf-fnart
[ -d "$wt" ] || "$here/worktree-add.sh" "$wt" --detach "$sha" >/dev/null || die "worktree $wt"
git -C "$wt" checkout -q -f --detach "$sha" || die "checkout"
src=$wt/crates/rsf-server/src
tmp=$area/art/.tmp
"$here/rm-out.sh" "$tmp" || die "stale $tmp"
mkdir -p "$tmp/tool" || die "mkdir"

cargo build -q --release --manifest-path "$here/fastloop/Cargo.toml" || die "fastloop build"
# an edit kind it must refuse may pass wrongly otherwise (overlay/gaps_test.rs)
cargo test -q --manifest-path "$here/fastloop/Cargo.toml" >"$area/art-tool-test.log" 2>&1 || die "fastloop tests ($area/art-tool-test.log)"
tdir=$(cargo metadata -q --format-version 1 --no-deps --manifest-path "$here/fastloop/Cargo.toml" | python3 -I -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')
cp "$tdir/release/fastloop" "$here/fastloop/runner.rs" "$here/fastloop/unlink.rs" "$here/fastloop/ov-build.sh" "$here/fastloop/report.py" "$tmp/tool/" || die "tool copy"
cp -r --reflink=auto "$src" "$tmp/src" && cp -r --reflink=auto "$wt/data" "$tmp/data" && ln -s "$base/out" "$tmp/out" || die "source copy"
"$tmp/tool/fastloop" modmap "$src" >"$tmp/modmap.tsv" || die "modmap"
# kept between builds with its mtimes: cargo then rebuilds only for a real change, not for the checkout's rewrite
pub=$area/pub-src
"$tmp/tool/fastloop" publicize "$src" "$pub" --never-inline >/dev/null && rsync -a --include='*/' --include='*.rs' --exclude='*' "$pub/" "$src/" ||
  die "publicize"

# opt 1: LLVM merges no identical fns there, and a merged fn can't be redirected alone
(cd "$wt" && LOCK_PUSH=1 tools/locked.sh build nice -n 19 cargo test --profile sim --no-default-features --features emit -p rsf-server --test vectors --no-run -j 4 \
  --message-format=json --config profile.sim.package.rsf-server.opt-level=1) >"$area/art-build.json" 2>"$area/art-build.log" ||
  die "build ($area/art-build.log)"
(cd "$wt" && cargo metadata -q --format-version 1 --no-default-features --features rsf-server/emit) >"$area/art-meta.json" || die "metadata"
python3 -I "$here/fastloop/collect.py" "$area/art-build.json" "$area/art-meta.json" "$wt" "$tmp" || die "collect"

# no edits: what an edit's outcomes are compared against
: >"$tmp/none.txt"
"$tmp/tool/fastloop" overlay "$tmp/modmap.tsv" "$tmp/src" "$tmp/src" "$tmp/base.rs" >/dev/null || die "base overlay"
"$tmp/tool/ov-build.sh" "$tmp" "$wt" "$tmp/base.rs" "$tmp/base" 2>"$area/art-base.log" || die "base link ($area/art-base.log)"
"$here/rm-out.sh" "$tmp/base.inc"
FASTLOOP_ROOT=$tmp FASTLOOP_VECTORS=$tmp/data/vectors/server RSF_VECTORS_OUTCOMES=$tmp/all.jsonl RSF_VECTORS_STATUS=$tmp/all.status.json \
  FASTLOOP_OBS=$tmp/all.obs nice "$tmp/base" >"$area/art-base.log" 2>&1 || die "base run ($area/art-base.log)"
touch "$tmp/ready"
chmod -R a-w "$tmp/deps" "$tmp/src" "$tmp/data" "$tmp/tool" "$tmp/base"
mv "$tmp" "$art" || die "install"
log "ready, $(du -sh --apparent-size "$art" | cut -f1)"

# the oldest go, but for one a fn-check still links against (shared lock on its `ready`)
ls -dt "$area"/art/*/ | tail -n +$((${FN_ART_KEEP:-6} + 1)) | while read -r old; do
  old=${old%/}
  flock -n -x "$old/ready" true || continue
  chmod -R u+w "$old" && "$here/rm-out.sh" "$old" && log "dropped $(basename "$old" | cut -c1-9)"
done
# a slot's work dir (about 0.3 GB) unused for two days
find "$area/work" -mindepth 1 -maxdepth 1 -type d -mtime +2 2>/dev/null | xargs -r "$here/rm-out.sh"
exit 0
