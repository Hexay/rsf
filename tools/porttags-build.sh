#!/usr/bin/env bash
# Builds this checkout's porttags (sim profile) and prints its absolute path; exit 2 with a message if the build fails.
# usage: tools/porttags-build.sh   (run inside the checkout whose tree it must match)
# Never use another checkout's binary: a stale one gave false ALLs in ab-needed and can give a false skip or lint.
# Light crate (syn/serde/toml), so no build lock.
top=$(git rev-parse --show-toplevel) || exit 2
cd "$top" || exit 2
nice -n 10 cargo build -q -j 4 --profile sim -p porttags >&2 ||
  { echo "porttags-build: building $top's porttags failed; refusing to use another checkout's" >&2; exit 2; }
echo "$top/target/sim/porttags"
