#!/usr/bin/env bash
# tools/locked.sh's lock order (header: build → heavy) on a toy root with a stub disk-guard; sourced by
# tools/wave-tools-test.sh (needs its $wt, $d, check). No real lock taken.
k=$d-lockorder
rm -rf "${k:?}" && mkdir -p "$k/tools" "$k/out" || exit 2
cp "$wt/tools/locked.sh" "$wt/tools/lock-lib.sh" "$wt/tools/out-check.sh" "$k/tools/"
printf '#!/bin/sh\nexit 0\n' >"$k/tools/disk-guard.sh"
chmod +x "$k/tools/disk-guard.sh"
lk() { (cd "$k" && env -u RSF_HELD_LOCKS LOCK_REPORT_S=600 "$k/tools/locked.sh" "$@"); }
L=$k/tools/locked.sh
check "lock order: build then heavy runs (rustc-wrap's nesting)" 0 lk build "$L" heavy true
check "lock order: heavy then build refused (78)" 78 lk heavy "$L" build true
check "lock order: heavy then gate refused (78)" 78 lk heavy "$L" gate true
check "lock order: the refusal names the rule" 0 grep -q 'order is build → heavy' <(lk heavy "$L" build true 2>&1)
check "lock order: build, heavy, build again re-enters" 0 lk build "$L" heavy "$L" build true
check "lock order: heavy re-enters heavy" 0 lk heavy "$L" heavy true
check "lock order: a holder exports its locks" 0 sh -c '[ "$(cd "$1" && env -u RSF_HELD_LOCKS "$2" build "$2" heavy sh -c "echo \$RSF_HELD_LOCKS")" = "build heavy" ]' _ "$k" "$L"
