# Sourced by tools/locked.sh (gate class, rule in its header) and tools/regress-run.sh. No side effects.
LOCK_SMALL_MAX=12 LOCK_MED_MAX=100

# regress_names <regress run args…>: how many entries the run names (0 = every entry).
regress_names() {
  local x n=0 skip=
  for x in "$@"; do
    if [ -n "$skip" ]; then skip=; continue; fi
    case $x in
      --accept | -j | --keep | --timeout | --quick | --canary) skip=1 ;;
      -*) ;;
      *) n=$((n + 1)) ;;
    esac
  done
  echo "$n"
}

# bare <cmd…>: the command without its nice/env prefixes, in array `c`
bare() {
  c=("$@")
  while :; do
    case ${c[0]:-} in
      nice) c=("${c[@]:1}"); [ "${c[0]:-}" = -n ] && c=("${c[@]:2}") ;;
      env) c=("${c[@]:1}"); while [[ ${c[0]:-} == *=* ]]; do c=("${c[@]:1}"); done ;;
      *) break ;;
    esac
  done
}

# small_lane <class> <cmd…>: true for the commands the small gate slot may run (small or med class): ab-bytes.sh, det-twice.sh
# (they cap their -j at LOCK_GATE_JMAX there), `replay regress run|pin` and `task regress -- …` (lane2_cmd caps their -j),
# and a `small 1` one-vanilla `botfarm --run` capture (its own cap: 2 replays, tools/botfarm/src/farm.rs REPLAY_SLOTS)
small_lane() {
  local c cls=$1
  shift
  bare "$@"
  case ${c[0]:-} in */ab-bytes.sh | ab-bytes.sh | */det-twice.sh | det-twice.sh) return 0 ;; esac
  case ${c[0]:-}/${c[1]:-}/${c[2]:-} in *replay/regress/run | *replay/regress/pin | task/regress/--) return 0 ;; esac
  [ "$cls" = "small 1" ] && one_vanilla_run "${c[@]}"
}

# one_vanilla_run <cmd…>: a `botfarm --run` (or `task botfarm -- --run`) with at most one vanilla (--vanillas defaults to 1)
one_vanilla_run() {
  local i run= v=1
  if [ "${1##*/}" = botfarm ]; then i=1
  elif [ "${1:-}/${2:-}/${3:-}" = task/botfarm/-- ]; then i=3
  else return 1; fi
  local a=("${@:i+1}")
  for ((i = 0; i < ${#a[@]}; i++)); do
    case ${a[i]} in
      --run) run=1 ;;
      --vanillas) v=${a[i + 1]:-} ;;
      --vanillas=*) v=${a[i]#*=} ;;
    esac
  done
  [ -n "$run" ] && [ "$v" = 1 ]
}

# remote_lane <cmd…>: true for the commands the remote gate slot may run (ab-bytes.sh, through tools/remote-gate.sh;
# not --trial-truth, whose staged truth it doesn't sync)
remote_lane() {
  local c
  bare "$@"
  [[ " ${c[*]} " == *" --trial-truth "* ]] && return 1
  case ${c[0]:-} in */ab-bytes.sh | ab-bytes.sh) return 0 ;; esac
  return 1
}

# lane2_cmd <max> <cmd…>: the command in array `l2`, a `replay regress run`'s or `task regress --`'s -j capped at <max> (inserted after `run`/`--`
# when not given: under the gate the replay's default is DEFAULT_JOBS, above the lane's cap)
lane2_cmd() {
  local max=$1 i run=
  shift
  l2=("$@")
  for ((i = 0; i < ${#l2[@]}; i++)); do
    if [ -z "$run" ] && [ "${l2[i - 1]:-}" = regress ] &&
      { { [ "${l2[i]}" = run ] && [[ ${l2[i - 2]:-} == *replay ]]; } || { [ "${l2[i]}" = -- ] && [ "${l2[i - 2]:-}" = task ]; }; }; then
      run=$i
      continue
    fi
    [ -n "$run" ] && [ "${l2[i]}" = -j ] && { [ "${l2[i + 1]:-0}" -gt "$max" ] 2>/dev/null && l2[i + 1]=$max; return 0; }
  done
  [ -n "$run" ] && l2=("${l2[@]:0:run+1}" -j "$max" "${l2[@]:run+1}")
  return 0
}

# command_entries <cmd…>: the entries a gate command replays, from ab-bytes.sh, det-twice.sh, `replay regress
# run|pin`, `task regress --`, `botfarm repro` and `task repro:*` command lines (after nice/env prefixes); empty when unknown.
command_entries() {
  local c x n=0 skip=
  bare "$@"
  case ${c[0]:-} in
    */det-twice.sh | det-twice.sh)
      for x in "${c[@]:1}"; do
        if [ -n "$skip" ]; then skip=; continue; fi
        case $x in -j) skip=1 ;; -*) ;; *) n=$((n + 1)) ;; esac
      done
      echo $((n > 2 ? n - 2 : 0)) ;;
    */ab-bytes.sh | ab-bytes.sh)
      for x in "${c[@]:1}"; do
        if [ -n "$skip" ]; then skip=; continue; fi
        case $x in --seed) return ;; --out | --trial-truth) skip=1 ;; -*) ;; *) n=$((n + 1)) ;; esac
      done
      [ "$n" -gt 2 ] && echo $((n - 2)) ;;
    # a repro capture replays its one window
    */botfarm | botfarm) [ "${c[1]:-}" = repro ] && echo 1 ;;
    *replay*)
      case ${c[1]:-}/${c[2]:-} in
        regress/run) regress_names "${c[@]:3}" ;;
        regress/pin) echo 1 ;;
      esac ;;
    task)
      case ${c[1]:-} in
        regress) [ "${c[2]:-}" = -- ] && regress_names "${c[@]:3}" ;;
        repro:*) echo 1 ;;
      esac ;;
  esac
}

# gate_class <cmd…>: `small <n>` (1-LOCK_SMALL_MAX entries), `med <n>` (to LOCK_MED_MAX), `full <n>` or `full`
# (the whole set, or LOCK_CLASS=full without a count), from LOCK_CLASS/LOCK_ENTRIES or the command line; LOCK_CLASS=full
# forces full. Fails with the reason on stderr for a declared small over LOCK_SMALL_MAX entries (or without a count),
# and for a command whose count it can't read with neither declared nor LOCK_PRIO (a wave) set: queued as full, a
# few-replay script waited 5 h for a 1-min hold (research/speed/iteration-2026-12-04.md).
gate_class() {
  local n=${LOCK_ENTRIES:-}
  [ -n "$n" ] || n=$(command_entries "$@")
  if [ -z "$n" ] && [ -z "${LOCK_CLASS:-}" ] && [ -z "${LOCK_PRIO:-}" ]; then
    echo "locked.sh: refused: can't tell how many entries this gate hold replays; declare LOCK_ENTRIES=<n> (1-$LOCK_SMALL_MAX small, to $LOCK_MED_MAX med: both queue ahead of fulls) or LOCK_CLASS=full: $(echo "$*" | cut -c1-100)" >&2
    return 2
  fi
  if [ "${LOCK_CLASS:-}" = small ] && ! { [ -n "$n" ] && [ "$n" -ge 1 ] && [ "$n" -le $LOCK_SMALL_MAX ]; }; then
    echo "locked.sh: refused: LOCK_CLASS=small needs LOCK_ENTRIES of 1-$LOCK_SMALL_MAX (got '${n}')" >&2
    return 2
  fi
  if [ -z "$n" ] || [ "$n" -lt 1 ]; then echo full
  elif [ "${LOCK_CLASS:-}" = full ] || [ "$n" -gt $LOCK_MED_MAX ]; then echo "full $n"
  elif [ "$n" -le $LOCK_SMALL_MAX ]; then echo "small $n"
  else echo "med $n"
  fi
}
