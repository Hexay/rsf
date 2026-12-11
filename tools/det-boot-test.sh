#!/usr/bin/env bash
# tools/det-boot.sh select/expand on toy entry tomls. Sourced by tools/wave-tools-test.sh (needs $d, $wt, check).
b=$d-detboot
rm -rf "${b:?}" && mkdir -p "$b" || exit 2
# toml <name> <world> [floor]
toml() { printf '[replay.det]\nframes = 9\n"world.sav" = "%s"\n%s' "$2" "${3:+min_det_prefix = $3
}" >"$b/$1.toml"; }
db() { DET_BOOT_REGRESS=$b "$wt/tools/det-boot.sh" "$@" 2>/dev/null | paste -sd' ' -; }
toml big-a W1 0; toml big-b W1 5; toml det-boot-W1 W1
toml q-a W2 31; toml q-b W2; toml det-boot-W2 W2
toml lone W3 0
echo x >"$b/notdet.toml"
check "det-boot: frames is BOOT_FRAMES (32)" 0 test "$(db frames)" = 32
check "det-boot: worlds under 32 A/B only their det-boot entry (a missing floor counts 0); no det-boot, all" 0 \
  test "$(db select)" = "det-boot-W1 det-boot-W2 lone"
toml q-b W2 32
check "det-boot: ... the least floor counts (31 < 32 keeps det-boot only)" 0 test "$(db select)" = "det-boot-W1 det-boot-W2 lone"
toml q-a W2 32
check "det-boot: a world at 32 or over A/Bs all its entries, det-boot too" 0 test "$(db select)" = "det-boot-W1 det-boot-W2 lone q-a q-b"
check "det-boot: select names each skipping world on stderr" 0 bash -c "DET_BOOT_REGRESS='$b' '$wt/tools/det-boot.sh' select 2>&1 >/dev/null | grep -qx 'det-boot: world W1: floor 0 < 32, det-boot-W1 for its 2 entries'"
check "det-boot: expand adds a det-boot entry's world" 0 test "$(db expand lone,det-boot-W1)" = "big-a,big-b,det-boot-W1,lone"
check "det-boot: expand of a list without det-boot entries is that list" 0 test "$(db expand q-a,lone)" = "lone,q-a"
check "det-boot: expand of an empty list is empty" 0 test -z "$(db expand '')"
check "det-boot: expand needs its list (usage 2)" 2 env DET_BOOT_REGRESS="$b" "$wt/tools/det-boot.sh" expand
