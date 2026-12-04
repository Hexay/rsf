#!/usr/bin/env bash
# prepush.sh --trailers on a toy repo: Regress-Retire format, entry deleted in the branch, twin present.
# sourced by tools/wave-tools-test.sh (needs its $wt, $d, check).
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
ab "AB-Entries: 252 selected, 0 changed"
check "trailers: AB-Entries without ab-bytes' trailing colon fails" 1 tr_
ab "AB-Entries: 252 selected, 0 changed" "AB-Entries: 252 selected, 0 changed:"
check "trailers: a malformed AB-Entries superseded by a well-formed one passes" 0 tr_
ab "AB-Entries: 3 selected, 2 changed: a"
check "trailers: AB-Entries whose list misses a changed entry fails" 1 tr_
