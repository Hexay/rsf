#!/usr/bin/env python3
"""Walk a vanilla rand.jsonl's draw chain: each top-level record's s0 against the previous one's s1 (Unity's
xorshift128). A gap there is Random use the tap didn't record.

  randchain.py <rand.jsonl> [--segment all|boot|load|run]

A record spans its whole call, nested hooked calls included, and is written when the call returns: a depth-d
record follows its deeper children and starts before them. Only depth-0 records chain; nested ones are checked
to lie inside their parent's span. A break is classified as
  advance k   k draws no hooked call recorded (s0 is s1 stepped k times, k <= 5000)
  restore     s0 is an earlier record's s1 (Random.state set back)
  reseed      neither: an InitState(x) or a state set the tap didn't log
Segments split at the InitState(1) state (DET_SEED's first s0): boot, StartServer's load, then the run from the
start frame's reseed. Non-draw records (clock records, `cal`) carry no s1 and are counted, not walked.
"""
import argparse
import collections
import json

M = 0xFFFFFFFF
MAX_ADVANCE = 5000


def step(s):
    x, y, z, w = s
    t = (x ^ (x << 11)) & M
    return [y, z, w, (w ^ (w >> 19) ^ t ^ (t >> 8)) & M]


def advance(a, b):
    s = a
    for k in range(MAX_ADVANCE + 1):
        if s == b:
            return k
        s = step(s)
    return None


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument('rand')
    ap.add_argument('--segment', default='load', choices=['all', 'boot', 'load', 'run'])
    a = ap.parse_args()
    names = ['boot', 'load', 'run']
    seg, seed, prev, seen = 0, None, None, {}
    tops, nested, records = collections.Counter(), collections.Counter(), collections.Counter()
    breaks, outside = [], []
    pending = []  # nested records awaiting their parent: (line, site, s0, s1)
    for i, line in enumerate(open(a.rand), 1):
        r = json.loads(line)
        name = names[min(seg, 2)]
        if 's1' not in r:
            records[name] += 1
            continue
        if seed is None:
            seed = r['s0']
        elif r['s0'] == seed and r.get('depth', 0) == 0:
            seg, prev, pending = seg + 1, None, []
            name = names[min(seg, 2)]
        if a.segment not in ('all', name):
            continue
        if r.get('depth', 0) > 0:
            nested[name] += 1
            pending.append((i, r.get('site'), r['s0'], r['s1']))
            continue
        tops[name] += 1
        for c in pending:  # a child starts at or after its parent's s0 and ends at or before its s1
            if advance(r['s0'], c[2]) is None or advance(c[3], r['s1']) is None:
                outside.append((c[0], c[1], i, r.get('site')))
        pending = []
        if prev is not None and r['s0'] != prev:
            k = advance(prev, r['s0'])
            back = seen.get(tuple(r['s0']))
            kind = f'advance {k}' if k else f'restore to line {back}' if back else 'reseed'
            breaks.append((i, name, r.get('site'), kind))
        seen.setdefault(tuple(r['s1']), i)
        prev = r['s1']
    for s in names:
        if tops[s] or nested[s]:
            print(f"{s}: {tops[s]} top-level records, {nested[s]} nested, {records[s]} non-draw records")
    kinds = collections.Counter(b[3].split()[0] for b in breaks)
    print(f"breaks: {len(breaks)} ({', '.join(f'{k} {n}' for k, n in kinds.most_common()) or 'none'})")
    for i, s, site, kind in breaks:
        print(f"  line {i} [{s}] before {site}: {kind}")
    print(f"nested records outside their parent's span: {len(outside)}")
    for c, cs, p, ps in outside[:20]:
        print(f"  line {c} {cs} in line {p} {ps}")


if __name__ == '__main__':
    main()
