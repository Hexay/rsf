"""Wave fixed cost, FAIL handling, per-branch failure odds and batch-size model, branch content.
usage: python3 -I orch-batch.py <repo> <since-commit e.g. 5d765a46>
"""
import collections, datetime as dt, os, re, statistics as st, subprocess, sys

repo, since_c = sys.argv[1], sys.argv[2]
W = os.path.join(repo, "out/merge-wave")


def git(*a):
    return subprocess.run(["git", "-C", repo, *a], capture_output=True, text=True).stdout


since_t = int(git("log", "-1", "--format=%ct", since_c).strip())
landed = {}
for line in git("log", "--first-parent", "--merges", "--since=2026-11-10", "--format=%ct|%P|%s", "origin/master").splitlines():
    t, parents, s = line.split("|", 2)
    m = re.search(r"branch '(?:origin/)?([^']+)' into", s)
    if m and "'origin/master'" not in s:
        landed.setdefault(m.group(1), (int(t), parents.split()))


def secs(path, rx):
    try:
        return [float(x) for x in re.findall(rx, open(path, errors="replace").read())]
    except OSError:
        return []


rows = []
for d in sorted(os.listdir(W)):
    p = os.path.join(W, d)
    t0 = dt.datetime.strptime(d, "%Y%m%d-%H%M%S").replace(tzinfo=dt.timezone.utc).timestamp()
    if t0 < since_t:
        continue
    fs = os.listdir(p)
    mt = {f: os.path.getmtime(os.path.join(p, f)) for f in fs}
    br = [f[6:-4] for f in fs if f.startswith("merge-") and f.endswith(".txt")]
    ph = dict(re.findall(r"^(\S+) ok \d+ (\d+)s", open(os.path.join(p, "build.txt"), errors="replace").read(), re.M)) if "build.txt" in fs else {}
    reg = secs(os.path.join(p, "regress.txt"), r"(?m)^regress:.* in ([\d.]+)s")
    nfail = len(re.findall(r"^(?:FAIL|ERROR)", open(os.path.join(p, "regress.txt"), errors="replace").read(), re.M)) if "regress.txt" in fs else 0
    ok = [b for b in br if b in landed and abs(landed[b][0] - t0) < 300]
    attrib_auto = mt["attribution-auto.md"] - mt.get("attribution.md", t0) if "attribution-auto.md" in fs else None
    rows.append(dict(d=d, br=br, n=len(br), wall=max(mt.values()) - t0, ph={k: int(v) for k, v in ph.items()},
                     reg=reg[0] if reg else None, nfail=nfail, landed=bool(ok), accepted="accept.txt" in fs,
                     attrib="attribution.md" in fs, auto=attrib_auto, noreg="regress.txt" not in fs))

print(f"## Waves since {since_c} ({len(rows)})")
print("| phase | median s | mean s |")
print("|---|---|---|")
for k in ("build", "porttags", "test-build", "test", "clippy", "clippy-physx"):
    v = [r["ph"][k] for r in rows if k in r["ph"]]
    if v:
        print(f"| {k} | {st.median(v):.0f} | {st.mean(v):.0f} |")
v = [r["reg"] for r in rows if r["reg"]]
print(f"| regress (full) | {st.median(v):.0f} | {st.mean(v):.0f} |")
v = [r["wall"] for r in rows]
print(f"| wave wall | {st.median(v):.0f} | {st.mean(v):.0f} |")
a = [r["auto"] for r in rows if r["auto"]]
print(f"wave-attrib runs: {len(a)}, median {st.median(a) if a else 0:.0f} s after attribution.md")
print("branches per wave:", dict(collections.Counter(r["n"] for r in rows)))

cls = collections.Counter()
for r in rows:
    if r["landed"]:
        cls["landed, clean" if not r["nfail"] else "landed, FAILs covered by Regress-Accept trailers"] += 1
    elif r["noreg"]:
        cls["no regress (build/merge abort)"] += 1
    elif r["nfail"]:
        cls["not landed: FAIL → attribution/redo" + (" (after accepts)" if r["accepted"] else "")] += 1
    else:
        cls["not landed, regress clean (stopped/other)"] += 1
print("\n## Outcomes:", dict(cls))
with_fail = sum(1 for r in rows if r["nfail"])
print(f"waves with FAIL/ERROR lines in regress.txt: {with_fail} of {len(rows)}")

# per-branch-attempt failure odds (single-branch waves give a clean estimate)
single = [r for r in rows if r["n"] == 1 and not r["noreg"]]
pf = sum(1 for r in single if not r["landed"]) / max(1, len(single))
att = collections.Counter(b for r in rows for b in r["br"])
lb = [b for b in att if b in landed and landed[b][0] >= since_t]
print(f"single-branch waves: {len(single)}, not landed {sum(1 for r in single if not r['landed'])} → p(redo per branch) ≈ {pf:.2f}")
print(f"landed branches: {len(lb)}, wave slots used: {sum(att[b] for b in lb)}, never landed: {len([b for b in att if b not in landed])}")

# batch model: fixed cost F, a failing batch costs F + attribution A, culprit dropped, rest re-waved
F = st.median([r["wall"] for r in rows if r["landed"] and not r["nfail"]] or [0])
A = st.median(a) if a else 900
print(f"\n## Batch model (F = clean wave {F/60:.0f} min, attribution A = {A/60:.0f} min, p = {pf:.2f}, one culprit per failure)")
print("| batch n | P(batch clean) | expected pipeline min per landed branch | queue wait to fill batch at ~1 ready branch/h |")
print("|---|---|---|---|")
for n in (1, 2, 4, 8):
    c1 = (F + pf * A) / (1 - pf)  # one branch alone, retried until clean

    def cost(k):  # expected pipeline seconds to land k branches: fail → attrib, re-wave k-1, culprit later alone
        if k == 1:
            return c1
        q = (1 - pf) ** k
        return F + (1 - q) * (A + cost(k - 1) + c1)
    print(f"| {n} | {(1-pf)**n:.2f} | {cost(n)/n/60:.0f} | {(n-1)/2*60:.0f} min |")

# what landed branches carry
print("\n## Content of branches landed since 11-17 (lines added+deleted, merge-base..tip)")
agg = collections.defaultdict(list)
for b, (t, ps) in landed.items():
    if t < since_t - 2 * 86400 or len(ps) < 2:
        continue
    code = reg = other = 0
    for l in git("diff", "--numstat", f"{ps[0]}...{ps[1]}").splitlines():
        f = l.split("\t")
        if len(f) < 3 or not f[0].isdigit():
            continue
        n = int(f[0]) + int(f[1])
        if f[2].startswith("data/regress/"):
            reg += n
        elif re.match(r"(crates|tools)/.*\.rs$", f[2]):
            code += n
        else:
            other += n
    agg["code"].append(code); agg["regress"].append(reg); agg["other"].append(other)
n = len(agg["code"])
print(f"branches: {n}; median .rs lines {st.median(agg['code']):.0f}, data/regress {st.median(agg['regress']):.0f}, other {st.median(agg['other']):.0f}; "
      f"branches with <50 .rs lines: {sum(c < 50 for c in agg['code'])}; total .rs lines {sum(agg['code'])}")
