"""How often tools/fn-check.sh answers, and why it refuses: where widening the overlay pays.

usage: stats.py [<days>]   (default 7; reads out/fn-check/runs.tsv: time, checkout, artifact, exit, ms, filter, reasons)
A refused run counts once per distinct reason; `landed` = the edit came from master since the artifact, not the checkout.
"""
import datetime, os, re, subprocess, sys
from collections import Counter

EXITS = {"0": "ran, nothing lost", "1": "ran, passes lost", "2": "usage or setup", "3": "refused", "4": "no artifact", "5": "doesn't compile", "6": "crashed"}


def kind(r):
    """`<file>: <why>` without the names in it."""
    path, _, why = r.partition(": ")
    if "compiled into the artifact" in why:
        k = "another crate or a compiled-in file"
    elif m := re.search(r"compiled only with feature = \"(\w+)\"", why):
        k = f"{m[1]} feature"
    elif m := re.match(r"(struct|enum|static|type|trait|macro_rules|registration|generic method|generated member|port fn|const|macro) ", why):
        k = f"{m[1]} changed"
    elif m := re.match(r"(\w+)! changed", why):
        k = f"{m[1]}! changed"
    else:
        k = re.sub(r"\d+", "N", why)[:60]
    return k + (" (emit/)" if path.startswith("emit/") else "")


here = os.path.dirname(os.path.abspath(__file__))
common = subprocess.run(["git", "-C", here, "rev-parse", "--path-format=absolute", "--git-common-dir"], capture_output=True, text=True, check=True)
days = float(sys.argv[1]) if len(sys.argv) > 1 else 7
since = (datetime.datetime.now(datetime.timezone.utc) - datetime.timedelta(days=days)).isoformat()
rows = [l.rstrip("\n").split("\t") for l in open(os.path.join(os.path.dirname(common.stdout.strip()), "out/fn-check/runs.tsv"))]
rows = [r for r in rows if len(r) == 7 and r[0] >= since]
n = len(rows)
if not n:
    sys.exit("stats: no runs")
print(f"{n} runs in {days:g} days, {len({r[1] for r in rows})} checkouts")
for e, c in Counter(r[3] for r in rows).most_common():
    print(f"{c:6} {100 * c / n:5.1f}%  {EXITS.get(e, e)}")
why = Counter()
for r in rows:
    if r[3] == "3":
        why.update({kind(x) + (", landed" if "(landed on master" in x else "") for x in r[6].split(" | ") if x})
print("refused for:")
for k, c in why.most_common(30):
    print(f"{c:6} {100 * c / n:5.1f}%  {k}")
