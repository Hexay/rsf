#!/usr/bin/env bash
# probe-check.sh <probes.toml> <install>: the list through the tap's own parser and binder against the install's DLLs, no
# server. Prints how many methods it arms; exit 1 when the list is rejected or a probe does not resolve.
set -u
list=$(realpath -e "$1") && managed=$(realpath -e "$2/RustDedicated_Data/Managed") || exit 1
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d) || exit 1
trap 'rm -rf "$work"' EXIT
PROBE_LIST=$list PROBE_LIST_OUT=$work RUST_MANAGED_DIR=$managed dotnet test "$root/tools/tap.Tests/Tap.Tests.csproj" \
  -nologo -v q --filter FullyQualifiedName~ProbeListTests > "$work/log" 2>&1
rc=$?
if [ $rc = 0 ] && [ -s "$work/ok" ]; then
  cat "$work/ok"
  exit 0
fi
echo "probe list rejected: $list" >&2
if [ -s "$work/bad" ]; then cat "$work/bad" >&2; else grep -v ': warning ' "$work/log" | tail -n 20 | cut -c1-240 >&2; fi
exit 1
