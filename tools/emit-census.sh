#!/usr/bin/env bash
# Emit every census method (out/census/<build>.json) into out/translator/all (untracked) and rank the todo! constructs
# by vectors into out/translator/blockers.md (tools/emit-blockers.py). ~3 min, ~0.8 GB: background it.
# usage: tools/emit-census.sh [build]
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
build=${1:-26139947}
out=out/translator
mkdir -p "$out"
python3 -c 'import json, sys; print("\n".join(m["Key"] for m in json.load(open(sys.argv[1]))["Methods"]))' "out/census/$build.json" > "$out/census-keys.txt"
tools/rm-out.sh "$out/all"
dotnet build tools/rsre/Rsre.csproj -c Release -nologo -v q > /dev/null
DOTNET_ROLL_FORWARD=Major RSRE_EMIT_PROGRESS=1000 dotnet tools/rsre/bin/Release/net9.0/rsre.dll emit "$build" --keys "$out/census-keys.txt" --to "$out/all" > "$out/all-run.log" 2> "$out/all-run.err"
vec=(data/vectors)
for d in out/autoprobe/vec-er out/autoprobe/vec-near; do [ -d "$d" ] && vec+=("$d"); done
python3 tools/emit-blockers.py "$out/all/report.json" --vectors "${vec[@]}" --census "out/census/$build.json" --top 40 --md "$out/blockers.md" | head -n 2
