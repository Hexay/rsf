#!/usr/bin/env python3
"""Census of the server's `pins: dropped` warn lines over an ab-bytes --keep-runs side.

A dropped pin counts as MISSING only when vanilla sent its uid and ours sent no counterpart: not the
uid, not idmap's pair, and no entity of the same prefab within NEAR of vanilla's first-send position
(one ours entity per pin). The position pair covers ours' aside ids (map markers, `NetIds::aside`)
and in-window uids shifted by an earlier divergence; idmap only exists for windows with end saves.
Prints per (prefab, reason, boot|timed): pins, missing, entries with a miss; then entries by misses.

usage: tools/dropcensus.py <ab out dir>/b <regress dir> [--show SUBSTR]   (--show: list each miss)
"""
import argparse
import collections
import json
import os
import re
import struct

LINE = re.compile(r"pins: dropped (\d+) (\S+) at (None|Some\([^)]*\)): (.*)$")
NEAR = 1.0


def varint(b, i):
    r = s = 0
    while True:
        r |= (b[i] & 0x7F) << s
        s += 7
        i += 1
        if b[i - 1] < 0x80:
            return r, i


def fields(b):
    i, out = 0, {}
    while i < len(b):
        k, i = varint(b, i)
        w = k & 7
        if w == 0:
            v, i = varint(b, i)
        elif w == 2:
            n, i = varint(b, i)
            v, i = b[i:i + n], i + n
        elif w == 5:
            v, i = b[i:i + 4], i + 4
        elif w == 1:
            v, i = b[i:i + 8], i + 8
        else:
            break
        out.setdefault(k >> 3, v)
    return out


def first_sends(path):
    """uid -> (prefab, position) of each uid's first Entities send."""
    out = {}
    for raw in open(path):
        if '"Entities"' not in raw:
            continue
        r = json.loads(raw)
        if r.get("dir") != "out":
            continue
        try:
            e = fields(bytes.fromhex(r["raw"])[5:])
            bn = fields(e.get(1, b""))
            pos = fields(fields(e.get(2, b"")).get(1, b""))
            xyz = tuple(struct.unpack("<f", pos[k])[0] if k in pos else 0.0 for k in (1, 2, 3))
        except (IndexError, struct.error):
            continue
        uid = bn.get(1)
        if isinstance(uid, int) and uid not in out:
            out[uid] = (bn.get(3), xyz)
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("root")
    ap.add_argument("regress")
    ap.add_argument("--show", default="")
    a = ap.parse_args()
    pins, missing = collections.Counter(), collections.Counter()
    miss_entries, per_entry = collections.defaultdict(set), collections.Counter()
    for entry in sorted(os.listdir(a.root)):
        log = os.path.join(a.root, entry, "server.log")
        if not os.path.isfile(log):
            continue
        drops = []
        for raw in open(log, errors="replace"):
            m = LINE.search(raw)
            if m:
                drops.append((int(m[1]), (m[2], m[4].strip(), "boot" if m[3] == "None" else "timed")))
        if not drops:
            continue
        tap = os.path.join(a.regress, entry, "tap.jsonl")
        v = first_sends(tap) if os.path.isfile(tap) else {}
        o = first_sends(os.path.join(a.root, entry, "ours.jsonl"))
        idmap = os.path.join(a.root, entry, "idmap.json")
        net = json.load(open(idmap)).get("net", {}) if os.path.isfile(idmap) else {}
        claimed = set(o) & set(v)
        for uid, k in drops:
            pins[k] += 1
            if uid not in v or uid in o or net.get(str(uid)) in o:
                continue
            prefab, at = v[uid]
            near = [u for u, (p, xyz) in o.items() if p == prefab and u not in claimed and max(abs(x - y) for x, y in zip(xyz, at)) <= NEAR]
            if near:
                claimed.add(near[0])
                continue
            missing[k] += 1
            miss_entries[k].add(entry)
            per_entry[entry] += 1
            if a.show and a.show in k[0]:
                print("MISS", entry, uid, *k)
    print(f"{'pins':>5} {'missing':>7} {'entries':>7}  when   prefab — reason")
    for k, n in sorted(pins.items(), key=lambda x: (-missing[x[0]], -x[1])):
        print(f"{n:>5} {missing[k]:>7} {len(miss_entries[k]):>7}  {k[2]:<6} {k[0]} — {k[1]}")
    print(f"\n{sum(missing.values())} missing of {sum(pins.values())} dropped, in {len(per_entry)} entries; top:")
    for e, n in per_entry.most_common(15):
        print(f"{n:>5} {e}")


if __name__ == "__main__":
    main()
