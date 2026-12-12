#!/usr/bin/env bash
# Puts libsteam_api.so beside the binaries in <bin-dir> (ELF has no delay-load; they load it from $ORIGIN) and
# prints its path; exit 1 with a message when no build left one.
# usage: tools/steam-lib.sh <bin-dir>   (run in the checkout that built <bin-dir>, e.g. target/sim)
# steamworks-sys copies it only into its OUT_DIR: <bin-dir>/build/steamworks-sys-*/out, or under cargo's
# build dir when that is split off (CARGO_BUILD_BUILD_DIR, devbox2): <build_directory>/<profile>/build/….
set -uo pipefail
[ $# = 1 ] || { sed -n '4p' "$0" >&2; exit 2; }
lib=libsteam_api.so
bin=${1%/}
[ -e "$bin/$lib" ] && { echo "$bin/$lib"; exit 0; }
bd=$(cargo metadata --format-version 1 --no-deps 2>/dev/null | jq -r '.build_directory // empty')
for f in "$bin"/build/steamworks-sys-*/out/$lib ${bd:+"$bd/$(basename "$bin")"/build/steamworks-sys-*/out/$lib}; do
  [ -e "$f" ] || continue
  cp "$f" "$bin/$lib.tmp" && mv "$bin/$lib.tmp" "$bin/$lib" && { echo "$bin/$lib"; exit 0; }
done
echo "steam-lib: no $lib beside $bin or under {$bin/build,${bd:-<no cargo build dir>}/$(basename "$bin")/build}/steamworks-sys-*/out (build with the steam feature first)" >&2
exit 1
