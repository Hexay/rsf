#!/usr/bin/env bash
# usage: tools/slice-gb.sh   prints the user slice's anon memory in whole GB (WAVE_MEM_STAT: a memory.stat to read instead); nothing if unreadable
st=${WAVE_MEM_STAT:-/sys/fs/cgroup/user.slice/user-$(id -u).slice/memory.stat}
awk '$1 == "anon" { printf "%d\n", $2 / 1e9 }' "$st" 2>/dev/null
