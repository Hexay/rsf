#!/usr/bin/env bash
# usage: tools/port-callers.sh [--build B] Type::Method … — each method's vanilla callers and the
# file:line of ours carrying that caller's `/// port:` tag (blank: not ported). See tools/rsre/README.md § xref.
set -euo pipefail
root=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
build=26139947
if [[ ${1:-} == --build ]]; then build=$2; shift 2; fi
[[ $# -gt 0 ]] || { sed -n 2,3p "$0"; exit 2; }
for m in "$@"; do
  echo "== $m"
  (cd "$root" && task rsre -- xref "$build" callers "$m" 2>/dev/null) | grep -- '->' | sed 's/  -> .*//; s/^ *//' | sort -u |
    while read -r site; do
      tag=$(sed 's/(.*//; s/::/./; s#/#.#g' <<<"$site")
      hit=$(grep -rn --include=*.rs "port: $tag\b" "$root/crates" | head -1 | cut -d: -f1,2 || true)
      echo "  $tag${hit:+ -> ${hit#"$root"/}}"
    done
done
