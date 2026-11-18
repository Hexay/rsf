#!/usr/bin/env bash
# Vanilla 26139947 + Oxide built from source (net48, Mono) as a plugin-behaviour reference. Idempotent.
#   build.sh [step...]   steps: tools sources libs patcher patch rust compiler install verify (default: all)
# Recipe = this directory (our patcher console, patches to Oxide's sources); everything built, cloned or
# installed lands under $O (out/oxide-ref, gitignored). Never touches $VANILLA. Logs: $O/logs/<step>.log.
set -euo pipefail
T=$(cd "$(dirname "$0")" && pwd)
O=${OXIDE_REF_OUT:-$(cd "$T/../.." && pwd)/out/oxide-ref}
VANILLA=${VANILLA:-/srv/agents/work/rust-builds/26139947}
INST=$O/26139947
SRC=$O/src
STAGE=$O/stage/RustDedicated_Data/Managed
LOGS=$O/logs
FEED=$O/nuget/feed
# Trailing slash: csprojs concatenate $(NuGetPackageRoot)name, which inherits this verbatim.
export NUGET_PACKAGES=$O/nuget/packages/ DOTNET_CLI_TELEMETRY_OPTOUT=1 DOTNET_NOLOGO=1
mkdir -p "$LOGS" "$FEED"

# Oxide.Rust aa85087 = "Patch for October 22nd Rust update (2635.289.1)": its Rust.opj patches 26139947 with
# 869/870 hooks; c2a8eb7 (last 2635 commit) targets a later game build (BaseMountedWeapon etc. missing) and
# aborts. The others are each repo's master as of aa85087. Oxide.Compiler master = what Oxide.CSharp's
# downloader would fetch (".../Oxide.Compiler/master/").
PINS=(
  "Oxide.References b606b53"
  "Oxide.Common a9da442"
  "Oxide.Core 50d47c6"
  "Oxide.CSharp 8c599ee"
  "Oxide.MySql 611f50e"
  "Oxide.SQLite fbd3f8e"
  "Oxide.Unity 66958e6"
  "Oxide.Rust ${RUST_PIN:-aa85087}"
  "Oxide.Patcher 970cd28"
  "Oxide.Compiler fb1c738"
)
PATCHED=(Assembly-CSharp Facepunch.Console Facepunch.Network Facepunch.Rcon Facepunch.Sqlite Facepunch.UnityEngine Rust.Clans.Local)

say() { printf '%-9s %s\n' "$1" "$2"; }
fail() { say "$1" "FAILED (log: $2)"; tail -n 15 "$2"; exit 1; }
nb() { nice -n 10 dotnet "$@"; }

step_tools() {
  local t=$O/tools
  mkdir -p "$t" "$O/patcher-src"
  if [ ! -f "$t/ilrepack/tools/ILRepack.exe" ]; then
    curl -fsSL -o "$t/ilrepack.2.0.18.nupkg" https://api.nuget.org/v3-flatcontainer/ilrepack/2.0.18/ilrepack.2.0.18.nupkg
    mkdir -p "$t/ilrepack" && unzip -oq "$t/ilrepack.2.0.18.nupkg" -d "$t/ilrepack"
  fi
  cp "$T/ILRepack.runtimeconfig.json" "$t/ilrepack/tools/"
  cp "$T/ilrepack.sh" "$t/" && chmod +x "$t/ilrepack.sh"
  # nuget.config's feed path is relative to the config; the patcher's PatcherSrc is ../src/Oxide.Patcher/src.
  cp "$T/nuget.config" "$O/"
  cp "$T"/patcher/*.cs "$T"/patcher/*.csproj "$O/patcher-src/"
  say tools "ILRepack 2.0.18 under dotnet; recipe files copied to $O"
}

step_sources() {
  local repo commit dir patch
  for pin in "${PINS[@]}"; do
    read -r repo commit <<<"$pin"
    dir=$SRC/$repo
    [ -d "$dir/.git" ] || git clone -q --filter=blob:none --no-checkout "https://github.com/OxideMod/$repo.git" "$dir"
    git -C "$dir" cat-file -e "$commit^{commit}" 2>/dev/null || git -C "$dir" fetch -q origin
    # Local branch "master" so the csprojs' `git name-rev` stamps GitBranch=master like upstream CI.
    git -C "$dir" checkout -q --force -B master "$commit"
    git -C "$dir" clean -fdxq
    for patch in "$T/patches/$repo.patch" "$T/patches/$repo".*.patch; do
      [ -f "$patch" ] && git -C "$dir" apply "$patch"
    done
  done
  say sources "$(printf '%s ' "${PINS[@]}" | tr -s ' ')"
}

# build_lib <repo> <tfms>: build + pack, publish the nupkg to the local feed, drop the stale extracted copy.
build_lib() {
  local repo=$1 tfms=$2 log=$LOGS/$1.log id
  id=$(echo "$repo" | tr '[:upper:]' '[:lower:]')
  rm -rf "$NUGET_PACKAGES/$id" "$SRC/$repo/src/bin" "$SRC/$repo/src/obj"
  nb build "$SRC/$repo/src/$repo.csproj" -c Release -m:2 -nologo -v:m \
    "-p:TargetFrameworks=\"$tfms\"" "-p:RestoreConfigFile=$O/nuget.config" \
    "-p:Merger=$O/tools/ilrepack.sh" "-p:ILRepackExe=$O/tools/ilrepack.sh" >"$log" 2>&1 || fail "$repo" "$log"
  cp "$SRC/$repo/src/bin/Release/$repo".*.nupkg "$FEED/"
  rm -rf "$NUGET_PACKAGES/$id"
  say "$repo" "ok ($tfms)"
}

step_libs() {
  # ILRepack copies file modes through Mono.Posix off Windows; the helper is Oxide.References' own copy.
  cp "$SRC/Oxide.References/src/Dependencies/any/x64/libMonoPosixHelper.so" "$O/tools/ilrepack/tools/"
  # Oxide.Unity is net35-only upstream, so its dependency chain also builds net35.
  build_lib Oxide.References "net35;net48"
  build_lib Oxide.Common "net35;net48"
  build_lib Oxide.Core "net35;net48"
  build_lib Oxide.CSharp net48
  # Its pack step bundles MySql.Data's net40/net45 libs, which only a net4x<48 restore would fetch.
  local my=$NUGET_PACKAGES/mysql.data/6.9.12
  if [ ! -d "$my/lib/net40" ]; then
    mkdir -p "$my" && curl -fsSL https://api.nuget.org/v3-flatcontainer/mysql.data/6.9.12/mysql.data.6.9.12.nupkg -o "$my/pkg.zip"
    unzip -oq "$my/pkg.zip" -d "$my" && rm "$my/pkg.zip"
  fi
  build_lib Oxide.MySql net48
  build_lib Oxide.SQLite net48
  build_lib Oxide.Unity net35
}

step_patcher() {
  local log=$LOGS/patcher.log
  nb build "$O/patcher-src/OxidePatcher.csproj" -c Release -m:2 -nologo -v:q -o "$O/patcher-bin" \
    "-p:RestoreConfigFile=$O/nuget.config" >"$log" 2>&1 || fail patcher "$log"
  say patcher "ok"
}

lib_dll() { echo "$SRC/$1/src/bin/Release/$2/$1.dll"; }

# Steam.ps1 flow: fresh Managed + the Oxide package DLLs, then `OxidePatcher -c -p <Managed> Rust.opj`.
step_patch() {
  rm -rf "$O/stage" && mkdir -p "$(dirname "$STAGE")"
  cp -a --reflink=auto "$VANILLA/RustDedicated_Data/Managed" "$STAGE"
  for r in Oxide.References Oxide.Common Oxide.Core Oxide.CSharp Oxide.MySql Oxide.SQLite; do cp "$(lib_dll $r net48)" "$STAGE/"; done
  cp "$(lib_dll Oxide.Unity net35)" "$STAGE/"
  local rc=0
  (cd "$STAGE" && dotnet "$O/patcher-bin/OxidePatcher.dll" "$SRC/Oxide.Rust/resources/Rust.opj" "$STAGE" \
    "$STAGE/Oxide.Core.dll" "$LOGS/patch.log") >"$LOGS/patch-summary.txt" 2>&1 || rc=$?
  while read -r line; do say patch "$line"; done < <(head -n 20 "$LOGS/patch-summary.txt")
  [ $rc -eq 0 ] || [ $rc -eq 3 ] || fail patch "$LOGS/patch-summary.txt"
}

step_rust() {
  local log=$LOGS/Oxide.Rust.log dep=$SRC/Oxide.Rust/src/Dependencies
  rm -rf "$NUGET_PACKAGES/oxide.rust" "$dep" "$SRC/Oxide.Rust/src/bin" "$SRC/Oxide.Rust/src/obj"
  mkdir -p "$dep" && ln -s "$O/stage" "$dep/linux"
  # BCL-only view of Managed for FrameworkPathOverride; game assemblies stay ordinary copy-local references.
  local bcl=$O/stage/bcl f
  rm -rf "$bcl" && mkdir -p "$bcl"
  for f in "$STAGE"/mscorlib.dll "$STAGE"/netstandard.dll "$STAGE"/System*.dll; do ln -s "$f" "$bcl/"; done
  # SteamCommand=true (patches/Oxide.Rust.patch) no-ops Game.targets' BeforeBuild (pwsh Steam.ps1: download,
  # patch); an empty ReferencesOverride keeps its unquoted regex off the sh line. AfterBuild assembles bin/Bundle.
  # FrameworkPathOverride: compile against the game's Unity BCL (its mscorlib has ReadOnlySpan; the net48
  # reference mscorlib, which otherwise wins over the csproj's mscorlib HintPath, does not); the game's
  # assemblies are netstandard 2.1-based, so its netstandard.dll joins the implicit references.
  nb build "$SRC/Oxide.Rust/src/Oxide.Rust.csproj" -c Release -m:2 -nologo -v:m -p:GamePlatform=linux \
    -p:SteamCommand=true -p:ReferencesOverride= -p:EnableFrameworkPathOverride=true "-p:FrameworkPathOverride=$O/stage/bcl" \
    '-p:AdditionalExplicitAssemblyReferences="System.Core;netstandard"' \
    "-p:RestoreConfigFile=$O/nuget.config" >"$log" 2>&1 || fail Oxide.Rust "$log"
  say Oxide.Rust "ok -> src/Oxide.Rust/src/bin/Bundle"
}

step_compiler() {
  local log=$LOGS/Oxide.Compiler.log out=$SRC/Oxide.Compiler/src/bin/Release/net7.0/linux-x64/publish
  nb publish "$SRC/Oxide.Compiler/src/Oxide.Compiler.csproj" -c Release -r linux-x64 -m:2 -nologo -v:m \
    -p:Version=1.0.0 "-p:RestoreConfigFile=$O/nuget.config" >"$log" 2>&1 || fail Oxide.Compiler "$log"
  [ -x "$out/Oxide.Compiler" ] || fail Oxide.Compiler "$log"
  say compiler "ok (net7.0 linux-x64 single file)"
}

step_install() {
  local bundle
  bundle=$(echo "$SRC"/Oxide.Rust/src/bin/Bundle/*/RustDedicated_Data/Managed)
  [ -d "$bundle" ] || { say install "no bundle at $bundle"; exit 1; }
  [ -d "$INST" ] || cp -a --reflink=always "$VANILLA" "$INST"
  rm -rf "$INST/RustDedicated_Data/Managed"
  cp -a --reflink=always "$VANILLA/RustDedicated_Data/Managed" "$INST/RustDedicated_Data/Managed"
  cp -a "$bundle/." "$INST/RustDedicated_Data/Managed/"
  install -m 755 "$SRC/Oxide.Compiler/src/bin/Release/net7.0/linux-x64/publish/Oxide.Compiler" "$INST/Oxide.Compiler"
  mkdir -p "$INST/oxide/plugins"
  say install "$(find "$bundle" -type f | wc -l) files from bundle + Oxide.Compiler -> $INST"
}

step_verify() {
  dotnet "$O/patcher-bin/OxidePatcher.dll" --verify "$INST/RustDedicated_Data/Managed" >"$LOGS/verify.txt" 2>&1 \
    || fail verify "$LOGS/verify.txt"
  while read -r line; do say verify "$line"; done <"$LOGS/verify.txt"
}

steps=("$@")
[ ${#steps[@]} -gt 0 ] || steps=(tools sources libs patcher patch rust compiler install verify)
[ "$(df --output=avail -BG /srv/agents/work | tail -1 | tr -dc 0-9)" -gt 5 ] || { say preflight "less than 5 GB free"; exit 1; }
for s in "${steps[@]}"; do "step_$s"; done
