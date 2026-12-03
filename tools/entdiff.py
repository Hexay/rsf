#!/usr/bin/env python3
"""Entities sends of an ab-bytes.sh result against vanilla's: which moved closer, which farther.

  entdiff.py DIR [ENTRY…]                     moved sends (A != B) by prefab: closer / farther / same
  entdiff.py DIR ENTRY --show N               the first N farther (then 2 closer) sends: vanilla, A, B

DIR is ab-bytes.sh's --out (a/<entry>/, b/<entry>/; DIFF entries only unless --keep-runs);
vanilla is out/regress/<entry>/tap.jsonl. A send is paired with vanilla's by (conn ordinal,
entity uid, k-th send of that uid to that conn): only save-loaded entities, which keep
vanilla's ids. Distance: differing bytes of the ProtoBuf.Entity over the common length, plus
the length difference (the `num` counter is left out).
"""
import collections
import json
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
REGRESS = ROOT / "out" / "regress"
STRINGS = ROOT / "out" / "truth" / "26139947" / "stringpool.json"


def varint(b, i):
    n = s = 0
    while True:
        x = b[i]
        i += 1
        n |= (x & 0x7F) << s
        s += 7
        if not x & 0x80:
            return n, i


def head(entity):
    """uid and prefab id from the BaseNetworkable at the start of a ProtoBuf.Entity."""
    try:
        if entity[0] != 0x0A:
            return None, None
        ln, i = varint(entity, 1)
        end, vals = i + ln, {}
        while i < end:
            tag, i = varint(entity, i)
            v, i = varint(entity, i)
            vals[tag >> 3] = v
        return vals.get(1), vals.get(3)
    except IndexError:
        return None, None


def sends(path, conn_order):
    out, seen = {}, collections.Counter()
    for line in open(path):
        r = json.loads(line)
        if r.get("dir") != "out" or r.get("type") != "Entities":
            continue
        c = conn_order(r["conn"])
        if c is None:
            continue
        entity = bytes.fromhex(r["raw"])[5:]
        uid, _ = head(entity)
        if uid is None:
            continue
        out[(c, uid, seen[(c, uid)])] = entity
        seen[(c, uid)] += 1
    return out


def dist(a, b):
    m = min(len(a), len(b))
    return sum(a[i] != b[i] for i in range(m)) + abs(len(a) - len(b))


def sides(d, entry):
    """vanilla, A and B sends of one entry, or None when a side is missing."""
    tap, rep = REGRESS / entry / "tap.jsonl", d / "b" / entry / "report.txt"
    if not (tap.exists() and rep.exists() and (d / "a" / entry / "ours.jsonl").exists()):
        return None
    ours_of = {}
    for line in open(rep):
        m = re.match(r"conn (\d+) \(ours (\d+),", line)
        if m:
            ours_of[int(m[1])] = int(m[2])
    own = lambda c: int(c)  # noqa: E731
    return (sends(tap, lambda c: ours_of.get(int(c))), sends(d / "a" / entry / "ours.jsonl", own),
            sends(d / "b" / entry / "ours.jsonl", own))


def moved(v, a, b):
    for k in sorted(v.keys() & a.keys() & b.keys()):
        if a[k] != b[k]:
            yield k, dist(v[k], a[k]), dist(v[k], b[k])


def summary(d, entries):
    names = dict(json.load(open(STRINGS))["byId"])
    by = collections.defaultdict(lambda: [0, 0, 0, set()])
    tot = [0, 0, 0]
    for entry in entries:
        s = sides(d, entry)
        if not s:
            continue
        v, a, b = s
        for k, da, db in moved(v, a, b):
            i = 0 if db < da else 1 if db > da else 2
            p = names.get(head(v[k])[1], "?").rsplit("/", 1)[-1]
            by[p][i] += 1
            by[p][3].add(entry)
            tot[i] += 1
    print("moved sends: closer %d farther %d same-distance %d" % tuple(tot))
    for p, s in sorted(by.items(), key=lambda x: -(x[1][0] + x[1][1])):
        print("%-48s closer %6d farther %6d same %5d entries %d" % (p, s[0], s[1], s[2], len(s[3])))


def show(d, entry, n):
    v, a, b = sides(d, entry)
    rows = list(moved(v, a, b))
    farther = [k for k, da, db in rows if db > da]
    closer = [k for k, da, db in rows if db < da]
    print("%s: moved %d closer %d farther %d" % (entry, len(rows), len(closer), len(farther)))
    for tag, keys in (("farther", farther[:n]), ("closer", closer[:2])):
        for k in keys:
            print("%s conn %d uid %d send %d\n  V %s\n  A %s\n  B %s" % (tag, *k, v[k].hex(), a[k].hex(), b[k].hex()))


def main():
    args = sys.argv[1:]
    if not args:
        sys.exit(__doc__)
    d = pathlib.Path(args[0])
    if not (d / "b").is_dir():
        sys.exit("%s: no b/ run dirs (ab-bytes.sh produced no DIFF entries, or did not run)" % d)
    if "--show" in args:
        i = args.index("--show")
        return show(d, args[1], int(args[i + 1]))
    entries = args[1:] or sorted(p.name for p in (d / "b").iterdir() if p.is_dir())
    summary(d, entries)


main()
