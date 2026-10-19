#!/usr/bin/env sh
# Builds shader-oracle in its own target dir; log in out/oracle/build.log, last lines echoed.
# Usage: tools/shader-oracle/build.sh [build|clippy|test] [extra cargo args]
root=C:/Users/Hexay/rust_server_framework
cmd=${1:-build}
shift 2>/dev/null
mkdir -p "$root/out/oracle"
CARGO_TARGET_DIR="$root/target-oracle" cargo "$cmd" --manifest-path "$root/Cargo.toml" \
  -p shader-oracle --release "$@" > "$root/out/oracle/build.log" 2>&1
status=$?
grep -E "^(error|warning)|^ *--> " "$root/out/oracle/build.log" | head -60
tail -n 3 "$root/out/oracle/build.log"
exit $status
