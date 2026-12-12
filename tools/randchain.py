#!/usr/bin/env python3
"""Walk a vanilla rand.jsonl's draw chain: each draw's s0 against the previous draw's s1 (Unity's xorshift128).

  randchain.py <rand.jsonl> [--segment all|boot|load|run]

A break is classified as
  advance k   k draws the tap didn't record (s0 is s1 stepped k times, k <= 5000)
  restore     s0 is an earlier draw's s1 (Random.state saved and set back; nothing lost)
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
    for k in range(1, MAX_ADVANCE + 1):
        s = step(s)
        if s == b:
            return k
    return None


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument('rand')
    ap.add_argument('--segment', default='load', choices=['all', 'boot', 'load', 'run'])
    a = ap.parse_args()
    names = ['boot', 'load', 'run']
    seg, seed, prev, seen = 0, None, None, {}
    draws, records = collections.Counter(), collections.Counter()
    breaks = []
    for i, line in enumerate(open(a.rand), 1):
        r = json.loads(line)
        if 's1' not in r:
            records[(names[min(seg, 2)], r.get('clock', 'cal' if 'cal' in r else '?'))] += 1
            continue
        if seed is None:
            seed = r['s0']
        elif r['s0'] == seed:
            seg, prev = seg + 1, None
        name = names[min(seg, 2)]
        if a.segment in ('all', name):
            draws[name] += 1
            if prev is not None and r['s0'] != prev:
                k = advance(prev, r['s0'])
                back = seen.get(tuple(r['s0']))
                kind = f'advance {k}' if k else f'restore to line {back}' if back else 'reseed'
                breaks.append((i, name, r.get('site'), kind))
        seen.setdefault(tuple(r['s1']), i)
        prev = r['s1']
    for s in names:
        if draws[s]:
            print(f"{s}: {draws[s]} draws, {sum(n for (g, _), n in records.items() if g == s)} non-draw records")
    kinds = collections.Counter(b[3].split()[0] for b in breaks)
    print(f"breaks: {len(breaks)} ({', '.join(f'{k} {n}' for k, n in kinds.most_common())})")
    for i, s, site, kind in breaks:
        print(f"  line {i} [{s}] before {site}: {kind}")


if __name__ == '__main__':
    main()
