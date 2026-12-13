#!/usr/bin/env bash
# After a merge (tools/fastgate.sh): crates/rsf-server/src/emit/generated is never merged by hand. When the merged branch
# touched it or one of its inputs, regenerate it (tools/emit-gen.sh) and commit; a second regen must then change nothing.
# .gitattributes marks generated/ `merge=emitgen`; with `merge.emitgen.driver true` git keeps HEAD's side instead of
# stopping on a conflict, and this script replaces it anyway.
# usage: tools/emit-merge-regen.sh <base>   (HEAD = the merge, <base> = its first parent)
# exit: 0 nothing to do, or regenerated and committed; 1 emit-gen failed or its output isn't reproducible
set -uo pipefail
base=${1:?usage: tools/emit-merge-regen.sh <base>}
cd "$(git rev-parse --show-toplevel)" || exit 1
gen=crates/rsf-server/src/emit/generated
inputs=("$gen" crates/rsf-server/src/emit/bind crates/rsf-server/src/emit/live tools/rsre tools/emit-gen.sh crates/rsf-unity/src data/vectors/server data/emit)
git diff --quiet "$base" HEAD -- "${inputs[@]}" && exit 0
tools/emit-gen.sh || { echo "emit-merge-regen: emit-gen failed"; exit 1; }
git add -- "$gen"
git diff --cached --quiet || git commit -q -m "emit: regenerate generated/ after the merge"
tools/emit-gen.sh >/dev/null || { echo "emit-merge-regen: second emit-gen failed"; exit 1; }
[ -z "$(git status --porcelain -- "$gen")" ] || { echo "emit-merge-regen: a second regen differs from the committed generated/"; exit 1; }
