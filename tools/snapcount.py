"""Ordered/unordered `Entities` snapshots per (connection, entity): vanilla's window vs ours.

usage:
  snapcount.py <entry dir> <run dir>                       per-connection ordered/unordered counts
  snapcount.py <entry dir> <run dir> --ent ID...           every snapshot of those entities (vanilla ids)
  snapcount.py <entry dir> <run dir> --t A B               every snapshot in [A, B] s after the window origin
  snapcount.py <entry dir> <run dir> --diff                (conn, entity) pairs whose counts differ
  snapcount.py --cmp <entry dir> <base run> <head run> [N] L1 distance to vanilla's counts, base vs head,
                                                           over the pairs that moved; N moved lines shown

<entry dir> holds tap.jsonl (out/regress/<entry>); a run dir holds report.json, ours.jsonl and
idmap.json (copy it out of out/regress first: other runs prune it). Ours is aligned per connection on
that connection's first snapshot (its PlayerInit join), not on the window marks: a window opening
before the join otherwise slides ours' tail past vanilla's end (ai8-herd: 13.2 s).
"""
import json
import sys
from collections import Counter, defaultdict

UNORDERED = 0xFFFFFFFF


def varint(b, i):
    v = s = 0
    while True:
        x = b[i]
        i += 1
        v |= (x & 0x7F) << s
        s += 7
        if x < 0x80:
            return v, i


def skip(b, i, tag):
    """Past a field's value; None when the wire type is unknown."""
    wt = tag & 7
    if wt == 0:
        return varint(b, i)[1]
    if wt == 2:
        n, i = varint(b, i)
        return i + n
    return {5: i + 4, 1: i + 8}.get(wt)


def uid_of(raw):
    """(ordering num, entity uid) of an `Entities` message's raw bytes."""
    b = bytes.fromhex(raw)
    num = int.from_bytes(b[1:5], "little")
    i = 5
    while i is not None and i < len(b):
        tag, i = varint(b, i)
        if tag == 0x0A:
            ln, j = varint(b, i)
            end = j + ln
            while j is not None and j < end:
                t2, j = varint(b, j)
                if t2 == 0x08:
                    return num, varint(b, j)[0]
                j = skip(b, j, t2)
            return num, None
        i = skip(b, i, tag)
    return num, None


def rows(path, conns):
    """(t, conn, uid, unordered) of every server `Entities` to a mapped connection."""
    out = []
    with open(path) as f:
        for line in f:
            if '"Entities"' not in line:
                continue
            r = json.loads(line)
            if r.get("dir") != "out" or r.get("type") != "Entities" or r["conn"] not in conns:
                continue
            num, uid = uid_of(r["raw"])
            out.append((r["t"], conns[r["conn"]], uid, num == UNORDERED))
    return out


def first_by_conn(rs):
    first = {}
    for t, c, _, _ in rs:
        first[c] = min(t, first.get(c, t))
    return first


def load(entry, run):
    """Vanilla's and ours' rows inside the window, t from the window origin, ours in vanilla ids."""
    rep = json.load(open(f"{run}/report.json"))
    w = rep["window"]
    vmap = {c["conn"]: c["conn"] for c in rep["connections"]}
    omap = {c["ours_conn"]: c["conn"] for c in rep["connections"] if c.get("ours_conn") is not None}
    van_all, ours_all = rows(f"{entry}/tap.jsonl", vmap), rows(f"{run}/ours.jsonl", omap)
    fv, fo = first_by_conn(van_all), first_by_conn(ours_all)
    o, e = w["origin"], w["end"]
    van = [(t - o, c, u, un) for t, c, u, un in van_all if o <= t <= e]
    try:
        back = {v: int(k) for k, v in json.load(open(f"{run}/idmap.json")).get("net", {}).items()}
    except FileNotFoundError:
        back = {}
    ours = []
    for t, c, u, un in ours_all:
        tv = t - fo[c] + fv[c] if c in fv else t - w["ours_origin"] + o
        if o <= tv <= e:
            ours.append((tv - o, c, back.get(u, u), un))
    return van, ours


def counts(rs):
    return Counter((c, u, un) for _, c, u, un in rs)


def pair(cnt, c, u):
    return cnt[(c, u, False)], cnt[(c, u, True)]


def dist(a, b):
    return abs(a[0] - b[0]) + abs(a[1] - b[1])


def cmp(entry, base, head, shown):
    van, b = load(entry, base)
    _, h = load(entry, head)
    cv, cb, ch = counts(van), counts(b), counts(h)
    keys = sorted({(c, u) for c, u, _ in cb} | {(c, u) for c, u, _ in ch})
    conns = sorted({c for c, _ in keys})
    moved = []
    for c, u in keys:
        v, x, y = pair(cv, c, u), pair(cb, c, u), pair(ch, c, u)
        if x != y:
            moved.append((conns.index(c), u, v, x, y, dist(x, v), dist(y, v)))
    line = lambda m: (f"  conn#{m[0]} ent {m[1]}: vanilla {m[2][0]}/{m[2][1]} base {m[3][0]}/{m[3][1]} "
                      f"head {m[4][0]}/{m[4][1]} dist {m[5]}->{m[6]}")
    tb, th = sum(m[5] for m in moved), sum(m[6] for m in moved)
    print(f"{entry.rstrip('/').rsplit('/', 1)[-1]}: {len(moved)} (conn,ent) moved; "
          f"L1 to vanilla (ordered/unordered counts) {tb} -> {th}")
    for m in moved[:shown]:
        print(line(m))
    worse = [m for m in moved if m[6] > m[5]]
    print(f"  worse: {len(worse)}")
    for m in worse[:8]:
        print(line(m))


def show(rs_by_side, keep):
    for side, rs in rs_by_side:
        for t, c, u, un in rs:
            if keep(t, u):
                print(f"{side:7} {t:9.3f} conn {c} ent {u} {'unordered' if un else 'ordered'}")


def main():
    a = sys.argv[1:]
    if a[0] == "--cmp":
        return cmp(a[1], a[2], a[3], int(a[4]) if len(a) > 4 else 0)
    van, ours = load(a[0], a[1])
    rest = a[2:]
    sides = (("vanilla", van), ("ours", ours))
    if "--t" in rest:
        lo, hi = float(rest[rest.index("--t") + 1]), float(rest[rest.index("--t") + 2])
        return show(sides, lambda t, u: lo <= t <= hi)
    if "--ent" in rest:
        ents = {int(x) for x in rest[rest.index("--ent") + 1:] if x.isdigit()}
        return show(sides, lambda t, u: u in ents)
    if "--diff" in rest:
        cv, co = counts(van), counts(ours)
        for c, u in sorted({(c, u) for c, u, _ in cv} | {(c, u) for c, u, _ in co}):
            x, y = pair(cv, c, u), pair(co, c, u)
            if x != y and sum(x) and sum(y):
                print(f"conn {c} ent {u}: vanilla ord/unord {x[0]}/{x[1]}  ours {y[0]}/{y[1]}")
        return
    for side, rs in sides:
        per = defaultdict(lambda: [0, 0])
        for _, c, _, un in rs:
            per[c][un] += 1
        for c in sorted(per):
            print(f"{side:7} conn {c}: ordered {per[c][0]} unordered {per[c][1]}")


if __name__ == "__main__":
    main()
