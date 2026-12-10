"""Duplicate builds: build grants in out/.locks.log whose source tree another worktree had already built.

usage: python3 -I tools/dup-builds.py [--since <unix secs>] [--log out/.locks.log]   (run in the main checkout; default: today)
A grant's sha is its worktree's HEAD reflog entry at grant time (worktrees removed since count as unknown; a dirty
tree counts as its HEAD). A duplicate is the same tree and command kind, an earlier grant in another worktree, ≥30 s.
Also splits the tools/replay-at.sh builds (rf-bisect*) by master vs branch sha and physx.
"""
import argparse, collections, datetime, os, re, subprocess

ap = argparse.ArgumentParser()
ap.add_argument("--since", type=int, default=int(datetime.datetime.combine(datetime.date.today(), datetime.time()).timestamp()))
ap.add_argument("--log", default="out/.locks.log")
a = ap.parse_args()
root = subprocess.run(["git", "rev-parse", "--show-toplevel"], capture_output=True, text=True).stdout.strip()
common = subprocess.run(["git", "rev-parse", "--path-format=absolute", "--git-common-dir"], capture_output=True, text=True).stdout.strip()
main_wt = os.path.dirname(common)
work = os.path.dirname(main_wt)


def git(*args, cwd=root):
    r = subprocess.run(["git", "-C", cwd, *args], capture_output=True, text=True)
    return r.stdout if r.returncode == 0 else ""


reflogs = {}


def head_at(wt, t):
    if wt not in reflogs:
        path = main_wt if wt == os.path.basename(main_wt) else os.path.join(work, wt)
        ents = []
        if os.path.isdir(path):
            for line in git("reflog", "--date=unix", "--format=%H %gd", cwd=path).splitlines():
                m = re.match(r"([0-9a-f]{40}) HEAD@\{(\d+)\}", line)
                if m:
                    ents.append((int(m.group(2)), m.group(1)))
        reflogs[wt] = sorted(ents)
    best = None
    for ts, sha in reflogs[wt]:
        if ts <= t:
            best = sha
    return best


trees = {}


def tree(sha):
    if sha not in trees:
        trees[sha] = git("rev-parse", sha + "^{tree}").strip() or None
    return trees[sha]


def kind(cmd):
    c = re.sub(r"^(\[remote\] )?(nice -n \d+ )?", "", cmd)
    if "rustc-wrap.sh" in c:
        return None  # a heavy slot's inner rustc: counted under its build grant
    if "fixgate.sh --cargo" in c:
        return "fixgate-cargo"
    c = re.sub(r"-j \d+ |-q |--message-format[= ]\S+ ", "", c)
    return " ".join(c.split()[:12])


rows = []
for line in open(a.log, errors="replace"):
    f = line.split()
    if len(f) < 7 or f[0] != "build" or not f[4].startswith("rc="):
        continue
    got, done = int(f[2]), int(f[3])
    k = kind(" ".join(f[6:]))
    if got < a.since or k is None:
        continue
    sha = head_at(f[5], got)
    rows.append((got, done - got, f[5], k, sha, tree(sha) if sha else None))
rows.sort()

seen, dup, dup_s, tot, tot_s, unknown = {}, 0, 0, 0, 0, 0
examples = []
for got, secs, wt, k, sha, tr in rows:
    tot += 1
    tot_s += secs
    if tr is None:
        unknown += 1
        continue
    if (tr, k) in seen and seen[(tr, k)] != wt and secs >= 30:
        dup += 1
        dup_s += secs
        if len(examples) < 6:
            examples.append(f"{wt} {k[:40]} {sha[:9]} {secs}s (first: {seen[(tr, k)]})")
    seen.setdefault((tr, k), wt)
print(f"grants {tot} ({tot_s / 3600:.1f} h held), sha unknown {unknown}")
print(f"duplicates: {dup} ({100 * dup / max(tot, 1):.0f}%), {dup_s / 3600:.1f} h ({100 * dup_s / max(tot_s, 1):.0f}%)")
for e in examples:
    print("  e.g.", e)
fp = set(git("rev-list", "--first-parent", "--since=3 days ago", "origin/master").split())
ra = collections.Counter()
ra_s = collections.Counter()
for got, secs, wt, k, sha, tr in rows:
    if wt.startswith("rf-bisect"):
        c = ("master" if sha in fp else "branch") + ("+physx" if "physx" in k else "")
        ra[c] += 1
        ra_s[c] += secs
print("replay-at (rf-bisect*) builds by sha:", ", ".join(f"{c} {ra[c]} ({ra_s[c] / 3600:.1f} h)" for c in sorted(ra)) or "none")
