#!/usr/bin/env python3
"""Split each miner job label's wall into lock queue wait, lock hold and unlocked time.

usage: python3 -I split.py <mine.json from mine-transcripts.py --json> [out/.locks.log]
A lock record belongs to a job when it was requested inside the job's span from a worktree the
job's command names. Overlapping holds inside one job are merged, so a job never counts > its wall.
"""
import collections
import json
import re
import sys

sys.path.insert(0, __file__.rsplit('/', 1)[0])
from locks import parse  # noqa: E402


def union(iv):
    out = 0
    end = None
    for a, b in sorted(iv):
        if end is None or a > end:
            out += b - a
            end = b
        elif b > end:
            out += b - end
            end = b
    return out


def main():
    mine = json.load(open(sys.argv[1]))
    recs = parse(sys.argv[2] if len(sys.argv) > 2 else 'out/.locks.log')
    by_wt = collections.defaultdict(list)
    for r in recs:
        by_wt[r['wt']].append(r)
    agg = collections.defaultdict(lambda: [0, 0, 0, 0, 0])  # jobs, wall, queue, hold, blocked
    for a in mine:
        if a['label'] == 'main':
            continue
        for j in a['jobs']:
            lab = j['label']
            if not lab.startswith('Bash'):
                continue
            wts = set(re.findall(r'/srv/agents/work/(rf-[\w.-]+)', j['cmd']))
            # a `cd X && …` job without the path spelled out again: its worktree is the cd target
            mine_recs = [r for w in wts for r in by_wt.get(w, ()) if j['t0'] - 5 <= r['req'] <= j['t1']]
            q = union([(r['req'], r['acq']) for r in mine_recs])
            h = union([(r['acq'], min(r['rel'], j['t1'])) for r in mine_recs])
            g = agg[lab]
            g[0] += 1
            g[1] += j['t1'] - j['t0']
            g[2] += min(q, j['t1'] - j['t0'])
            g[3] += min(h, j['t1'] - j['t0'])
    print('| job label | jobs | job wall h | lock queue h | lock hold h | unlocked h |')
    print('|---|---:|---:|---:|---:|---:|')
    for lab, (n, w, q, h, _) in sorted(agg.items(), key=lambda kv: -kv[1][1]):
        if w < 900:
            continue
        print(f'| {lab[6:]} | {n} | {w / 3600:.1f} | {q / 3600:.1f} | {h / 3600:.1f} | {max(0, w - q - h) / 3600:.1f} |')


if __name__ == '__main__':
    main()
