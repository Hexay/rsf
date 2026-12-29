#!/bin/sh
# Linux port of tools/tap-run.ps1: builds tools/tap against the install, deploys it, boots the
# server, records every game packet for SECONDS after startup, copies the capture to OUT and
# undeploys. RELAY=1 (default) enables the RustRelay fake spectator, so the capture holds real
# traffic with no client connected. See docs/net/TAP.md. RCON_PASSWORD=<pw> enables web RCON
# on PORT+1 (the console: botfarm's rcon.rs).
# usage (env, all optional): SERVER_DIR CAPTURE_SECONDS=120 MAX_MB=256 RELAY=1 TIMEOUT=1500 STOP_FILE
#   BOOT_TIMEOUT=600 (with SAVE/MAP: fail when "Server startup complete" is later; 0 = off)
#   SEED=1 SIZE=1000 SAVE=<map-sav .sav, .map beside it> | MAP=<cached .map, fresh world>
#   OUT=out/tap/<build> IDENTITY=rsf-tap
#   PORT=28945 (rcon +1, query +2) MODERATORS/OWNERS=<comma SteamIDs> LOOPBACK_AUTH=1 SERVER_ARGS="+<convar> <v> …"
#   PROBES=<probes.toml> (function probes -> probe.jsonl, docs/net/PROBES.md)
#   tools/tap-run.sh   (from the checkout root)
. tools/vanilla-lib.sh
vanilla_check_idle
build=$(vanilla_build)
seconds=${CAPTURE_SECONDS:-120}
seed=${SEED:-1}
size=${SIZE:-1000}
port=${PORT:-28945}
identity=${IDENTITY:-rsf-tap}
relay=${RELAY:-1}
timeout=${TIMEOUT:-1500}
dest=${OUT:-out/tap/$build}
mkdir -p "$dest" || exit 1
dest=$(realpath "$dest")
# A stale done.json would pass the success check below.
find "$dest" -maxdepth 1 -type f -delete
# TAP_BIN: a worktree's own output dir; msbuild skips the copy when the shared one holds a newer
# DLL from another checkout, which then gets deployed instead of this checkout's.
bin=$(realpath -m "${TAP_BIN:-out/tap-bin/$build}")

mods=$SERVER_DIR/HarmonyMods
tapdir=$mods/rsf-tap
idir=$SERVER_DIR/server/$identity
rm -rf "$tapdir" "$idir"
# Per install: the mod binds to the game's network members directly. Locked: botfarm lanes on
# install clones build into the same $bin and tools/tap/obj at once. `9>&-`: dotnet's build server
# (VBCSCompiler) outlives the build and would keep the lock held.
mkdir -p "$(dirname "$bin")" "$mods"
(
  flock 9
  dotnet build tools/tap/RsfTap.csproj -c Release -nologo -v q \
    -p:RustManagedDir="$SERVER_DIR/RustDedicated_Data/Managed" -o "$bin" 9>&- | grep -E 'error|Build succeeded' || exit 1
  cp "$bin/RsfTap.dll" "$mods/RsfTap.dll"
) 9>"$bin.lock" || die "dotnet build or deploy failed"
[ -n "$STOP_FILE" ] && rm -f "$STOP_FILE"
cleanup() {
  vanilla_stop
  [ -d "$tapdir" ] && find "$tapdir" -maxdepth 1 -type f -exec cp {} "$dest/" \;
  # KEEP_NAVMESH=1: the end save's <save>.navmesh (rsf-nav's input)
  [ -n "$KEEP_NAVMESH" ] && find "$idir" -maxdepth 1 -name '*.navmesh' -exec cp {} "$dest/" \;
  # The install is shared with other captures; leave nothing of ours behind.
  rm -rf "$idir" "$tapdir" "$mods/RsfTap.dll"
}
trap cleanup EXIT INT TERM

if [ "$relay" = 1 ]; then
  # Read by `relay.cfg_reload` (Bootstrap): no URL/token, so only the fake player is created.
  mkdir -p "$idir/cfg"
  cat >"$idir/cfg/relay_cfg.json" <<'EOF'
{"Enabled":true,"ServerUrl":"","AuthToken":null,"EncryptPackets":false,"FakePlayer":true,"RPCFilterMode":1,"RPCWhitelist":[],"EnableVoiceData":false,"EnableConsoleData":false,"AutoReconnect":false,"MaxReconnectsInWindow":5,"ReconnectWindowMinutes":30,"ReconnectDelaySeconds":5}
EOF
fi
if [ -n "$MODERATORS$OWNERS" ]; then
  mkdir -p "$idir/cfg"
  {
    for id in $(echo "$MODERATORS" | tr ',' ' '); do echo "moderatorid $id \"rsf\" \"tap session\""; done
    for id in $(echo "$OWNERS" | tr ',' ' '); do echo "ownerid $id \"rsf\" \"tap session\""; done
  } >"$idir/cfg/users.cfg"
fi
if [ -n "$SAVE" ]; then
  # SaveRestore.Load reads World.SaveFileName from the identity; the .map beside it is reused.
  base=proceduralmap.$size.$seed.289
  mkdir -p "$idir" && cp "$SAVE" "$idir/$base.sav" && cp "$(dirname "$SAVE")/$base.map" "$idir/$base.map" ||
    die "copy $SAVE (and its .map) failed"
  # Det boots: vanilla loads <save>.navmesh (the start frame's navmesh of an earlier det boot of
  # this build, .sav and .map) instead of building it; the first boot saves it (DetNav.SaveCache).
  if [ -n "$RSF_DETERMINISM" ] && [ "$RSF_DET_PASSIVE" != 1 ] && [ "${NAVCACHE:-1}" = 1 ]; then
    navcache=$SAVE.navmesh
    navkey="$build $(cat "$idir/$base.sav" "$idir/$base.map" | sha256sum | cut -c1-32)"
    if [ "$(cat "$navcache.key" 2>/dev/null)" = "$navkey" ] && cp "$navcache" "$idir/$base.navmesh"; then
      echo "navmesh cache: $navcache"
    else
      export RSF_DET_NAVCACHE=save
    fi
  fi
elif [ -n "$MAP" ]; then
  # A fresh world from a cached .map (World.Cached, as ours always boots), no save.
  mkdir -p "$idir" && cp "$MAP" "$idir/proceduralmap.$size.$seed.289.map" || die "copy $MAP failed"
fi

set -- +server.identity "$identity" +server.seed "$seed" +server.worldsize "$size" +server.encryption 0 \
  +server.port "$port" +rcon.port $((port + 1)) +server.queryport $((port + 2))
# Every bot connects from 127.0.0.1; vanilla allows 5 connections per IP.
[ -n "$LOOPBACK_AUTH" ] && set -- "$@" +rsf.loopbackauth 1 +server.maxconnectionsperip 64
[ -n "$RCON_PASSWORD" ] && set -- "$@" +rcon.web 1 +rcon.password "$RCON_PASSWORD"
# det: Rust+ registers over HTTP for a fresh app.serverid each run (replicated to every client); ours has none
[ -n "$RSF_DETERMINISM" ] && set -- "$@" +app.port -1
# SERVER_ARGS: more `+convar value` pairs, word-split (det-record CONVARS)
[ -n "$SERVER_ARGS" ] && set -- "$@" $SERVER_ARGS
export RSF_TAP=1 RSF_TAP_SECONDS="$seconds" RSF_TAP_MAX_MB="${MAX_MB:-256}" RSF_TAP_RELAY="$relay"
# The server runs from SERVER_DIR, so the config path must be absolute.
if [ -n "$PROBES" ]; then
  RSF_PROBES=$(realpath "$PROBES") || die "no probe config $PROBES"
  armed=$(tools/probe-check.sh "$RSF_PROBES" "$SERVER_DIR") || die "probe config $PROBES rejected"
  export RSF_PROBES
fi
vanilla_start "$dest/server.log" "$@"
unset RSF_TAP RSF_TAP_SECONDS RSF_TAP_MAX_MB RSF_TAP_RELAY RSF_PROBES

stopped=
deadline=$(($(date +%s) + timeout))
# Boot watchdog for a cached world (SAVE/MAP: no procgen): a boot past BOOT_TIMEOUT is a stalled
# machine, not a slow world (11-19: a doors det boot crawled 6,592 s under memory thrash).
boot_timeout=${BOOT_TIMEOUT:-600}
boot_by=
[ -n "$SAVE$MAP" ] && [ "$boot_timeout" != 0 ] && boot_by=$(($(date +%s) + boot_timeout))
while [ ! -f "$tapdir/done.json" ] && vanilla_running && [ "$(date +%s)" -lt "$deadline" ]; do
  if [ -n "$STOP_FILE" ] && [ -f "$STOP_FILE" ]; then stopped=1; sleep 2; break; fi
  if [ -n "${armed:-}" ] && grep -aqs 'Server startup complete' "$dest/server.log"; then
    grep -aqs "probes: $armed methods patched" "$dest/server.log" || die "vanilla did not arm all $armed probed methods; see $dest/server.log"
    armed=
  fi
  if [ -n "$boot_by" ]; then
    if grep -aqs 'Server startup complete' "$dest/server.log"; then
      boot_by=
    elif [ "$(date +%s)" -ge "$boot_by" ]; then
      die "vanilla not started within ${boot_timeout}s (BOOT_TIMEOUT; 0 = off); see $dest/server.log"
    fi
  fi
  sleep 1
done
# before cleanup stops it: a server gone on its own (a port bind failure shuts it down) is not a timeout
exited=
[ -f "$tapdir/done.json" ] || [ -n "$stopped" ] || vanilla_running || exited=1
cleanup
trap - EXIT INT TERM
# a fresh world (MAP, no SAVE) has no cache path: boot.navmesh stays in $dest
if [ "$RSF_DET_NAVCACHE" = save ] && [ -n "${navcache:-}" ] && [ -f "$dest/boot.navmesh" ]; then
  mv "$dest/boot.navmesh" "$navcache.$$" && mv "$navcache.$$" "$navcache" && echo "$navkey" >"$navcache.key" &&
    echo "navmesh cache saved: $navcache"
fi

echo "--- [rsf-tap] / [RustRelay] log lines"
grep -a '\[rsf-tap\]\|\[RustRelay\]' "$dest/server.log" | head -n 12
if [ -n "$stopped" ]; then
  echo "--- stopped early by $STOP_FILE"
elif [ ! -f "$dest/done.json" ] && [ -n "$exited" ]; then
  die "vanilla exited before the capture finished; see $dest/server.log"
elif [ ! -f "$dest/done.json" ]; then
  die "capture did not finish within ${timeout}s; see $dest/server.log"
fi
echo "--- $dest"
for f in "$dest"/*; do [ -f "$f" ] && printf '%-18s %14s bytes\n' "$(basename "$f")" "$(stat -c %s "$f")"; done
[ -f "$dest/done.json" ] && cat "$dest/done.json"
exit 0
