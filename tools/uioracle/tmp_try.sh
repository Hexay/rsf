#!/usr/bin/env sh
# Oracle bring-up loop: build, run a scenario file, print each distinct failure once. usage: tmp_try.sh <scenarios.jsonl> [extra run args]
dir=$(dirname "$0")
in=$1
shift
sh "$dir/tmp_run.sh" run "$in" --out "${in%-s.jsonl}-v.jsonl" "$@" 2>&1 | sed -E 's/^gen-[a-z]+:[0-9]+:[0-9]+: //' | sort | uniq -c | sort -rn | cut -c1-400 | head -n 25
