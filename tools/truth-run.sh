#!/bin/sh
# Linux port of tools/truth-run.ps1: builds tools/truth against the install, deploys it, boots the
# server until the dump's manifest.json appears, copies the dump to out/truth/<build>/ and
# undeploys. See docs/truth/TRUTH-EXTRACTOR.md.
# usage: SERVER_DIR=<install> [TIMEOUT=1200] [DEST=dir] [SEED=1 SIZE=1000] [SAVE=x.sav | MAP=x.map] [RSF_TRUTH_ONLY=a,b]
#        [TRUTH_BIN=dir (default out/truth-bin/<build>: a branch's mod builds elsewhere)]
#        [KEEP_MAP=1: the world's .map into DEST too]
#        [PORT=28935 (game; rcon +1, query +2: a second clone running at once needs another)]
#        [SPEC=<spec.json>: only the spec dump, into out/dump/<spec stem>/ (TRUTH-EXTRACTOR.md § Spec dump)]
#        tools/truth-run.sh   (from the checkout root)
. tools/vanilla-lib.sh
vanilla_check_idle
build=$(vanilla_build)
if [ -n "${SPEC:-}" ]; then
  [ -f "$SPEC" ] || die "no spec $SPEC"
  RSF_DUMP_SPEC=$(realpath "$SPEC") RSF_TRUTH_ONLY=${RSF_TRUTH_ONLY:-dump}
  export RSF_DUMP_SPEC RSF_TRUTH_ONLY
  DEST=${DEST:-out/dump/$(basename "$SPEC" .json)} TRUTH_BIN=${TRUTH_BIN:-out/dump/bin/$build}
fi
dest=${DEST:-out/truth/$build}
mkdir -p "$dest" || exit 1
dest=$(realpath "$dest")
bin=$(realpath -m "${TRUTH_BIN:-out/truth-bin/$build}")

# Per install: the mod binds to the game DLLs' members directly.
dotnet build tools/truth/RsfTruth.csproj -c Release -nologo -v q \
  -p:RustManagedDir="$SERVER_DIR/RustDedicated_Data/Managed" -o "$bin" | grep -E 'error|Build succeeded' || die "dotnet build failed"

identity=rsf-truth
mods=$SERVER_DIR/HarmonyMods
dump=$mods/rsf-truth
mkdir -p "$mods" && rm -rf "$dump" && cp "$bin/RsfTruth.dll" "$mods/RsfTruth.dll" || die "deploy failed"
cleanup() {
  vanilla_stop
  rm -rf "$SERVER_DIR/server/$identity" "$dump" "$mods/RsfTruth.dll"
}
trap cleanup EXIT INT TERM
# SAVE: boot from that world save (as tools/tap-run.sh); its dungeon layouts come from its seeds
if [ -n "${SAVE:-}" ]; then
  base=proceduralmap.${SIZE:-1000}.${SEED:-1}.289 idir=$SERVER_DIR/server/$identity
  mkdir -p "$idir" && cp "$SAVE" "$idir/$base.sav" && cp "$(dirname "$SAVE")/$base.map" "$idir/$base.map" ||
    die "copy $SAVE (and its .map) failed"
elif [ -n "${MAP:-}" ]; then
  # MAP: fresh world from that cached .map (World.Cached), as tools/tap-run.sh MAP=
  idir=$SERVER_DIR/server/$identity
  mkdir -p "$idir" && cp "$MAP" "$idir/proceduralmap.${SIZE:-1000}.${SEED:-1}.289.map" || die "copy $MAP failed"
fi

# Off 28015 so the run never collides with another server on this machine.
export RSF_TRUTH=1 RSF_TRUTH_BUILD="$build"
vanilla_start "$dest/server.log" \
  +server.identity $identity +server.seed "${SEED:-1}" +server.worldsize "${SIZE:-1000}" +server.encryption 0 \
  +server.port "${PORT:-28935}" +server.queryport $((${PORT:-28935} + 2)) +rcon.port $((${PORT:-28935} + 1))
unset RSF_TRUTH RSF_TRUTH_BUILD
vanilla_wait "${TIMEOUT:-1200}" test -f "$dump/manifest.json"
[ -f "$dump/manifest.json" ] && sleep 2 && cp "$dump"/*.json "$dest/" && { cp "$dump"/*.bin "$dump"/*.jsonl "$dest/" 2>/dev/null || true; }
[ -z "${KEEP_MAP:-}" ] || cp "$SERVER_DIR/server/$identity"/*.map "$dest/" || die "no .map to keep"
[ -n "${SPEC:-}" ] ||
  cp "$SERVER_DIR/RustDedicated_Data/StreamingAssets/RandomUsernames.json" "$SERVER_DIR"/RustDedicated_Data/StreamingAssets/LivestockNames*.json \
    "$SERVER_DIR"/RustDedicated_Data/StreamingAssets/*.physicsdata.dat "$dest/"

echo "--- [rsf-truth] log lines"
grep -a '\[rsf-truth\]' "$dest/server.log" | head -n 10
[ -f "$dest/manifest.json" ] || die "no dump within ${TIMEOUT:-1200}s; see $dest/server.log"
echo "--- $dest"
ls -l "$dest"/*.json | awk '{printf "%-18s %12s bytes\n", $NF, $5}' | sed "s|$dest/||"
jq -e '.errors == {}' "$dest/manifest.json" >/dev/null || die "dump errors: $(jq -r '.errors | to_entries[] | "\(.key): \(.value)"' "$dest/manifest.json" | cut -c1-300 | head -n 20)"
