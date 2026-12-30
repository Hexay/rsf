"""Actions right in one full run and wrong in a later one: a recording's totals can hide them behind a fix.

usage: newly-wrong.py <before> <now>   (two out/ab-runs/<run> dirs with b/<entry>/report.json; tools/nightly.sh)
One `NEWLY <entry> (<conn>, <n>) missing … extra …` line each, then `fixed N, newly wrong N, not compared N: <entries>`.
det-* entries are judged by their prefix, not here.
"""
import json
import sys
from pathlib import Path


def wrong(report):
    r = json.loads(report.read_text())
    return {(c["conn"], a["n"]): a for c in r.get("connections", []) for a in c["report"]["actions"]
            if not a.get("unmapped") and (a.get("missing") or a.get("extra"))}


def main():
    before, now = (Path(p) / "b" for p in sys.argv[1:3])
    fixed = new = 0
    alone = []
    for rep in sorted(now.glob("*/report.json")):
        e = rep.parent.name
        if e.startswith("det-"):
            continue
        old = before / e / "report.json"
        if not old.is_file():
            alone.append(e)
            continue
        a, b = wrong(old), wrong(rep)
        fixed += len(a.keys() - b.keys())
        new += len(b.keys() - a.keys())
        for k in sorted(b.keys() - a.keys()):
            print(f"NEWLY {e} {k} missing {str(b[k].get('missing'))[:110]} extra {str(b[k].get('extra'))[:110]}")
    print(f"fixed {fixed}, newly wrong {new}, not compared {len(alone)}: {' '.join(alone)[:400]}")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    main()
