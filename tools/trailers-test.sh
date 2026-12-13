#!/usr/bin/env bash
# prepush.sh --trailers on a toy repo: Regress-Retire format, entry deleted in the branch, twin present.
# sourced by tools/script-tests.sh (needs its $wt, $d, check).
r=$d-trailers
rm -rf "${r:?}" && mkdir -p "$r/tools" "$r/data/regress" || exit 2
gr() { git -C "$r" "$@"; }
gr init -q -b master && gr config user.email t@t && gr config user.name t
cp "$wt/tools/prepush.sh" "$r/tools/"
echo a >"$r/data/regress/old.toml"; echo b >"$r/data/regress/keep.toml"
gr add -A && gr commit -q -m base
base=$(gr rev-parse HEAD)
tr_() { (cd "$r" && tools/prepush.sh --trailers "$base" HEAD); }
retire() { # retire <msg body>: a commit adding twin.toml and deleting old.toml
  gr reset -q --hard "$base" && echo t >"$r/data/regress/twin.toml" && gr rm -q data/regress/old.toml
  gr add -A && gr commit -q -m "x" -m "$1"
}
retire "Regress-Retire: old: replaced by twin (5/10 -> 2/10 differ)"
check "trailers: Regress-Retire, entry deleted, twin added" 0 tr_
retire "Regress-Retire: old: gone"
check "trailers: Regress-Retire without 'replaced by <twin>' fails" 1 tr_
retire "Regress-Retire: old: replaced by nosuch"
check "trailers: Regress-Retire twin toml missing fails" 1 tr_
retire "Regress-Retire: keep: replaced by twin"
check "trailers: Regress-Retire of an entry the branch keeps fails" 1 tr_
retire "Regress-Retire: never: replaced by twin"
check "trailers: Regress-Retire of an entry that never existed fails" 1 tr_
retire "Regress-Retire: old: gone"
gr commit -q --allow-empty -m y -m "Regress-Retire: old: replaced by twin"
check "trailers: a malformed Regress-Retire superseded by a well-formed one passes" 0 tr_
ab() { # ab <msg body>...: one empty commit per body on base
  gr reset -q --hard "$base"
  for m in "$@"; do gr commit -q --allow-empty -m x -m "$m"; done
}
# Trailer-Fix: a name without a dot can't be superseded by a same-name line; naming its commit withdraws it
ab "Pin-Add: Hurt: seeded" "Pin-Add: BasePlayer.Hurt: seeded"
check "trailers: a dotless Pin-Add isn't superseded by the corrected one" 1 tr_
dotless=$(gr rev-parse HEAD~1)
gr commit -q --allow-empty -m z -m "Trailer-Fix: ${dotless:0:9}: Pin-Add named no Type"
check "trailers: Trailer-Fix <its sha> withdraws it" 0 tr_
gr commit -q --allow-empty -m z -m "Trailer-Fix: ${base:0:9}: not this branch's"
check "trailers: a Trailer-Fix naming a commit outside the branch fails" 1 tr_
ab "Pin-Add: Hurt: seeded" "Pin-Add: Hurt: seeded"
gr commit -q --allow-empty -m z -m "Trailer-Fix: $(gr rev-parse --short=9 HEAD): only the second"
check "trailers: ... and withdraws only the commits it names" 1 tr_
# a Trailer-Fix naming the branch's newest commits (rev-list's first lines) must not lose a SIGPIPE race under
# pipefail (`grep -q` failed 6/50): 20 runs, every one passes
ab "Pin-Add: Hurt: seeded"
gr commit -q --allow-empty -m z -m "Trailer-Fix: $(gr rev-parse --short=9 HEAD): Pin-Add named no Type"
check "trailers: a Trailer-Fix of the newest commit passes 20 of 20" 0 bash -c "$(declare -f tr_); r='$r' base='$base'; for i in \$(seq 20); do tr_ >/dev/null || exit 1; done"
