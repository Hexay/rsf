#!/usr/bin/env python3
"""Classify an ab-bytes.sh result's ours.jsonl differences (tools/README.md).

  ab-classify.py DIR                    per (message type, RPC id | first byte): lines, entries
  ab-classify.py DIR ENTRY KEY [N]      the first N differing messages of KEY in ENTRY, A and B
                                        around the first differing byte
DIR is ab-bytes.sh's --out (it holds a/<entry>/ and b/<entry>/).
"""
import collections
import json
import pathlib
import sys


def key_of(msg):
    raw = msg.get("raw", "")
    return raw[18:26] if msg.get("type") == "RPCMessage" else raw[:2]


def pairs(d, entry):
    a, b = d / "a" / entry / "ours.jsonl", d / "b" / entry / "ours.jsonl"
    if not a.exists() or not b.exists():
        return None
    return a.read_text().splitlines(), b.read_text().splitlines()


def summary(d):
    lines, where = collections.Counter(), collections.defaultdict(set)
    for entry in sorted(p.name for p in (d / "a").iterdir()):
        got = pairs(d, entry)
        if not got or got[0] == got[1]:
            continue
        la, lb = got
        if len(la) != len(lb):
            lines[("LINECOUNT", "")] += 1
            where[("LINECOUNT", "")].add(entry)
        for x, y in zip(la, lb):
            if x != y:
                m = json.loads(x)
                k = (m.get("type", "?"), key_of(m))
                lines[k] += 1
                where[k].add(entry)
    for k, n in lines.most_common(40):
        print(n, k, len(where[k]), sorted(where[k])[:6])


def show(d, entry, key, n):
    la, lb = pairs(d, entry) or ([], [])
    shown = 0
    for i, (x, y) in enumerate(zip(la, lb)):
        if x == y:
            continue
        ma, mb = json.loads(x), json.loads(y)
        if key_of(ma) != key:
            continue
        ra, rb = ma.get("raw", ""), mb.get("raw", "")
        j = next((k for k in range(min(len(ra), len(rb))) if ra[k] != rb[k]), min(len(ra), len(rb)))
        print(f"line {i + 1} t={ma.get('t')} type={ma.get('type')} len {len(ra) // 2}/{len(rb) // 2} at byte {j // 2}")
        print("  A", ra[max(0, j - 40):j + 40])
        print("  B", rb[max(0, j - 40):j + 40])
        shown += 1
        if shown >= n:
            break


if __name__ == "__main__":
    if len(sys.argv) == 2:
        summary(pathlib.Path(sys.argv[1]))
    elif len(sys.argv) in (4, 5):
        show(pathlib.Path(sys.argv[1]), sys.argv[2], sys.argv[3], int(sys.argv[4]) if len(sys.argv) == 5 else 3)
    else:
        sys.exit(__doc__)
