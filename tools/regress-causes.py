#!/usr/bin/env python3
"""Rank regress triage causes across out/regress/<entry>/last-*/report.json by entry count.

usage: regress-causes.py [--run PID] [--area REGEX] [--top N] [--entries CAUSE_REGEX]
Picks each entry's newest run from this checkout (or that pid's with --run; naming:
tools/replay/src/regress/rundir.rs). Digits in causes are masked.
--entries prints the entries (with counts) carrying causes matching the regex.
"""
import argparse, collections, json, os, re, sys

WORKTREE = os.path.basename(os.path.abspath(os.path.join(os.path.dirname(__file__), "..")))
OWN = re.compile(rf"last-{re.escape(WORKTREE)}-\d+")

AREAS = (r"gather|melee|attack|loot|corpse|ore|tree|bush|collectible|resource|planter|plant|seed|"
         r"corn|pumpkin|hemp|growable|farm|droppeditem|item_drop|worldmodel|physics|rigidbody|"
         r"metabolism|calories|hydration|temperature|wound|bleeding|setjustattacked|lootable")

def latest(entry_dir, run):
    if run:
        ps = [os.path.join(entry_dir, f"last-{n}", "report.json") for n in (f"{WORKTREE}-{run}", run)]
        return next((p for p in ps if os.path.exists(p)), None)
    runs = [d for d in os.listdir(entry_dir) if OWN.fullmatch(d) and os.path.isdir(os.path.join(entry_dir, d))]
    runs = [os.path.join(entry_dir, d, "report.json") for d in runs]
    runs = [p for p in runs if os.path.exists(p)]
    return max(runs, key=os.path.getmtime) if runs else None

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", default=os.path.join(os.path.dirname(__file__), "..", "out", "regress"))
    ap.add_argument("--run")
    ap.add_argument("--area", default=AREAS)
    ap.add_argument("--all", action="store_true", help="ignore --area")
    ap.add_argument("--top", type=int, default=30)
    ap.add_argument("--entries")
    a = ap.parse_args()
    area = None if a.all else re.compile(a.area, re.I)
    ents = collections.defaultdict(dict)
    nrep = 0
    for e in sorted(os.listdir(a.root)):
        d = os.path.join(a.root, e)
        if not os.path.isdir(d):
            continue
        p = latest(d, a.run)
        if not p:
            continue
        nrep += 1
        try:
            tri = json.load(open(p)).get("triage") or []
        except (OSError, ValueError):
            continue
        for t in tri:
            k = re.sub(r"\d+", "N", t["cause"])
            ents[k][e] = ents[k].get(e, 0) + t.get("count", 1)
    if a.entries:
        rx = re.compile(a.entries)
        hit = collections.Counter()
        for k, m in ents.items():
            if rx.search(k):
                hit.update(m)
        for e, n in hit.most_common():
            print(f"{n:6} {e}")
        return
    rows = [(len(m), sum(m.values()), k) for k, m in ents.items() if not area or area.search(k)]
    rows.sort(reverse=True)
    print(f"{nrep} reports, {len(rows)} causes shown")
    for ne, n, k in rows[: a.top]:
        print(f"{ne:4} {n:6}  {k[:150]}")

if __name__ == "__main__":
    sys.exit(main())
