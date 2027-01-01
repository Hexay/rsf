#!/bin/sh
# Linux port of tools/physics-oracle.ps1: answers an rsf-physics probe set with vanilla's own
# physics. Builds tools/truth against the install, deploys it with MAP pre-placed in a fresh
# identity (the cached-map path), boots until the oracle's .done appears, stops and undeploys.
# See docs/physics/PHYSICS.md. Hold out/.vanilla.lock around it on a shared machine.
# usage: [SERVER_DIR=<install>] [MAP=<.map>] [PORT=28975] [TIMEOUT=1200] [TRUTH_BIN=dir] \
#        tools/physics-oracle.sh PROBES ANSWERS   (from the checkout root)
# ORACLE=mortar: PROBES = mortar poses, ANSWERS = MortarOracle's text lines (tools/truth/src/MortarOracle.cs).
# ORACLE=drop: PROBES = rigid-body drop cases, ANSWERS = DropOracle's lines (crates/rsf-physx);
#   SCENE=<file> also dumps every collider of the world first (SceneDump.cs).
# ORACLE=scene: PROBES = -, ANSWERS = the scene dump alone (`task physics:scene`).
# ORACLE=moveorder: PROBES = -, ANSWERS = MoveOrderOracle's cases (tools/truth/src/MoveOrderOracle.cs).
# ORACLE=live: PROBES = a spawn script, ANSWERS = LiveSpawn's per-step lines (tools/truth/src/LiveSpawn.cs).
# ORACLE=collpose: PROBES = prefab + root pose lines, ANSWERS = each collider's transform, bounds and pruner
#   leaf (tools/truth/src/ColliderPoseOracle.cs).
# ORACLE=convex: PROBES = -, ANSWERS = every cooked hull and rays at the placed convex colliders
#   (tools/truth/src/ConvexOracle.cs).
. tools/vanilla-lib.sh
[ $# -eq 2 ] || die "usage: tools/physics-oracle.sh PROBES ANSWERS"
vanilla_check_idle
build=$(vanilla_build)
map=${MAP:-out/m2-$build/proceduralmap.1000.12345.289.map}
port=${PORT:-28975}
[ -f "$map" ] || die "no $map"
[ "$ORACLE" = scene ] || [ "$ORACLE" = moveorder ] || [ "$ORACLE" = convex ] || [ -f "$1" ] || die "no $1"
# proceduralmap.<size>.<seed>.<protocol>.map: the server must generate the same name to take it.
set -- "$(realpath -m "$1")" "$(realpath -m "$2")" $(basename "$map" | tr '.' ' ')
probes=$1 answers=$2 size=$4 seed=$5
bin=$(realpath -m "${TRUTH_BIN:-out/truth-bin/$build}")

built=$(dotnet build tools/truth/RsfTruth.csproj -c Release -nologo -v q \
  -p:RustManagedDir="$SERVER_DIR/RustDedicated_Data/Managed" -o "$bin" 2>&1)
echo "$built" | grep -E 'error|Build succeeded' | sort -u
echo "$built" | grep -q 'Build succeeded' && ! echo "$built" | grep -q ' error ' || die "dotnet build failed"

identity=rsf-physics
idir=$SERVER_DIR/server/$identity
mods=$SERVER_DIR/HarmonyMods
mkdir -p "$idir" "$mods" && cp "$map" "$idir/" && cp "$bin/RsfTruth.dll" "$mods/RsfTruth.dll" || die "deploy failed"
# SAVE=<.sav>: boot that save (save-loaded entities, e.g. the m2 save's trees, at prefab scale)
[ -z "${SAVE:-}" ] || cp "$SAVE" "$idir/$(basename "$map" .map).sav" || die "save deploy failed"
cleanup() {
  vanilla_stop
  rm -rf "$idir" "$mods/RsfTruth.dll"
}
trap cleanup EXIT INT TERM

rm -f "$answers" "$answers.done"
if [ "${ORACLE:-physics}" = mortar ]; then
  export RSF_MORTAR_IN="$probes" RSF_MORTAR_OUT="$answers"
elif [ "$ORACLE" = drop ]; then
  export RSF_DROP_IN="$probes" RSF_DROP_OUT="$answers"
  [ -n "${SCENE:-}" ] && export RSF_SCENE_OUT="$(realpath -m "$SCENE")"
elif [ "$ORACLE" = scene ]; then
  export RSF_SCENE_OUT="$answers"
elif [ "$ORACLE" = moveorder ]; then
  export RSF_MOVEORDER_OUT="$answers"
elif [ "$ORACLE" = convex ]; then
  export RSF_CONVEX_OUT="$answers"
elif [ "$ORACLE" = collpose ]; then
  export RSF_COLLPOSE_IN="$probes" RSF_COLLPOSE_OUT="$answers"
elif [ "$ORACLE" = live ]; then
  export RSF_LIVE_IN="$probes" RSF_LIVE_OUT="$answers"
else
  export RSF_PHYSICS_IN="$probes" RSF_PHYSICS_OUT="$answers"
fi
vanilla_start "$answers.server.log" \
  +server.identity $identity +server.seed "$seed" +server.worldsize "$size" +server.encryption 0 \
  +server.port "$port" +server.queryport $((port + 2)) +rcon.port $((port + 1))
unset RSF_PHYSICS_IN RSF_PHYSICS_OUT RSF_MORTAR_IN RSF_MORTAR_OUT RSF_DROP_IN RSF_DROP_OUT RSF_SCENE_OUT RSF_MOVEORDER_OUT RSF_COLLPOSE_IN RSF_COLLPOSE_OUT RSF_LIVE_IN RSF_LIVE_OUT RSF_CONVEX_OUT
vanilla_wait "${TIMEOUT:-1200}" test -f "$answers.done"
grep -a -m 10 -E '\[rsf-truth\]|Loading World|cached' "$answers.server.log"
[ -f "$answers.done" ] || die "no oracle answers within ${TIMEOUT:-1200}s; see $answers.server.log"
echo "--- $answers ($(stat -c %s "$answers") bytes)"
