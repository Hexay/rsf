"""Per-day fleet table and idle hours from orch-agents.py's fleet-hourly.tsv.
usage: python3 -I orch-fleet-report.py <outdir>
"""
import collections, os, sys

rows = [l.rstrip("\n").split("\t") for l in open(os.path.join(sys.argv[1], "fleet-hourly.tsv"))]
hdr, rows = rows[0][1:], rows[1:]


def group(s):
    if s in ("generating", "tool work (fg)"):
        return "working"
    if s == "parked for coordinator":
        return "parked (coordinator)"
    if "gate" in s:
        return "gate"
    if "cargo" in s:
        return "build/test"
    if "regress" in s or "replay" in s:
        return "regress/replay"
    return "other wait"


G = ["working", "gate", "build/test", "regress/replay", "parked (coordinator)", "other wait"]
day = collections.defaultdict(lambda: collections.defaultdict(float))
hours = collections.Counter()
low = collections.Counter()
peak = collections.defaultdict(float)
for r in rows:
    h = r[0]
    g = collections.defaultdict(float)
    for s, v in zip(hdr, r[1:]):
        g[group(s)] += float(v)
    alive = sum(g.values())
    for k, v in g.items():
        day[h[:5]][k] += v
    if alive >= 1:
        hours[h[:5]] += 1
        peak[h[:5]] = max(peak[h[:5]], alive)
        if g["working"] / alive < 0.2:
            low[h[:5]] += 1
print("| day | avg agents alive | peak | " + " | ".join(f"% {k}" for k in G) + " | hours <20% working |")
print("|---|---|---|" + "---|" * len(G) + "---|")
for d in sorted(day):
    tot = sum(day[d].values())
    if not hours[d]:
        continue
    print(f"| {d} | {tot / 24:.1f} | {peak[d]:.1f} | " + " | ".join(f"{100 * day[d][k] / tot:.0f}" for k in G) + f" | {low[d]} of {hours[d]} |")
tot = {k: sum(day[d][k] for d in day) for k in G}
T = sum(tot.values())
print("| all | | | " + " | ".join(f"{100 * tot[k] / T:.0f}" for k in G) + f" | {sum(low.values())} of {sum(hours.values())} |")
print(f"agent-h: " + ", ".join(f"{k} {v:.0f}" for k, v in tot.items()))
