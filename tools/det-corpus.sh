#!/bin/bash
# Records data/det/corpus.txt's scenarios with tools/det-record.sh into out/det/scen/<name>/, skipping
# ones already recorded. usage (from the checkout root, backgrounded): tools/locked.sh vanilla tools/det-corpus.sh [name…]
set -u
D=out/det/scen
export TAP_BIN=${TAP_BIN:-out/tap-bin/fix-det} PORT=${PORT:-29320}
mkdir -p $D/scripts
want=" $* "
fail=0
while read -r name area script frames; do
  [[ -z "$name" || "$name" == \#* ]] && continue
  [ $# -eq 0 ] || [[ "$want" == *" $name "* ]] || continue
  [ -e $D/$name/det-meta.json ] && { echo "$name: recorded"; continue; }
  [ -e $D/$name ] && { echo "$name: partial dir, remove with tools/rm-out.sh"; fail=1; continue; }
  if [ "$script" = - ]; then
    SCENARIO=data/det/$name.scenario.txt BOTS= OUT=$D/$name FRAMES=$frames tools/det-record.sh
  else
    bot=$D/scripts/$name.txt
    printf 'teleport -256 440\nwait 2000\n' >$bot
    cat data/repro/$script.txt >>$bot
    scen=data/det/$name.scenario.txt
    [ -f "$scen" ] || scen=data/det/base.scenario.txt
    SCENARIO=$scen BOTS=$bot OUT=$D/$name FRAMES=$frames tools/det-record.sh
  fi
  rc=$?
  echo "$name ($area): rc=$rc"
  [ $rc -eq 0 ] || fail=1
done <data/det/corpus.txt
exit $fail
