#!/bin/bash
# Builds everything the state loop runs (docs/client/STATE-DUMP.md § Session) into target-state,
# a target dir no other workflow cleans: rsf-server, shader-oracle (gputap --decode), fidelity
# (statediff), rsf-game with clouds (our dump). Prints each crate's last line.
#   tools/fidelity/state-build.sh [crate ...]   (default: all four)
set -u
cd "$(dirname "$0")/../.." || exit 2
export CARGO_TARGET_DIR="$PWD/target-state"
build() {
  case $1 in
    rsf-server) cargo build -p rsf-server --release -j6 ;;
    shader-oracle) cargo build -p shader-oracle --release -j6 ;;
    fidelity) cargo build -p fidelity -j6 ;;
    rsf-game) cargo build -p rsf-game --profile iter --features clouds -j6 ;;
    *) echo "unknown crate $1"; return 2 ;;
  esac 2>&1 | grep -E "^error|could not compile|Finished" | tail -n 3 | sed "s/^/$1: /"
}
status=0
for c in "${@:-rsf-server shader-oracle fidelity rsf-game}"; do
  for one in $c; do build "$one" || status=1; done
done
exit $status
