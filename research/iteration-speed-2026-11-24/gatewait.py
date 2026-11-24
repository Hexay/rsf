#!/usr/bin/env python3
"""What each ab-bytes gate wait sat behind: merge waves (build phase = merge-pending, then regress) vs other gate holds.

usage: python3 -I gatewait.py [--since 'YYYY-MM-DD HH:MM'] [--until …] [--log out/.locks.log] [--logs out/coord/logs]
A waiting second counts once: merge wave first (it blocks every gate request), else the gate holder's kind, else idle.
"""
import argparse
import datetime as dt
import glob
import os
import re
import statistics

HEAD = re.compile(r'^(build|gate|vanilla|heavy) (\d+) (\d+|-) (\d+) rc=(\d+) (\S+) (.*)$')


def holds(path):
    for line in open(path, errors='replace'):
        if m := HEAD.match(line):
            lock, req, acq, rel, _, wt, cmd = m.groups()
            if lock == 'gate':
                yield int(req), int(acq) if acq != '-' else int(rel), int(rel), wt, cmd


def waves(logs):
    for p in glob.glob(f'{logs}/wave*.log'):
        secs = [int(x) for x in re.findall(r'^\[(\d+)s\]', open(p, errors='replace').read(), re.M)]
        end = os.path.getmtime(p)
        yield end - max(secs, default=0), end


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--log', default='out/.locks.log')
    ap.add_argument('--logs', default='out/coord/logs')
    ap.add_argument('--since', default='2026-11-24 12:00')
    ap.add_argument('--until')
    a = ap.parse_args()
    utc = dt.timezone.utc
    s = dt.datetime.fromisoformat(a.since).replace(tzinfo=utc).timestamp()
    u = dt.datetime.fromisoformat(a.until).replace(tzinfo=utc).timestamp() if a.until else 1e12
    hs = list(holds(a.log))
    wv = list(waves(a.logs))
    ab = [h for h in hs if 'ab-bytes' in h[4] and s <= h[0] < u]
    others = [(h[1], h[2], 'merge regress' if h[3] == 'rustframework' else 'ab-bytes' if 'ab-bytes' in h[4] else 'other gate')
              for h in hs if h[2] > s]
    tot = {'merge wave': 0, 'ab-bytes': 0, 'other gate': 0, 'merge regress': 0, 'free (handoff)': 0}
    waits, runs = [], []
    for req, acq, rel, wt, _ in ab:
        waits.append(acq - req)
        runs.append(rel - acq)
        for t in range(req, acq):
            if any(w0 <= t < w1 for w0, w1 in wv):
                tot['merge wave'] += 1
                continue
            k = next((k for h0, h1, k in others if h0 <= t < h1), 'free (handoff)')
            tot[k] += 1
    print(f'ab-bytes since {a.since}: {len(ab)} runs, wait median {statistics.median(waits) / 60:.0f} min '
          f'(max {max(waits) / 60:.0f}), run median {statistics.median(runs) / 60:.1f} min')
    for k, v in sorted(tot.items(), key=lambda kv: -kv[1]):
        print(f'  waiting behind {k:15s} {v / 3600:5.2f} h  {100 * v / max(1, sum(tot.values())):3.0f}%')


if __name__ == '__main__':
    main()
