#!/usr/bin/env bash
# Writes the missing rsre packets (out/packets/26139947/<fn>.json) of the fns in FNS_FILE, which
# `replay probes-gen --vectors` needs one per fn (probes_vectors.rs), and drops from FNS_FILE the fns rsre
# can't packet, listing them in FAILED_FILE. Run inside the checkout. Callers: passive-probes.sh, autoprobe.sh.
# usage: tools/packets-ensure.sh FNS_FILE FAILED_FILE
fns=$1
failed=$2
packets=out/packets/26139947
dll=tools/rsre/bin/Release/net9.0/rsre.dll
[ -f "$dll" ] || { echo "packets-ensure: no $dll (task rsre:build)" >&2; exit 1; }
: > "$failed"
rsre() { DOTNET_ROLL_FORWARD=Major dotnet "$dll" packet 26139947 "$(IFS=,; echo "$*")" > /dev/null 2>&1; }
# a batch stops at its first unresolvable fn: halve a failed batch down to the fns that fail alone
batch() {
  local todo=() f
  for f in "$@"; do [ -f "$packets/$f.json" ] || todo+=("$f"); done
  [ ${#todo[@]} = 0 ] && return
  rsre "${todo[@]}" && return
  if [ ${#todo[@]} = 1 ]; then echo "${todo[0]}" >> "$failed"; return; fi
  local h=$((${#todo[@]} / 2))
  batch "${todo[@]:0:h}"
  batch "${todo[@]:h}"
}
mapfile -t missing < <(while read -r f; do [ -f "$packets/$f.json" ] || echo "$f"; done < "$fns")
echo "packets-ensure: ${#missing[@]} packets to write"
for ((i = 0; i < ${#missing[@]}; i += 200)); do batch "${missing[@]:i:200}"; done
if [ -s "$failed" ]; then
  echo "packets-ensure: $(wc -l < "$failed") fns rsre can't packet, left out ($failed)"
  grep -vxF -f "$failed" "$fns" > "$fns.ok"
  mv "$fns.ok" "$fns"
fi
