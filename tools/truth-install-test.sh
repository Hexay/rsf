#!/usr/bin/env bash
# tools/truth-install.sh on a toy truth dir: new/changed installs, idempotent apply, per-branch revert restoring
# the old file and its mtime (the regress cache key reads bake mtimes). usage: tools/truth-install-test.sh
set -u
ti=$(cd "$(dirname "$0")" && pwd)/truth-install.sh
d=$(mktemp -d) && cd "$d" || exit 2
export TRUTH_DIR=$d/truth
mkdir -p truth stage
fail=0
check() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; fail=1; fi; }
echo old >truth/a.json && touch -d @1000000000 truth/a.json
echo kept >truth/k.json
echo A >stage/a.json; echo N >stage/n.json; echo K >stage/k.json
printf 'b1\tchanged\t%s\nb2\tnew\t%s\nb2\tnew\t%s\n' "$d/stage/a.json" "$d/stage/n.json" "$d/stage/k.json" >man
"$ti" apply man >out.txt
check "changed file replaced" '[ "$(cat truth/a.json)" = A ]'
check "its old copy kept as .bak-*" '[ "$(cat truth/a.json.bak-*)" = old ]'
check "new file installed" '[ "$(cat truth/n.json)" = N ]'
check "existing file left alone for a new-only install" '[ "$(cat truth/k.json)" = kept ]'
"$ti" apply man >/dev/null
check "a second apply changes nothing" '[ "$(wc -l <man.applied)" = 2 ] && [ "$(ls truth | wc -l)" = 4 ]'
"$ti" revert man b2 >/dev/null
check "revert b2 removes only its new file" '[ ! -e truth/n.json ] && [ "$(cat truth/a.json)" = A ]'
"$ti" revert man >/dev/null
check "revert all restores the old file" '[ "$(cat truth/a.json)" = old ] && ! ls truth/a.json.bak-* >/dev/null 2>&1'
check "with its old mtime" '[ "$(stat -c %Y truth/a.json)" = 1000000000 ]'
check "nothing left applied" '[ ! -s man.applied ]'
printf 'b3\tnew\t%s\n' "$d/stage/missing.json" >man2
check "a missing staged file fails" '! "$ti" apply man2 2>/dev/null'
rm -rf "$d"
exit $fail
