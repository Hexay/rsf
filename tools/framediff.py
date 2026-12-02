#!/usr/bin/env python3
"""Ours' split steps vs vanilla's recorded frames, per frame_grid entry (docs/net/replay/SESSIONS.md § Frame grid).

usage: tools/framediff.py [--all] [ENTRY|RUN_DIR ...]
  ENTRY    data/regress/<ENTRY>.toml; its newest out/regress/<ENTRY>/last-*/ run (run it first)
  RUN_DIR  a run dir of an entry (out/regress/<ENTRY>/last-*, or an ab-bytes `{a,b}/<ENTRY>`)
  --all    every data/regress entry with `frame_grid = true`

Vanilla's frames: rand.jsonl `clock:"frames"` runs (a run's first frame at its `tt`, each later one
the previous plus its own dt, as rsf_server clocks::grid::recorded). Ours' split steps (a joiner's
handshake between two frames, no frame run: Sim::split_step): the run's server.log `grid: split
step` lines. Prints one line per entry and its first splits with the vanilla frames around them;
exit 1 if a split lands on a vanilla frame (within REACH), i.e. a real frame was skipped.
"""
import bisect
import glob
import json
import os
import re
import struct
import sys

SPLIT = re.compile(r"grid: split step at Time\.time ([0-9.]+)")
# clocks::grid::REACH, plus the log's 6-decimal rounding
REACH = 0.0005 + 0.000001


def f32(bits):
    return struct.unpack("<f", struct.pack("<I", bits))[0]


def vanilla_frames(rand):
    out = []
    with open(rand) as fh:
        for line in fh:
            if '"clock":"frames"' not in line:
                continue
            r = json.loads(line)
            if r.get("tt") is None:
                continue
            t = f32(r["tt"])
            out.append(t)
            for d in r["dts"][1:]:
                t += f32(d)
                out.append(t)
    return sorted(out)


def run_dir(arg):
    """(run dir or None, entry name)"""
    if os.path.isdir(arg):
        run = arg.rstrip("/")
        base = os.path.basename(run)
        return run, os.path.basename(os.path.dirname(run)) if base.startswith("last-") else base
    runs = sorted(glob.glob(f"out/regress/{arg}/last-*/"), key=os.path.getmtime)
    return (runs[-1].rstrip("/") if runs else None), arg


def grid_entries():
    out = []
    for p in sorted(glob.glob("data/regress/*.toml")):
        with open(p) as fh:
            if re.search(r"^frame_grid\s*=\s*true", fh.read(), re.M):
                out.append(os.path.basename(p)[:-5])
    return out


def main(argv):
    args = [a for a in argv if a != "--all"]
    if "--all" in argv:
        args += grid_entries()
    if not args:
        print(__doc__)
        return 2
    bad = total = with_splits = 0
    for a in args:
        run, name = run_dir(a)
        if not run or not os.path.exists(f"{run}/server.log"):
            print(f"{name}: no run (regress run it first)")
            continue
        with open(f"{run}/server.log") as fh:
            splits = [float(m.group(1)) for m in map(SPLIT.search, fh) if m]
        rand = f"out/regress/{name}/rand.jsonl"
        frames = vanilla_frames(rand) if os.path.exists(rand) else []
        on = [t for t in splits if frames and min(abs(t - frames[i]) for i in _near(frames, t)) <= REACH]
        total += len(splits)
        with_splits += bool(splits)
        bad += len(on)
        flag = f", {len(on)} ON a vanilla frame" if on else ""
        print(f"{name}: {len(splits)} split steps over {len(frames)} vanilla frames{flag} ({os.path.basename(run)})")
        for t in (on or splits)[:3]:
            i = bisect.bisect_left(frames, t)
            print(f"  {t:.6f} between {[round(x, 6) for x in frames[max(0, i - 1):i + 1]]}")
    print(f"total: {total} split steps in {with_splits} of {len(args)} entries, {bad} on a vanilla frame")
    return 1 if bad else 0


def _near(frames, t):
    i = bisect.bisect_left(frames, t)
    return [j for j in (i - 1, i) if 0 <= j < len(frames)]


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
