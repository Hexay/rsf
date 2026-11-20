# Regress run dirs (tools/replay/src/regress/rundir.rs): out/regress/<entry>/last-<worktree>-<pid>[tag],
# <worktree> = basename of the run's cwd; older binaries wrote last-<pid>[tag]. Source it from the checkout root.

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
