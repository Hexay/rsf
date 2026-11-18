#!/usr/bin/env python3
"""Merge-wave phase breakdown + lock queue/hold stats, per day.

    python3 research/iteration-speed-2026-11-18-merges.py [out-dir] [day ...]   (days as 20261118)

Reads out/merge-wave/<stamp>/{build,regress}.txt and out/.locks.log; read-only.
"""
import glob
import os
import re
import statistics as st
import sys
from collections import defaultdict
from datetime import datetime

out = sys.argv[1] if len(sys.argv) > 1 else "out"
days = sys.argv[2:] or [datetime.now().strftime("%Y%m%d")]


def pct(v, p):
    v = sorted(v)
    return v[min(len(v) - 1, int(p * (len(v) - 1) + 0.5))] if v else 0


def fmt(v):
    return f"n={len(v):3} med={st.median(v):7.0f} p95={pct(v, .95):7.0f} max={max(v):7.0f} sum={sum(v)/3600:5.2f}h" if v else "n=0"


def wave(d):
    r = dict(stamp=os.path.basename(d), phases={}, entries=[], timeouts=0, fails=0, outcome="?")
    b = os.path.join(d, "build.txt")
    if os.path.exists(b):
        txt = open(b, errors="replace").read()
        for name, ok, secs in re.findall(r"^(\S+) (ok|FAIL\S*) \S+ (\d+)s$", txt, re.M):
            r["phases"][name] = int(secs)
            if ok != "ok":
                r["outcome"] = f"cargo-fail:{name}"
        if re.search(r"can't find crate|E0463|No such file or directory.*\.rlib", txt):
            r["outcome"] = "infra:missing-rlib"
    rg = os.path.join(d, "regress.txt")
    if os.path.exists(rg):
        for line in open(rg, errors="replace"):
            m = re.match(r"^(PASS|FAIL|ERROR|MISSING)\s+(\S+).*\[(\d+(?:\.\d+)?)s\]", line)
            if m:
                r["entries"].append((m.group(2), float(m.group(3)), m.group(1)))
            if line.startswith("ERROR") and "timed out" in line:
                r["timeouts"] += 1
            m = re.match(r"regress: (\d+) pass, (\d+) fail, .*?(\d+) error of (\d+) in ([\d.]+)s", line)
            if m:
                r["phases"]["regress"] = float(m.group(5))
                r["fails"] = int(m.group(2))
                r["errors"] = int(m.group(3))
        if r["outcome"] == "?":
            r["outcome"] = "infra:timeouts" if r["timeouts"] >= 3 else ("regress-fail" if r["fails"] or r.get("errors") else "pass")
    elif r["outcome"] == "?":
        r["outcome"] = "no-regress"
    files = glob.glob(os.path.join(d, "*"))
    t0 = datetime.strptime(r["stamp"], "%Y%m%d-%H%M%S").timestamp()
    r["wall"] = max(os.path.getmtime(f) for f in files) - t0 if files else 0
    return r


for day in days:
    waves = [wave(d) for d in sorted(glob.glob(f"{out}/merge-wave/{day}-*"))]
    print(f"== {day}: {len(waves)} waves")
    print("stamp            wall   build test-b  test clippy  regress  entries timeouts outcome")
    for w in waves:
        p = w["phases"]
        cl = p.get("clippy", 0) + p.get("clippy-physx", 0)
        print(f"{w['stamp']} {w['wall']:6.0f} {p.get('build',0):6} {p.get('test-build',0):6} {p.get('test',0):5} {cl:6} "
              f"{p.get('regress',0):8.0f} {len(w['entries']):8} {w['timeouts']:8} {w['outcome']}")
    for k in ("build", "test-build", "test", "regress"):
        print(f"  {k:11} {fmt([w['phases'][k] for w in waves if k in w['phases']])}")
    print(f"  wall        {fmt([w['wall'] for w in waves])}")
    oc = defaultdict(int)
    for w in waves:
        oc[w["outcome"].split(":")[0]] += 1
    print("  outcomes:", dict(oc))
    ent = defaultdict(list)
    for w in waves:
        if w["timeouts"] < 3:  # thrash runs distort per-entry times
            for n, s, _ in w["entries"]:
                ent[n].append(s)
    allv = [s for v in ent.values() for s in v]
    print(f"  per-entry (non-thrash waves) {fmt(allv)}")
    top = sorted(ent.items(), key=lambda kv: -st.median(kv[1]))[:8]
    print("  slowest entries (median s):", ", ".join(f"{n} {st.median(v):.0f}" for n, v in top))

# lock log: name requested acquired released rc checkout cmd
locks = defaultdict(lambda: defaultdict(lambda: ([], [])))
p = f"{out}/.locks.log"
if os.path.exists(p):
    for line in open(p, errors="replace"):
        f = line.split(None, 6)
        if len(f) < 6 or not all(x.isdigit() for x in f[1:4]):
            continue
        day = datetime.fromtimestamp(int(f[1])).strftime("%Y%m%d")
        if day in days:
            q, h = locks[day][f[0]]
            q.append(int(f[2]) - int(f[1]))
            h.append(int(f[3]) - int(f[2]))
for day, by in locks.items():
    print(f"== locks {day}")
    for name, (q, h) in by.items():
        print(f"  {name:8} queue {fmt(q)}\n  {'':8} hold  {fmt(h)}")
