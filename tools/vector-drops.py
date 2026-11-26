"""Vector pass drops over master merge waves still present on the newest one (tests/vectors.rs regressions() rule,
known.txt-listed vectors not passing now excused).
usage: python3 -I tools/vector-drops.py <out dir> <repo> <outcomes.txt> <worktree at master>
outcomes.txt: RSF_VECTORS_ALL=1 cargo test --profile sim --no-default-features -p rsf-server --test vectors -- server_vectors --nocapture
prints tab rows: fn, before, after, drop wave, sha, prev sha, branches, vectors"""
import glob, json, os, re, subprocess, sys

out, repo, outcomes, wt = sys.argv[1:5]
K = ("pass", "fail", "skip", "fail_unmodelled")


def tot(c):
    return sum(c.get(k, 0) for k in K)


known = {}
for p in glob.glob(f"{wt}/data/vectors/server/known.txt") + glob.glob(f"{wt}/data/vectors/server/*/known.txt"):
    for l in open(p):
        if l.lstrip().startswith("#"):
            continue
        key, _, why = l.rstrip("\n").partition(" # ")
        key = " ".join(key.split())
        if key:
            known[key] = why.strip()

per, excused = {}, {}
for l in open(outcomes):
    m = re.match(r"  (\S+) (\S+): (.*)$", l.rstrip("\n"))
    if not m or m.group(3).startswith("Pass"):
        continue
    f, key = m.group(1), f"{m.group(1)} {m.group(2)}"
    if key in known:
        excused[f] = excused.get(f, 0) + 1
    per.setdefault(f, []).append(f"{m.group(2)} {m.group(3)[:160]}" + (f" [known: {known[key][:80]}]" if key in known else ""))


def regressed(f, b, c):
    lost = max(b.get("pass", 0) - c.get("pass", 0), 0)
    return lost > max(tot(b) - tot(c), 0) + excused.get(f, 0)


waves = []
for stamp in sorted(os.listdir(f"{out}/merge-wave")):
    d = f"{out}/merge-wave/{stamp}"
    try:
        gl = next(l for l in open(f"{d}/build.txt") if l.startswith("gate "))
        head, g = gl.split()[1], re.sub(r"^gate .* → ", "", gl).strip()
        vec = json.load(open(f"{out}/../{g}/vectors.json"))
    except (OSError, StopIteration, ValueError):
        continue
    waves.append((stamp, head, vec))

master = subprocess.run(["git", "-C", repo, "rev-parse", "origin/master"], capture_output=True, text=True).stdout.strip()
anc = lambda h: subprocess.run(["git", "-C", repo, "merge-base", "--is-ancestor", h, master], stderr=subprocess.DEVNULL).returncode == 0
waves = [w for w in waves if anc(w[1])]
now = waves[-1][2]
print(f"# {len(waves)} master waves {waves[0][0]}..{waves[-1][0]} ({waves[-1][1]})", file=sys.stderr)


def branches(i):
    s = subprocess.run(["git", "-C", repo, "log", "--first-parent", "--merges", "--format=%s", f"{waves[i - 1][1]}..{waves[i][1]}"],
                       capture_output=True, text=True).stdout
    return " ".join(sorted(set(re.findall(r"origin/([\w./-]+)'", s)))) or "-"


for f, c in sorted(now.items()):
    flagged = [(i, w[2][f]) for i, w in enumerate(waves[:-1]) if f in w[2] and regressed(f, w[2][f], c)]
    if not flagged:
        continue
    i, b = flagged[-1]
    d = next(j for j in range(i + 1, len(waves)) if f in waves[j][2] and regressed(f, b, waves[j][2][f]))
    print("\t".join([f, f"{b.get('pass', 0)}/{tot(b)}", f"{c.get('pass', 0)}/{tot(c)}", waves[d][0], waves[d][1][:9],
                     waves[d - 1][1][:9], branches(d), " | ".join(per.get(f, ["(no outcomes)"]))]))
