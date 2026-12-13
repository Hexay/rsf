#!/bin/bash
# task client:queue: out/client/queue.tsv (lane, item, evidence, next), one generator per source under
# tools/client-queue/ (docs/client/CLIENT-AGENT-BRIEF.md § Queue). Reads the last gate run's reports.
set -u
cd "$(dirname "$0")/.." || exit 2
Q=out/client/queue.tsv
mkdir -p out/client
printf 'lane\titem\tevidence\tnext\n' > "$Q"
for gen in ui statediff sweep post census msg; do
  py -3 "tools/client-queue/$gen.py" >> "$Q" || echo "!!! generator $gen failed !!!"
done
echo "$Q: $(($(wc -l < "$Q") - 1)) rows"
tail -n +2 "$Q" | cut -f1 | sort | uniq -c | awk '{ printf "  lane %s: %s\n", $2, $1 }'
