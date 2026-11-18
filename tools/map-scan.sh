#!/bin/sh
# Boots vanilla per SIZE.SEED pair only until it writes the generated .map, keeps the map as
# OUT/proceduralmap.<size>.<seed>.map and lists its monuments (rsf-map example `monuments`).
# usage: SERVER_DIR=<install> [OUT=out/mapscan] [TIMEOUT=900] tools/map-scan.sh <size>.<seed>…
#        (from the checkout root; background it: one boot per pair)
. tools/vanilla-lib.sh
vanilla_check_idle
out=$(realpath -m "${OUT:-out/mapscan}")
mkdir -p "$out" || exit 1
cargo build -q -j 4 -p rsf-map --example monuments || die "monuments example build failed"
lister=$(cargo metadata -q --format-version 1 --no-deps | sed 's/.*"target_directory":"\([^"]*\)".*/\1/')/debug/examples/monuments
identity=rsf-mapscan
idir=$SERVER_DIR/server/$identity
stamp=$(mktemp)
trap 'vanilla_stop; rm -rf "$idir" "$stamp"' EXIT INT TERM

# the map file, once its size holds across two polls
stable() {
  m=$(find "$SERVER_DIR/server" -name "proceduralmap.$size.$seed.*.map" -newer "$stamp" 2>/dev/null | head -n 1)
  [ -n "$m" ] || return 1
  s=$(stat -c %s "$m"); [ "$s" = "${last:-}" ] && return 0
  last=$s; return 1
}

for pair in "$@"; do
  size=${pair%%.*} seed=${pair#*.} last=
  rm -rf "$idir"
  touch "$stamp"
  log=$out/$size.$seed.log
  vanilla_start "$log" +server.identity $identity +server.seed "$seed" +server.worldsize "$size" \
    +server.level "Procedural Map" +server.encryption 0 \
    +server.port 28975 +rcon.port 28976 +server.queryport 28977
  if vanilla_wait "${TIMEOUT:-900}" stable; then
    cp "$m" "$out/proceduralmap.$size.$seed.map"
    echo "$pair: $("$lister" "$out/proceduralmap.$size.$seed.map" | tail -n 1)"
  else
    echo "$pair: no map (see $log)"
  fi
  vanilla_stop
done
