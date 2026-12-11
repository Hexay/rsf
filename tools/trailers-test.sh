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

# Oracle-Proof over a stub `porttags select --strict -v`: OSTUB=all is a diff outside port fn bodies, else the
# changed tags
cat >"$r/pt" <<'EOF'
#!/usr/bin/env bash
case $OSTUB in
  all) echo "  ALL: crates/rsf-server/src/x.rs: fn y changed, not a port fn's body (--strict)" >&2; echo ALL ;;
  *) echo "  tags: $OSTUB" >&2 ;;
esac
EOF
chmod +x "$r/pt"
op() { OSTUB=$1 PORTTAGS=$r/pt tr_; }
proof="Oracle-Proof: BasePlayer.Hurt: 4096 inputs, 0 mismatches (tools/mono-oracle hurt)"
ab "$proof"
check "trailers: Oracle-Proof whose diff is the proven fn's body passes" 0 op "BasePlayer.Hurt"
check "trailers: ... a tag's overload hint doesn't matter" 0 op "BasePlayer.Hurt(HitInfo)"
check "trailers: Oracle-Proof with a diff outside port fn bodies fails" 1 op all
check "trailers: ... naming why" 0 bash -c "$(declare -f tr_ op); r='$r' base='$base'; op all | grep -q 'not a port fn'"
check "trailers: Oracle-Proof that leaves a changed port fn unproven fails" 1 op "BasePlayer.Hurt BasePlayer.Heal"
ab "$proof" "AB-Entries: 3 selected, 0 changed:"
check "trailers: Oracle-Proof beside AB-Entries: the A/B covers the rest" 0 op all
ab "Oracle-Proof: BasePlayer.Hurt: 4096 inputs, 2 mismatches (tools/mono-oracle hurt)"
check "trailers: Oracle-Proof with mismatches is malformed" 1 op "BasePlayer.Hurt"
ab "Oracle-Proof: BasePlayer.Hurt: 4096 inputs, 0 mismatches"
check "trailers: Oracle-Proof without its mono-oracle command is malformed" 1 op "BasePlayer.Hurt"
ab "Oracle-Proof: Hurt: 0 inputs, 0 mismatches (tools/mono-oracle hurt)"
check "trailers: Oracle-Proof without Type.Method or with 0 inputs is malformed" 1 op "BasePlayer.Hurt"
# a Trailer-Fix that withdraws a well-formed proof: no scope check on it (fix-monooracle remade its branch)
ab "$proof"
gr commit -q --allow-empty -m z -m "Trailer-Fix: $(gr rev-parse --short=9 HEAD): proof withdrawn; the wave measures it"
check "trailers: a withdrawn Oracle-Proof isn't scope-checked (diff outside port fns passes)" 0 op all
ab "$proof" "Oracle-Proof: BasePlayer.Heal: 64 inputs, 0 mismatches (tools/mono-oracle heal)"
gr commit -q --allow-empty -m z -m "Trailer-Fix: $(gr rev-parse --short=9 HEAD~1): Hurt's proof withdrawn"
check "trailers: ... a proof left standing is still checked, without the withdrawn one's fns" 1 op "BasePlayer.Hurt BasePlayer.Heal"
check "trailers: ... and passes on its own fn" 0 op "BasePlayer.Heal"
