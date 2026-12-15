"""The edits of kinds.toml, applied to a source tree (tools/fastloop/compare.sh kinds).

usage: kinds.py list <kinds.toml>                        <kind>\t<expect>\t<file>\t<seen|unseen>
       kinds.py apply <kinds.toml> <src dir> <kind>…     `same`: every edit that expects it
       kinds.py diff <outcomes> <outcomes>               the rows that differ; exit 1 when any does
       kinds.py unseen <base obs> <new obs>              exit 1 when some observation differs
"""
import json, sys, tomllib
from pathlib import Path

# a wall-clock value in its save: two runs of one binary differ (report.py)
UNSTABLE = "BasePlayer.EndActiveConversation"


def edits(path):
    return tomllib.loads(Path(path).read_text())["edit"]


def apply(path, src, kinds):
    want = [e for e in edits(path) if e["kind"] in kinds or ("same" in kinds and e["expect"] == "same")]
    for e in want:
        f = Path(src) / e["file"]
        text = f.read_text()
        if text.count(e["old"]) != 1:
            sys.exit(f"kinds: {e['kind']}: `old` occurs {text.count(e['old'])} times in {e['file']}; refresh kinds.toml")
        f.chmod(0o644)
        f.write_text(text.replace(e["old"], e["new"]))


def rows(path):
    out = {}
    for line in open(path):
        r = json.loads(line)
        if r["fn"] != UNSTABLE:
            out[r["fn"], r["src"]] = (r["outcome"], r["why"])
    return out


def main():
    mode, *a = sys.argv[1:]
    if mode == "list":
        for e in edits(a[0]):
            print(e["kind"], e["expect"], e["file"], "unseen" if e.get("unseen") else "seen", sep="\t")
    elif mode == "apply":
        apply(a[0], a[1], a[2:])
    elif mode == "diff":
        x, y = rows(a[0]), rows(a[1])
        bad = [k for k in sorted(x.keys() | y.keys()) if x.get(k) != y.get(k)]
        for k in bad[:12]:
            print(*k, x.get(k), y.get(k))
        print(f"{len(bad)} of {len(x.keys() | y.keys())} outcomes differ")
        return 1 if bad else 0
    elif mode == "unseen":
        x, y = ([l for l in open(p, errors="replace") if not l.startswith(UNSTABLE)] for p in a)
        return 1 if x != y else 0
    return 0


sys.exit(main())
