#!/usr/bin/env python3
"""Per-entry phases of one `regress run` (pid) from out/regress/<entry>/last-<pid>{,.log}.

    python3 research/iteration-speed-phases.py <pid> [out/regress]

load = dir birth .. "window open"; window = .. "sessions replayed"; post = .. log mtime
(diff, statediff, report). Prints sums, medians and the slowest entries.
"""
import glob
import os
import re
import statistics
import subprocess
import sys
from datetime import datetime

pid = sys.argv[1]
root = sys.argv[2] if len(sys.argv) > 2 else "out/regress"
TS = re.compile(r"(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d+)Z")


def stamp(line):
    m = TS.search(line)
    return datetime.fromisoformat(m.group(1) + "+00:00").timestamp() if m else None


rows = []
for d in glob.glob(f"{root}/*/last-{pid}"):
    log = d + ".log"
    if not os.path.exists(log):
        continue
    born = float(subprocess.run(["stat", "-c", "%W", d], capture_output=True, text=True).stdout)
    opened = done = None
    with open(log, errors="replace") as f:
        for line in f:
            if opened is None and "window open at" in line:
                opened = stamp(line)
            elif done is None and "sessions replayed in" in line or "session replayed in" in line:
                done = stamp(line)
    end = os.path.getmtime(log)
    if opened and done:
        rows.append((d.split("/")[-2], opened - born, done - opened, end - done, end - born, born, end))

if not rows:
    sys.exit(f"no complete entries for pid {pid}")
wall = max(r[6] for r in rows) - min(r[5] for r in rows)
print(f"{len(rows)} entries, run wall {wall:.0f} s")
for i, name in ((1, "load"), (2, "window"), (3, "post"), (4, "total")):
    v = [r[i] for r in rows]
    print(f"  {name:6} sum {sum(v):6.0f} s  median {statistics.median(v):5.1f} s  max {max(v):5.1f} s")
print("slowest:", ", ".join(f"{r[0]} {r[4]:.0f}s ({r[1]:.0f}/{r[2]:.0f}/{r[3]:.0f})" for r in sorted(rows, key=lambda r: -r[4])[:8]))
