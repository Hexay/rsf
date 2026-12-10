#!/bin/bash
# The base port of a vanilla install's det runs (game PORT, rcon +1, query +2): a block of 3 in 29800–32749,
# blocks 10 apart, slot = cksum(realpath SERVER_DIR) mod 295, so each install keeps its own block and two
# det-records on different installs don't collide. Below 29800: the hand-set ports (tap-run 28945, det-loop
# 29760–29762); above: the ephemeral range (32768). A slot with any of its 3 ports bound moves to the next.
# usage: tools/det-port.sh <server dir>   prints the base port
set -u
[ $# -eq 1 ] || { echo "usage: tools/det-port.sh <server dir>" >&2; exit 2; }
h=$(realpath -m "$1" | tr -d '\n' | cksum | cut -d' ' -f1)
for ((i = 0; i < 295; i++)); do
  p=$((29800 + 10 * ((h + i) % 295)))
  if [ -z "$(ss -Hlnu "( sport >= :$p and sport <= :$((p + 2)) )" 2>/dev/null)" ] &&
    [ -z "$(ss -Hlnt "( sport >= :$p and sport <= :$((p + 2)) )" 2>/dev/null)" ]; then
    echo "$p"
    exit 0
  fi
done
echo "det-port: no free block in 29800-32749" >&2
exit 1
