#!/usr/bin/env python3
"""Player snapshot field gaps, vanilla vs ours: per entry, the player `Entities` sends where vanilla
carries a field ours lacks ("missing") or the reverse ("extra"), for baseEntity.rot and
basePlayer.persistantData / missions / reputation / mounted. A vanilla send pairs with ours' send
of the same uid to the same connection nearest in window time, within --tol seconds (default 0.05);
unpaired sends count as neither. "(first)" counts each (conn, uid)'s first vanilla send only.
usage: playerfields.py <regress dir> <run root> <entry>… [--tol S] [--show N]
       (run root: <root>/<entry>/{ours.jsonl,report.txt}, an ab-bytes --keep-runs side)"""
import bisect
import collections
import json
import os
import re
import sys

FIELDS = {"rot": (2, 2), "persistantData": (3, 10), "missions": (3, 28), "reputation": (3, 26), "mounted": (3, 22)}


def varint(b, i):
    r = s = 0
    while True:
        r |= (b[i] & 0x7F) << s
        s += 7
        i += 1
        if b[i - 1] < 0x80:
            return r, i


def fields(b):
    i = 0
    while i < len(b):
        k, i = varint(b, i)
        f, w = k >> 3, k & 7
        if w == 0:
            v, i = varint(b, i)
        elif w == 5:
            v, i = None, i + 4
        elif w == 1:
            v, i = None, i + 8
        elif w == 2:
            n, i = varint(b, i)
            v, i = b[i:i + n], i + n
        else:
            return
        yield f, v


def player_sends(path, conns):
    """{(conn, uid): [(window t, {present field names}), …]} for player snapshots to `conns`."""
    out = collections.defaultdict(list)
    t0 = None
    with open(path) as fh:
        for line in fh:
            if '"Entities"' not in line:
                continue
            r = json.loads(line)
            t0 = r["t"] if t0 is None else t0
            c = str(r.get("conn"))
            if r.get("dir") != "out" or c not in conns:
                continue
            try:
                top = {}
                for f, v in fields(bytes.fromhex(r["raw"])[5:]):
                    top.setdefault(f, v)
                if not isinstance(top.get(3), bytes):
                    continue
                uid = dict(fields(top[1])).get(1)
                sub = {2: {f for f, _ in fields(top.get(2) or b"")}, 3: {f for f, _ in fields(top[3])}}
            except (IndexError, KeyError):
                continue
            out[(conns[c], uid)].append((r["t"] - t0, {n for n, (m, f) in FIELDS.items() if f in sub[m]}))
    return out


def nearest(ts, t):
    i = bisect.bisect_left(ts, t)
    return min((j for j in (i - 1, i) if 0 <= j < len(ts)), key=lambda j: abs(ts[j] - t), default=None)


def gaps(v, o, tol):
    """[(label, key, vanilla t, ours t)] per field presence that differs on a time-paired send."""
    out = []
    for key, vs in v.items():
        os_ = o.get(key, [])
        ts = [t for t, _ in os_]
        for k, (t, fv) in enumerate(vs):
            j = nearest(ts, t)
            if j is None or abs(ts[j] - t) > tol:
                continue
            fo = os_[j][1]
            first = " (first)" if k == 0 else ""
            out += [(f"{n} missing{first}", key, t, ts[j]) for n in fv - fo]
            out += [(f"{n} extra{first}", key, t, ts[j]) for n in fo - fv]
    return out


def main(argv):
    tol, show, rest = 0.05, 0, []
    it = iter(argv)
    for a in it:
        if a == "--tol":
            tol = float(next(it))
        elif a == "--show":
            show = int(next(it))
        else:
            rest.append(a)
    if len(rest) < 3:
        sys.exit(__doc__)
    regress, root, *entries = rest
    total = collections.Counter()
    hit = collections.defaultdict(set)
    for e in entries:
        rep = os.path.join(root, e, "report.txt")
        if not os.path.isfile(rep):
            continue
        with open(rep) as fh:
            vconns = {m[1]: m[2] for m in re.finditer(r"^conn (\d+) \(ours (\d+),", fh.read(), re.M)}
        v = player_sends(os.path.join(regress, e, "tap.jsonl"), vconns)
        o = player_sends(os.path.join(root, e, "ours.jsonl"), {k: k for k in vconns.values()})
        g = gaps(v, o, tol)
        c = collections.Counter(label for label, *_ in g)
        for k, n in c.items():
            total[k] += n
            hit[k].add(e)
        if c:
            print(e, dict(c))
            for label, key, vt, ot in g[:show]:
                print(f"  {label}: conn {key[0]} uid {key[1]} vanilla t={vt:.3f} ours t={ot:.3f}")
    print(f"\ntotal over {len(entries)} entries (paired within {tol} s):")
    for k, n in total.most_common():
        print(f"{n:>6} sends in {len(hit[k]):>3} entries  {k}")


if __name__ == "__main__":
    main(sys.argv[1:])
