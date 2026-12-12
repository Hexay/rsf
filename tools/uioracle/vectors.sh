#!/usr/bin/env sh
# Generates scenarios of a kind and runs the install's DLLs over them. usage: vectors.sh <kind> <seed> <count> [stem]
# → out/uioracle/<stem>-s.jsonl (scenarios), out/uioracle/<stem>-v.jsonl (vectors); stem defaults to the kind.
set -e
dir=$(dirname "$0")
out=$(cd "$dir/../.." && pwd -W 2>/dev/null || pwd)/out/uioracle
stem=${4:-$1}
mkdir -p "$out"
sh "$dir/run.sh" gen --kind "$1" --seed "$2" --count "$3" --out "$out/$stem-s.jsonl"
dotnet "$dir/bin/Release/net9.0/uioracle.dll" run "$out/$stem-s.jsonl" --out "$out/$stem-v.jsonl" 2>&1 | tail -n 6
