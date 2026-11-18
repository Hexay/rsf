#!/bin/sh
# Linux port of tools/map-sav.ps1: boots vanilla on our test map (1000/12345), lets spawn
# populations fill, copies the newest autosave .sav (+ its .navmesh) and the generated .map to OUT, then stops
# the server and deletes the identity. The world rsf-server loads with `+rsf.save`
# (docs/server/SERVER.md). Unlike the .ps1 it never sends `server.save` over web RCON: autosaves
# every 60 s, and populations are full once two consecutive counts agree within 1 %.
# usage: SERVER_DIR=<install> [OUT=out/m2-26139947] [SEED=12345] [SIZE=1000] [MIN_SAVES=4]
#        [OCC=out/occlusion/26139947] [TIMEOUT=1800] tools/map-sav.sh   (from the checkout root)
. tools/vanilla-lib.sh
vanilla_check_idle
out=${OUT:-out/m2-$(vanilla_build)}
seed=${SEED:-12345}
size=${SIZE:-1000}
min=${MIN_SAVES:-4}
# settled compares the last two counts
[ "$min" -lt 2 ] && min=2
mkdir -p "$out" || exit 1
out=$(realpath "$out")
log=$out/vanilla.log
identity=rsf-m2-sav
idir=$SERVER_DIR/server/$identity
rm -f "$log"
stamp=$(mktemp)
cleanup() {
  vanilla_stop
  rm -rf "$idir" "$stamp"
}
trap cleanup EXIT INT TERM

vanilla_start "$log" \
  +server.identity $identity +server.seed "$seed" +server.worldsize "$size" \
  +server.level "Procedural Map" +server.encryption 0 +server.saveinterval 60 \
  +server.port 28965 +rcon.port 28966 +server.queryport 28967

counts() { grep -ao '^Saved [0-9,]* ents' "$log" 2>/dev/null | tr -dc '0-9\n'; }
settled() {
  set -- $(counts | tail -n 2)
  [ "$(counts | wc -l)" -ge "$min" ] || return 1
  d=$(($2 - $1)); [ $d -lt 0 ] && d=$((-d))
  lim=$(($2 / 100)); [ $lim -lt 1 ] && lim=1
  [ $d -le $lim ]
}
vanilla_wait "${TIMEOUT:-1800}" settled || die "populations did not settle; see $log"

sav=$(ls -t "$idir"/*.sav 2>/dev/null | head -n 1)
[ -n "$sav" ] || die "no .sav in $idir"
# Vanilla's own names (proceduralmap.<size>.<seed>.<save protocol>.*): what config defaults expect.
cp "$sav" "$out/"
nav=$(ls -t "$idir"/*.navmesh 2>/dev/null | head -n 1)
[ -n "$nav" ] && cp "$nav" "$out/"
map=$(find "$SERVER_DIR/server" -name "proceduralmap.$size.$seed.*.map" -newer "$stamp" | head -n 1)
[ -n "$map" ] && cp "$map" "$out/"
# Vanilla writes its occlusion grid into the identity at boot; ours can't compute it (OCCLUSION.md).
occ=${OCC:-out/occlusion/$(vanilla_build)}
mkdir -p "$occ" && find "$idir" -name "proceduralmap.$size.$seed.*_occlusion_*.dat" -exec cp {} "$occ/" \;
echo "save counts: $(counts | tr '\n' ' ')"
echo "sav: $(basename "$sav") $(stat -c %s "$sav") bytes"
echo "map: ${map:-none written since boot}"
echo "navmesh: ${nav:-none}"
