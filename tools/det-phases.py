#!/usr/bin/env python3
"""Boot net-id takes of a det run, both sides, as runs of consecutive ids with the same caller.

Vanilla's det-spawns.jsonl (frame -1) keys by its `site` stack minus tap frames; ours' (frame 0,
`replay det run`) by `callers` (docs/net/replay/DET.md), else `site`. Each run prints its id range,
its size, the first id's spawned prefab (vanilla's name, ours' prefab id) and the caller.
usage: tools/det-phases.py <vanilla run dir> <ours run dir> [--min N] [--from ID]
"""
import argparse
import json


def vanilla_key(r):
    frames = [f for f in r["site"].split(" < ") if "Patch" not in f]
    return " < ".join(frames[:3])


def ours_key(r):
    return r.get("callers") or r["site"].replace("crates/rsf-server/src/", "")


def runs(path, boot, key, start):
    takes, names = {}, {}
    with open(path) as fh:
        for line in fh:
            r = json.loads(line)
            if not boot(r) or r.get("id", 0) < start:
                continue
            if r.get("ev") == "uid":
                takes[r["id"]] = key(r)
            elif r.get("ev") == "spawn":
                names[r["id"]] = r.get("name") or str(r.get("prefab"))
    out = []
    for i in sorted(takes):
        if out and out[-1][2] == takes[i]:
            out[-1][1] = i
            out[-1][3] += 1
        else:
            out.append([i, i, takes[i], 1])
    return out, names


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("vanilla")
    ap.add_argument("ours")
    ap.add_argument("--min", type=int, default=1, help="list runs of at least this many takes")
    ap.add_argument("--from", dest="start", type=int, default=0, help="first id")
    a = ap.parse_args()
    sides = (
        ("vanilla", f"{a.vanilla}/det-spawns.jsonl", lambda r: r.get("f") == -1, vanilla_key),
        ("ours", f"{a.ours}/det-spawns.jsonl", lambda r: r.get("frame") == 0, ours_key),
    )
    for name, path, boot, key in sides:
        rs, names = runs(path, boot, key, a.start)
        total = sum(r[3] for r in rs)
        last = rs[-1][1] if rs else "-"
        print(f"== {name}: {total} takes in {len(rs)} runs, last id {last}")
        for lo, hi, k, n in rs:
            if n >= a.min:
                print(f"  {lo:>6}-{hi:<6} {n:>5}  {names.get(lo, '-')[:24]:<24} {k[:110]}")


if __name__ == "__main__":
    main()
