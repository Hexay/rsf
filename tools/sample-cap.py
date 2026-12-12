#!/usr/bin/env python3
"""Cap a fast-gate sample to a wall-time budget (docs/net/replay/FASTGATE.md § Sample cap).

usage: sample-cap.py --budget S --jobs N --tags "<t…>" [--times regress.txt] [--reserve e…] < picks
picks: `<entry> <why>` lines (tools/ab-needed.sh's reasons). Kept entries go to stdout, one per line; the skipped
ones to stderr as `capped: <entry> <score>` lines, most direct first.

Always kept (cannot be ranked or are the change itself): `toml changed`, `no coverage`, `no rsf-io coverage`.
The rest rank by directness: each changed tag an entry covers adds 1/(entries covering that tag), so a tag only
two entries reach outweighs a broad caller every entry runs (spawn, tick); ties go to the entry with the smaller
coverage (more focused), then by name. Entries are added in that order while the estimated wall time fits:
sum(entry seconds) * OVERHEAD / jobs, with each entry's seconds from the newest full regress (`--times`; median
when unknown). `--reserve` entries (the tripwire) count against the budget first.
"""
import argparse
import glob
import json
import re
import statistics
import sys

# wall/(sum/jobs) measured on full regresses at -j 7 (2026-12-12: 1095 s and 1121 s for a 6968 s sum)
OVERHEAD = 1.12
ALWAYS = ("toml changed", "no coverage", "no rsf-io coverage")
TIME = re.compile(r"^(?:PASS|FAIL|ERROR|MISSING)\s+(\S+)\s.*\[(\d+(?:\.\d+)?)s\]")


def times(path):
    t = {}
    if path:
        with open(path, encoding="utf-8", errors="replace") as f:
            for line in f:
                m = TIME.match(line)
                if m:
                    t[m.group(1)] = float(m.group(2))
    return t


def coverage(root):
    cov = {}
    for p in glob.glob(f"{root}/out/regress/*/coverage.json"):
        try:
            with open(p) as f:
                cov[p.split("/")[-2]] = set(json.load(f).get("hits", []))
        except (OSError, ValueError):
            pass
    return cov


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--budget", type=float, required=True)
    ap.add_argument("--jobs", type=int, default=7)
    ap.add_argument("--tags", default="")
    ap.add_argument("--times")
    ap.add_argument("--root", default=".")
    ap.add_argument("--reserve", nargs="*", default=[])
    a = ap.parse_args()
    picks = []
    for line in sys.stdin:
        e, _, why = line.rstrip("\n").partition(" ")
        if e:
            picks.append((e, why))
    t = times(a.times)
    med = statistics.median(t.values()) if t else 20.0
    cost = lambda e: t.get(e, med)
    cap = a.budget * a.jobs / OVERHEAD
    used = sum(cost(e) for e in a.reserve)
    tags = set(a.tags.split())
    cov = coverage(a.root)
    reach = {g: sum(1 for h in cov.values() if g in h) for g in tags}
    keep, ranked = [], []
    for e, why in picks:
        if why in ALWAYS:
            keep.append(e)
            used += cost(e)
            continue
        h = cov.get(e, set())
        score = sum(1 / reach[g] for g in tags & h if reach[g])
        ranked.append((-score, len(h), e))
    ranked.sort()
    skipped = []
    for neg, _, e in ranked:
        if used + cost(e) <= cap:
            keep.append(e)
            used += cost(e)
        else:
            skipped.append((e, -neg))
    print("\n".join(keep))
    for e, s in skipped:
        print(f"capped: {e} {s:.4f}", file=sys.stderr)
    print(f"sample-cap: kept {len(keep)} of {len(picks)} picks, est {used * OVERHEAD / a.jobs:.0f} s wall "
          f"(budget {a.budget:.0f} s, {len(a.reserve)} reserved)", file=sys.stderr)


if __name__ == "__main__":
    main()
