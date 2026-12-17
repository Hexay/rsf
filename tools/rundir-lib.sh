# Regress run dirs (tools/replay/src/regress/rundir.rs): out/regress/<entry>/last-<worktree>-<pid>[tag],
# <worktree> = basename of the run's cwd; older binaries wrote last-<pid>[tag]; and the regress output that names them.
# Source it from the checkout root.

# run_dir <entry> <pid> [<checkout the run started in>]: that process's plain run dir, either naming.
run_dir() {
  local d
  for d in "out/regress/$1/last-$(basename "${3:-$PWD}")-$2" "out/regress/$1/last-$2"; do
    [ -d "$d" ] && { echo "$d"; return 0; }
  done
  return 1
}

# own_run <entry>: this checkout's newest plain run of <entry> with a report.json; never another worktree's.
own_run() {
  local w d n
  w=$(basename "$PWD")
  for d in $(ls -td "out/regress/$1/last-$w-"*/ 2>/dev/null); do
    d=${d%/} n=${d##*/}
    [[ $n =~ -[0-9]+$ && $n == "last-$w-${n##*-}" && -f $d/report.json ]] && { echo "$d"; return 0; }
  done
  echo "no run of $1 from worktree $w in out/regress/$1 (other worktrees' runs are never picked)" >&2
  return 1
}

# run_sums <run dir>: `<file> <sha256>` per output tools/ab-bytes.sh compares (its header says what is left out)
run_sums() {
  local f
  for f in $(ls "$1" | grep -E '\.(jsonl|sav|json)$' | grep -vxE '(report|coverage|probe\.fns)\.json'); do
    case $f in
      randlog.jsonl) echo "$f $(sed -E 's/"at":"[^"]*",?//g' "$1/$f" | sha256sum | cut -c1-64)" ;;
      det-spawns.jsonl) echo "$f $(sed -E 's/("site":"[^":]*):[0-9]+"/\1"/g; s/"callers":"[^"]*",?//g' "$1/$f" | sha256sum | cut -c1-64)" ;;
      *) echo "$f $(sha256sum <"$1/$f" | cut -c1-64)" ;;
    esac
  done
}

# last_run_dir <entry> <regress output>…: the run dir the entry's last PASS/FAIL/WARN line names
last_run_dir() {
  local e=$1; shift
  awk -v e="$e" '$1 ~ /^(PASS|FAIL|WARN)$/ && $2 == e && $NF ~ /^out\/regress\// { d = $NF } END { if (d) print d }' "$@"
}

# regress_table <regress output>…: `entry verdict differ payload≠ state≠` (tab-separated, `-` when absent), the last line per entry
regress_table() {
  awk 'function n(re,  s) { if (!match($0, re)) return "-"; s = substr($0, RSTART, RLENGTH); sub(/ .*/, "", s); return s }
    $1 ~ /^(PASS|FAIL|ERROR|MISSING)$/ && NF >= 2 {
      if (!($2 in v)) o[++k] = $2
      v[$2] = $1; r[$2] = n("[0-9]+/[0-9]+ differ") "\t" n("[0-9]+ payload≠") "\t" n("[0-9]+ state≠")
    }
    END { for (i = 1; i <= k; i++) print o[i] "\t" v[o[i]] "\t" r[o[i]] }' "$@"
}

# rerun_timeouts <replay> <regress output> [regress run flags…]: the gate's one quiet rerun (-j 2) of the entries that
# timed out, appended to that output
rerun_timeouts() {
  local bin=$1 log=$2 slow; shift 2
  mapfile -t slow < <(awk '$1 == "ERROR" && /timed out/ { print $2 }' "$log")
  [ ${#slow[@]} -gt 0 ] || return 0
  LOCK_ENTRIES=${#slow[@]} tools/locked.sh gate "$bin" regress run "$@" -j 2 "${slow[@]}" >>"$log" 2>&1
}
