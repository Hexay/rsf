#!/usr/bin/env python3
"""Regress run wall times from out/regress/<entry>/last-<pid>{,.log} birth/mtime.

    python3 research/iteration-speed-regress.py [out/regress]

A run = one pid; its wall = first entry dir birth .. last log mtime. Prints per-run wall and entry
count, and per-entry median replay time.
"""
import datetime as dt
import glob
import os
import statistics
import subprocess
import sys
from collections import defaultdict

root = sys.argv[1] if len(sys.argv) > 1 else "out/regress"
runs = defaultdict(list)
per_entry = defaultdict(list)
for d in glob.glob(f"{root}/*/last-*"):
    if d.endswith(".log") or not os.path.exists(d + ".log"):
        continue
    born = float(subprocess.run(["stat", "-c", "%W", d], capture_output=True, text=True).stdout or 0)
    if born <= 0:
        continue
    end = os.path.getmtime(d + ".log")
    entry, pid = d.split("/")[-2], d.rsplit("-", 1)[1]
    runs[pid].append((born, end))
    per_entry[entry].append(end - born)

rows = sorted((min(b for b, _ in v), pid, len(v), max(e for _, e in v) - min(b for b, _ in v)) for pid, v in runs.items())
print("run start (UTC)  pid       entries  wall s")
for lo, pid, n, w in rows:
    print(f"{dt.datetime.fromtimestamp(lo, dt.UTC):%m-%d %H:%M:%S}  {pid:>8} {n:5}  {w:7.0f}")
full = [w for _, _, n, w in rows if n >= 30]
if full:
    print(f"full runs (>=30 entries): n={len(full)} median {statistics.median(full):.0f}s min {min(full):.0f}s max {max(full):.0f}s")
med = sorted(((statistics.median(v), k) for k, v in per_entry.items()), reverse=True)
print("slowest entries (median s):", ", ".join(f"{k} {m:.0f}" for m, k in med[:10]))
print(f"sum of entry medians: {sum(m for m, _ in med):.0f}s over {len(med)} entries")
