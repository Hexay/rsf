#!/usr/bin/env bash
# Boot-contract det entries: det-boot-<world> is a det run of BOOT_FRAMES frames on a world's boot save, judged on
# its frame-0 start list and frame-BOOT_FRAMES end save (docs/net/replay/DET.md § Boot entries).
# usage: tools/det-boot.sh frames             the frames to record a det-boot entry with (det-record.sh FRAMES=)
#        tools/det-boot.sh select             the det entries ship --det A/Bs: per world (its toml's world.sav
#                                             hash), only its det-boot entry while the world's floor (least
#                                             min_det_prefix of its other entries, none = 0) is under BOOT_FRAMES,
#                                             else all of them; a world without a det-boot entry, all
#        tools/det-boot.sh expand <e1,e2,…>   an AB-Entries changed list with each det-boot entry's world added
# env DET_BOOT_REGRESS: the entry tomls' dir (default data/regress). Notes go to stderr.
set -uo pipefail
BOOT_FRAMES=32
dir=${DET_BOOT_REGRESS:-data/regress}

# `<entry> <world hash> <floor|->` per det entry
worlds() {
  local f
  for f in $(grep -l '^\[replay\.det\]' "$dir"/*.toml 2>/dev/null); do
    awk -v e="$(basename "$f" .toml)" '
      /^"world\.sav" *=/ && !w { split($0, q, "\""); w = q[4] }
      /^min_det_prefix *=/ { p = $3 }
      END { print e, (w == "" ? "-" : w), (p == "" ? "-" : p) }' "$f"
  done
}

case ${1:-} in
frames) echo "$BOOT_FRAMES" ;;
select)
  worlds | awk -v bf="$BOOT_FRAMES" '
    { w[$1] = $2; if ($1 ~ /^det-boot-/) boot[$2] = $1; else { n[$2]++; f = ($3 == "-" ? 0 : $3) + 0; if (!($2 in lo) || f < lo[$2]) lo[$2] = f } }
    END {
      for (e in w) {
        h = w[e]; b = boot[h]
        if (b != "" && h in lo && lo[h] < bf) { if (e == b) { print e; printf "det-boot: world %.12s: floor %d < %d, %s for its %d entries\n", h, lo[h], bf, b, n[h] > "/dev/stderr" } }
        else print e
      }
    }' | sort
  ;;
expand)
  [ $# = 2 ] || { sed -n '9p' "$0" >&2; exit 2; }
  worlds | awk -v list="$2" '
    BEGIN { m = split(list, l, ","); for (i = 1; i <= m; i++) if (l[i] != "") want[l[i]] = 1 }
    { w[$1] = $2 }
    END {
      for (e in want) if (e ~ /^det-boot-/ && e in w) bw[w[e]] = 1
      for (e in w) if (w[e] in bw) want[e] = 1
      for (e in want) print e
    }' | sort | paste -sd, -
  ;;
*) sed -n '4,10p' "$0" >&2; exit 2 ;;
esac
