"""Coupling between branches through the shared regress ceilings: why waves fail, by how much, and
what a failed wave costs in branch-hours waiting. usage: python3 -I orch-coupling.py <repo> [since=20261111]
"""
import collections, datetime as dt, os, re, subprocess, sys

repo = sys.argv[1]
since = sys.argv[2] if len(sys.argv) > 2 else "20261111"
W = os.path.join(repo, "out/merge-wave")


def git(*a):
    return subprocess.run(["git", "-C", repo, *a], capture_output=True, text=True).stdout


def ts(d):
    return dt.datetime.strptime(d, "%Y%m%d-%H%M%S").replace(tzinfo=dt.timezone.utc).timestamp()


# landed branches: tip commit time -> merge time (queue occupancy)
spans = []
for line in git("log", "--first-parent", "--merges", "--since=2026-11-10", "--format=%ct|%P|%s", "origin/master").splitlines():
    t, parents, s = line.split("|", 2)
    if "into" not in s or "'origin/master'" in s:
        continue
    p2 = parents.split()[1]
    tip = int(git("log", "-1", "--format=%ct", p2).strip())
    spans.append((tip, int(t)))

kinds = collections.Counter()
deltas = collections.Counter()
fail_waves = 0
untouched_all = 0
cost_h = 0.0
dur_h = 0.0
for d in sorted(os.listdir(W)):
    if d[:8] < since:
        continue
    p = os.path.join(W, d)
    a = os.path.join(p, "attribution.md")
    if not os.path.exists(a):
        continue
    fail_waves += 1
    txt = open(a, errors="replace").read()
    t0 = ts(d)
    t1 = max(os.path.getmtime(os.path.join(p, f)) for f in os.listdir(p))
    dur_h += (t1 - t0) / 3600
    waiting = sum(1 for tip, m in spans if tip < t1 and m > t0)
    cost_h += waiting * (t1 - t0) / 3600
    head = txt.split("\n## ")[0]
    for l in head.splitlines():
        l = l.strip()
        if not l.startswith(("FAIL", "ERROR")):
            continue
        if "timed out" in l:
            kinds["timeout (thrash)"] += 1
        elif "cause back" in l:
            kinds["cause back"] += 1
        else:
            m = re.findall(r"WORSE: [^\[]*?(\d+)>(\d+)", l)
            if m:
                new, old = map(int, m[0])
                dl = new - old
                kinds["count worse by 1–3" if dl <= 3 else "count worse by >3"] += 1
                deltas[min(dl, 10)] += 1
            else:
                kinds["other (missing/kicked/…)"] += 1
    secs = txt.split("\n## ")[1:]
    if secs and all(("untouched" in s.split("\n\n")[1] if len(s.split("\n\n")) > 1 else False) for s in secs if not s.startswith("Each")):
        untouched_all += 1

print(f"failed-regress waves since {since}: {fail_waves}, wall {dur_h:.1f} h; "
      f"waves where every failing entry's ceiling was untouched by every merged branch: {untouched_all}")
print(f"branch-hours waiting during failed waves (landed branches with tip < wave end, merged after wave start): {cost_h:.0f}")
print("failing lines by kind:", dict(kinds))
print("WORSE delta histogram (10 = ≥10):", dict(sorted(deltas.items())))
acc = git("log", "--since=2026-11-11", "--format=%(trailers:key=Regress-Accept,valueonly,separator=%x0A)", "origin/master")
print(f"Regress-Accept trailer lines on master since 11-11: {sum(1 for l in acc.splitlines() if l.strip())}")
rat = git("log", "--first-parent", "--since=2026-11-11", "--format=%h", "--grep=regress: ratchet", "origin/master").split()
files = [len(git("diff-tree", "--no-commit-id", "--name-only", "-r", h).split()) for h in rat]
print(f"ratchet commits: {len(rat)}, tomls touched per ratchet: median {sorted(files)[len(files)//2] if files else 0}, total {sum(files)}")
print(f"regress entries now: {len(os.listdir(os.path.join(repo, 'data/regress')))}")
