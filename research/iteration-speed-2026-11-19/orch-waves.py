"""Merge waves, branch ready→landed latency, lock queues, master→branch re-syncs.
usage: python3 -I orch-waves.py <repo> [since=20261111]
"""
import collections, datetime as dt, os, re, statistics as st, subprocess, sys

repo = sys.argv[1]
since = sys.argv[2] if len(sys.argv) > 2 else "20261111"
W = os.path.join(repo, "out/merge-wave")


def git(*a):
    return subprocess.run(["git", "-C", repo, *a], capture_output=True, text=True).stdout


def ts(s):
    return dt.datetime.strptime(s, "%Y%m%d-%H%M%S").replace(tzinfo=dt.timezone.utc).timestamp()


def med(xs):
    return st.median(xs) if xs else 0


def pct(xs, p):
    xs = sorted(xs)
    return xs[min(len(xs) - 1, int(p * len(xs)))] if xs else 0


# first-parent merges on master: branch -> merge time, ready (tip committer time), syncs from master
merges = {}
sync_total = 0
for line in git("log", "--first-parent", "--merges", "--since=2026-11-04", "--format=%H|%ct|%P|%s", "origin/master").splitlines():
    h, t, parents, s = line.split("|", 3)
    m = re.search(r"branch '(?:origin/)?([^']+)' into", s)
    if not m:
        continue
    p1, p2 = parents.split()[:2]
    b = m.group(1)
    tip = int(git("log", "-1", "--format=%ct", p2).strip() or 0)
    syncs = git("log", "--merges", "--format=%s", f"{p1}..{p2}").count("'origin/master' into")
    sync_total += syncs
    merges.setdefault(b, (int(t), tip, syncs))

# waves
waves = []
for d in sorted(os.listdir(W)):
    if d[:8] < since:
        continue
    p = os.path.join(W, d)
    files = os.listdir(p)
    t0 = ts(d)
    t1 = max(os.path.getmtime(os.path.join(p, f)) for f in files) if files else t0
    br = [f[6:-4] for f in files if f.startswith("merge-") and f.endswith(".txt")]
    conflict = [b for b in br if "CONFLICT" in open(os.path.join(p, f"merge-{b}.txt"), errors="replace").read()]
    landed = [b for b in br if b in merges and abs(merges[b][0] - t0) < 300]
    build = open(os.path.join(p, "build.txt"), errors="replace").read() if "build.txt" in files else ""
    if landed:
        out = "PASS"
    elif "attribution.md" in files:
        out = "FAIL-regress"
    elif "regress.txt" not in files and build:
        out = "FAIL-build/test"
    elif not br or len(conflict) == len(br):
        out = "conflict/none"
    else:
        out = "aborted/other"
    waves.append(dict(d=d, t0=t0, t1=t1, br=br, conflict=conflict, landed=landed, out=out))

print("## Waves since", since)
by = collections.defaultdict(lambda: collections.Counter())
dur = collections.defaultdict(list)
for w in waves:
    day = w["d"][:8]
    by[day][w["out"]] += 1
    dur[(day, w["out"])].append(w["t1"] - w["t0"])
print("| day | waves | PASS | FAIL-regress | FAIL-build/test | aborted | branches landed | wave-h total | failed-wave h | median PASS min |")
print("|---|---|---|---|---|---|---|---|---|---|")
for day in sorted(by):
    c = by[day]
    ws = [w for w in waves if w["d"][:8] == day]
    tot = sum(w["t1"] - w["t0"] for w in ws) / 3600
    failh = sum(w["t1"] - w["t0"] for w in ws if w["out"] != "PASS") / 3600
    print(f"| {day} | {len(ws)} | {c['PASS']} | {c['FAIL-regress']} | {c['FAIL-build/test']} | {c['aborted/other'] + c['conflict/none']} | "
          f"{sum(len(w['landed']) for w in ws)} | {tot:.1f} | {failh:.1f} | {med(dur[(day, 'PASS')]) / 60:.0f} |")

# merge pipeline occupancy: union of wave intervals per day
print("\n## Merge pipeline occupancy (union of wave intervals, h per day) and gaps between waves")
occ = collections.defaultdict(float)
gaps = []
last_end = None
for w in sorted(waves, key=lambda w: w["t0"]):
    day = w["d"][:8]
    occ[day] += (w["t1"] - w["t0"]) / 3600
    if last_end and w["t0"] > last_end:
        gaps.append(w["t0"] - last_end)
    last_end = max(last_end or 0, w["t1"])
print(" ".join(f"{d}:{h:.1f}h" for d, h in sorted(occ.items())))
print(f"gaps between consecutive waves: n={len(gaps)} median {med(gaps)/60:.0f} min, p25 {pct(gaps,.25)/60:.0f}, p75 {pct(gaps,.75)/60:.0f}, "
      f"<5min {sum(g < 300 for g in gaps)}, >60min {sum(g > 3600 for g in gaps)}")

# branch attempts and latency
print("\n## Branch ready (tip commit) → first wave → landed")
first_wave = {}
attempts = collections.Counter()
for w in waves:
    for b in w["br"]:
        attempts[b] += 1
        first_wave.setdefault(b, w["t0"])
lat_ready_land, lat_ready_wave, lat_wave_land, rows = [], [], [], []
for b, (tm, tip, syncs) in merges.items():
    if tm < ts(since + "-000000"):
        continue
    lat_ready_land.append(tm - tip)
    if b in first_wave:
        lat_ready_wave.append(first_wave[b] - tip)
        lat_wave_land.append(tm - first_wave[b])
    rows.append((b, attempts[b], syncs))
print(f"landed branches: {len(lat_ready_land)}")
for name, xs in (("tip commit → merged", lat_ready_land), ("tip commit → first wave", lat_ready_wave), ("first wave → merged", lat_wave_land)):
    print(f"- {name}: median {med(xs)/60:.0f} min, p75 {pct(xs,.75)/60:.0f}, p90 {pct(xs,.9)/60:.0f}, sum {sum(xs)/3600:.0f} h")
ac = collections.Counter(min(a, 4) for _, a, _ in rows)
print("- waves per landed branch:", dict(sorted(ac.items())), "(4 = 4+)")
print(f"- master→branch sync merges inside landed branches: {sum(s for *_, s in rows)} over {len(rows)} branches; "
      f"branches with ≥1: {sum(1 for *_, s in rows if s)}")
never = [b for b in attempts if b not in merges]
print(f"- branches tried in a wave but never landed: {len(never)}")

# regress ratchet commits
rat = git("log", "--first-parent", "--format=%ct|%s", "--since=2026-11-11", "origin/master")
print(f"\nratchet commits on master since 11-11: {rat.count('regress: ratchet')}")

# locks
print("\n## Lock queue (out/.locks.log): wait = acquire − queue, hold = release − acquire")
lk = collections.defaultdict(lambda: dict(n=0, wait=[], hold=[]))
for line in open(os.path.join(repo, "out/.locks.log"), errors="replace"):
    f = line.split()
    if len(f) < 6 or f[0] not in ("build", "gate", "vanilla"):
        continue
    try:
        q, a, r = int(f[1]), int(f[2]), int(f[3])
    except ValueError:
        continue
    day = dt.datetime.fromtimestamp(q, dt.timezone.utc).strftime("%Y%m%d")
    if day < since:
        continue
    who = "merge(main)" if f[5] == "rustframework" else "agents"
    k = (day, f[0], who)
    lk[k]["n"] += 1
    lk[k]["wait"].append(a - q)
    lk[k]["hold"].append(r - a)
print("| day | lock | who | n | wait h | median wait s | p90 wait s | hold h |")
print("|---|---|---|---|---|---|---|---|")
for k in sorted(lk):
    v = lk[k]
    print(f"| {k[0]} | {k[1]} | {k[2]} | {v['n']} | {sum(v['wait'])/3600:.1f} | {med(v['wait']):.0f} | {pct(v['wait'],.9):.0f} | {sum(v['hold'])/3600:.1f} |")
