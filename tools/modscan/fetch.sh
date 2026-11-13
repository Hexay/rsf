#!/usr/bin/env bash
# Fetches modscan inputs into out/modscan/ (third-party code: never commit it).
#   src/oxide/*.cs          top 50 Rust plugins on umod.org by downloads (top50.tsv = rank, name, url, downloads)
#   src/harmony/<grp>__<m>/ Harmony sample: vanilla HarmonyMods + Oxide-hosted Harmony plugins (public GitHub)
#   ref/                    Oxide.Rust release DLLs + Rust.opj (hook definitions)
#   src/oxide-top<N>/*.cs   with TOP=<N> (≠ 50): the top N instead, only the plugins (resumable)
# Sequential, 1 s between requests. Usage: [TOP=200] tools/modscan/fetch.sh [oxide-release-tag]
set -euo pipefail
O=out/modscan; S=$O/src; H=$S/harmony-repos
TAG=${1:-2.0.7900}
TOP=${TOP:-50}
P=$S/oxide; [ "$TOP" != 50 ] && P=$S/oxide-top$TOP
UA="Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Safari/537.36"
mkdir -p "$P" "$H" "$O/ref"

get() { curl -sfL --retry 6 --retry-delay 20 -A "$UA" "$@"; sleep 1; }  # umod answers 429 when rushed

pages=$(( TOP * 12 / 100 + 1 ))  # 10 per page; a few entries are not downloadable
for p in $(seq 1 "$pages"); do
  [ -s "$O/page$p.json" ] && [ "$TOP" != 50 ] && continue
  get "https://umod.org/plugins/search.json?query=&page=$p&sort=downloads&sortdir=desc&categories%5B%5D=rust" > "$O/page$p.json"
done
python3 -I - "$O" "$TOP" "$pages" <<'EOF'
import json, sys
o, top, pages = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
rows = [x for p in range(1, pages + 1) for x in json.load(open(f'{o}/page{p}.json'))['data'] if x['distribution'] == 'download'][:top]
with open(f'{o}/top{top}.tsv', 'w') as f:
    for i, r in enumerate(rows):
        f.write(f"{i+1}\t{r['name']}\t{r['download_url']}\t{r['downloads']}\t{r['latest_release_at']}\n")
EOF
while IFS=$'\t' read -r _ name url _ _; do
  [ "$TOP" != 50 ] && [ -s "$P/$name.cs" ] && continue
  get -o "$P/$name.cs" "$url" || echo "FAIL $name (umod rate-limits: rerun later)"
done < "$O/top$TOP.tsv"
[ "$TOP" != 50 ] && { echo "plugins: $(ls "$P" | wc -l) in $P"; exit 0; }

get -o "$O/ref/oxide.zip" "https://github.com/OxideMod/Oxide.Rust/releases/download/$TAG/Oxide.Rust-linux.zip"
unzip -qjo "$O/ref/oxide.zip" 'RustDedicated_Data/Managed/Oxide.*.dll' -d "$O/ref/oxide"
get -o "$O/ref/Rust.opj" "https://raw.githubusercontent.com/OxideMod/Oxide.Rust/$TAG/resources/Rust.opj"

for r in Facepunch/Rust.HarmonyMods Eoin-McCartan/Rust.HarmonyMods txnitxnichopper/Rust-Server-Metrics \
         Kaidoz/Rust-NoSteam Morgyn/ZeroPopFPSLimit hammzat/HarmonyCustomGenerator Eoin-McCartan/Rust.Harmony.Loot \
         bmgjet/OpenNexus Bad3r/rust-server Remod-org/Auxide Grimm530/HarmonyMods; do
  dst="$H/${r//\//__}"
  [ -d "$dst" ] && continue
  git clone -q --depth 1 --filter=blob:none --no-checkout "https://github.com/$r.git" "$dst"
  git -C "$dst" sparse-checkout set --no-cone '*.cs' 'README*' 'LICENSE*' >/dev/null
  git -C "$dst" checkout -q
done

M=$S/harmony; rm -rf "$M"
copy() { # <mod-dir-name> <src-dir-or-file>...: flattens *.cs, skipping build output and assembly stubs
  local dst="$M/$1"; shift; mkdir -p "$dst"
  for s in "$@"; do
    find "$s" -name '*.cs' -not -path '*/obj/*' -not -path '*/bin/*' -not -iname 'AssemblyInfo.cs' -not -ipath '*stub*' -print0 |
      while IFS= read -r -d '' f; do rel=${f#"$s"}; rel=${rel#/}; cp "$f" "$dst/$(echo "${rel:-$(basename "$f")}" | tr '/' '_')"; done
  done
}
FP=$H/Facepunch__Rust.HarmonyMods/Rust.HarmonyMods
copy vanilla__Facepunch.GatherManager "$FP/Facepunch.Harmony.GatherManager" "$FP/Facepunch.Harmony.Weaver"
copy vanilla__RustServerMetrics "$H/txnitxnichopper__Rust-Server-Metrics"
copy vanilla__NoSteam "$H/Kaidoz__Rust-NoSteam"
copy vanilla__ZeroPopFPSLimit "$H/Morgyn__ZeroPopFPSLimit"
copy vanilla__CustomGenerator "$H/hammzat__HarmonyCustomGenerator"
copy vanilla__HarmonyLoot "$H/Eoin-McCartan__Rust.Harmony.Loot"
copy vanilla__OpenNexus "$H/bmgjet__OpenNexus"
copy vanilla__Ipv4Only "$H/Bad3r__rust-server/harmony/Ipv4Only.cs"
copy vanilla__Auxide "$H/Remod-org__Auxide"
# Grimm530's collection: only its small (<=3 source files) single-purpose mods, so one author doesn't dominate.
for m in HideAdminActions PlayerDLCAPI TimedExecute BuriedItemsFix DiscordLinks NoGibs NoInterference SafeDeepSeaWipe \
         Spawns TranslationAPI UnlockTier1 Vanish AdminAlias InfiniteVendingStock InstantBarrel LivemapBridge \
         NoActiveItemDrop RaidRustPlus SafeZonePVE SmeltingSpeed; do
  copy "vanilla__grimm.$m" "$H/Grimm530__HarmonyMods/$m"
done
for f in "$H"/Eoin-McCartan__Rust.HarmonyMods/*.cs; do copy "oxidehosted__$(basename "$f" .cs)" "$f"; done
echo "plugins: $(ls "$S/oxide" | wc -l)  harmony mods: $(ls "$M" | wc -l)"
