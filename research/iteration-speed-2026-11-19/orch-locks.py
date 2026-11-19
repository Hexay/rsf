"""How much of agents' build/gate lock queueing falls inside a running merge wave (locked.sh yields every
non-merge build/gate request while a merge script is alive, see tools/locked.sh `pending`).
usage: python3 -I orch-locks.py <repo> [since=20261111]
"""
import collections, datetime as dt, os, sys

repo = sys.argv[1]
since = sys.argv[2] if len(sys.argv) > 2 else "20261111"
W = os.path.join(repo, "out/merge-wave")
waves = []
for d in sorted(os.listdir(W)):
    if d[:8] < since:
        continue
    p = os.path.join(W, d)
    fs = os.listdir(p)
    t0 = dt.datetime.strptime(d, "%Y%m%d-%H%M%S").replace(tzinfo=dt.timezone.utc).timestamp()
    waves.append((t0, max([t0] + [os.path.getmtime(os.path.join(p, f)) for f in fs])))


def overlap(a, b):
    return sum(max(0, min(b, e) - max(a, s)) for s, e in waves)


tot = collections.defaultdict(float)
inw = collections.defaultdict(float)
for line in open(os.path.join(repo, "out/.locks.log"), errors="replace"):
    f = line.split()
    if len(f) < 6 or f[0] not in ("build", "gate") or f[5] == "rustframework":
        continue
    try:
        q, a = int(f[1]), int(f[2])
    except ValueError:
        continue
    day = dt.datetime.fromtimestamp(q, dt.timezone.utc).strftime("%m-%d")
    if day.replace("-", "") < since[4:]:
        continue
    tot[(day, f[0])] += a - q
    inw[(day, f[0])] += overlap(q, a)
print("| day | lock | agent queue h | of it inside a merge wave h | % |")
print("|---|---|---|---|---|")
for k in sorted(tot):
    if tot[k] > 360:
        print(f"| {k[0]} | {k[1]} | {tot[k]/3600:.1f} | {inw[k]/3600:.1f} | {100*inw[k]/tot[k]:.0f} |")
T, I = sum(tot.values()), sum(inw.values())
print(f"| all | build+gate | {T/3600:.1f} | {I/3600:.1f} | {100*I/T:.0f} |")
