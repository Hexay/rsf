#!/usr/bin/env bash
# A full proof's results stand in for the fast gate's full re-run (docs/net/replay/FASTGATE.md § Proof accepted).
# usage: tools/proof-accept.sh write <res> <head> <base> <compared> <entries> <ab dir> <replay|-> <remote|->
#          prove.sh, a ready full proof: <res>/manifest (`key value` lines), the replay and its -physx child kept in
#          <res>/bin/ (the outcome cache keys on their bytes), <res>/manifest.sha256 over every result file
#        tools/proof-accept.sh check <tip>
#          fastgate.sh, in its checkout after the merge: the newest manifest of HEAD's tree; prints its dir when it holds
#          (exit 0); exit 1 when no proof names this tree; exit 2 with `<why>` on stderr when one does but doesn't hold
set -uo pipefail
here=$(cd "$(dirname "$0")" && pwd)
# the env that changes an outcome (regress/cache.rs ENV) or trials one: a proof under any of it proves something else
trial_env() { compgen -e | grep -E '^RSF_REGRESS_|^(RSF_TRUTH|RSF_MAP|RSF_COLLIDERS|STATEDIFF_EXAMPLES|RSF_RUSTNATIVE|RSF_WATCH)$' |
  grep -vxE 'RSF_REGRESS_(KEEP|LEASE|TIMEOUTS)' | paste -sd,; }

case ${1:-} in
  write)
    [ $# = 9 ] || { sed -n '3p' "$0" >&2; exit 2; }
    res=$(realpath "$2") head=$3 base=$4 cmp=$5 n=$6 ab=$(realpath "$7") bin=$8 remote=$9
    if [ "$bin" != - ]; then
      # prove.sh replays from its copy in <res>/bin already
      if [ "$(realpath "$bin")" != "$res/bin/replay" ]; then
        mkdir -p "$res/bin" && cp --reflink=auto "$bin" "$res/bin/replay" || exit 1
        [ ! -f "$bin-physx" ] || cp --reflink=auto "$bin-physx" "$res/bin/replay-physx" || exit 1
      fi
      bin=$res/bin/replay
      # an older proof of this branch can't be accepted once this one exists: its kept binaries go
      for o in "${res%/*}"/*/bin; do [ "$o" = "$res/bin" ] || [ ! -d "$o" ] || "$here/rm-out.sh" "$o" >/dev/null; done
    fi
    env=$(trial_env)
    {
      echo "head $head"; echo "tree $(git rev-parse "$head^{tree}")"; echo "base $base"; echo "compared $cmp"
      echo "entries $n"; echo "mode full"; echo "ready yes"; echo "host $(uname -n)"; echo "remote $remote"
      echo "env ${env:--}"; echo "ab $ab"; echo "bin $bin"; echo "time $(date -Is)"
    } >"$res/manifest"
    { find "$ab/b" -maxdepth 1 -name '*.sums'; echo "$ab/b.regress.txt"; echo "$res/compare.txt"; echo "$res/manifest"
      [ -d "$res/bin" ] && find "$res/bin" -type f; } | sort | xargs -d '\n' sha256sum >"$res/manifest.sha256" || exit 1
    ;;
  check)
    [ $# = 2 ] || { sed -n '6p' "$0" >&2; exit 2; }
    tip=$(git rev-parse "$2") || exit 2
    [ -z "$(git status --porcelain --untracked-files=no)" ] || { echo "the gate checkout is dirty: no tree to match" >&2; exit 2; }
    tree=$(git rev-parse 'HEAD^{tree}')
    mapfile -t ms < <(grep -lx "tree $tree" out/prove/*/*/manifest 2>/dev/null)
    [ ${#ms[@]} -gt 0 ] || exit 1
    m=$(ls -t "${ms[@]}" | head -n 1)
    r=${m%/manifest}
    v() { sed -n "s/^$1 //p" "$m"; }
    no() { echo "${r#out/prove/}: $*" >&2; exit 2; }
    [ -f "$r/manifest.sha256" ] || no "no manifest.sha256"
    bad=$(sha256sum --quiet -c "$r/manifest.sha256" 2>&1 | head -n 1)
    [ -z "$bad" ] || no "result files changed or missing: $bad"
    grep -qF " $(realpath "$m")" "$r/manifest.sha256" || no "manifest not hashed"
    [ "$(v mode)" = full ] && [ "$(v ready)" = yes ] || no "not a ready full proof"
    all=$(ls data/regress/*.toml | wc -l)
    [ "$(v entries)" = "$all" ] || no "$(v entries) entries proven, $all here"
    [ "$(find "$(v ab)/b" -maxdepth 1 -name '*.sums' | wc -l)" = "$all" ] || no "sums for $(find "$(v ab)/b" -maxdepth 1 -name '*.sums' | wc -l) of $all entries"
    [ "$(v base)" = "$tip" ] && [ "$(v compared)" = "$tip" ] || no "master moved: proof base $(v base | cut -c1-9) vs $(v compared | cut -c1-9), tip ${tip:0:9}"
    [ "$(v env)" = - ] || no "proven under $(v env)"
    [ "$(v host)" = "$(uname -n)" ] || no "proven on $(v host)"
    [ -x "$(v bin)" ] || no "no local replay (remote $(v remote)): its outcomes aren't cached here"
    echo "$r"
    ;;
  *) sed -n '3,8p' "$0" >&2; exit 2 ;;
esac
