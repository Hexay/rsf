"""Agent-hours per day from the coordinator session's subagent transcripts.

Usage: python3 tp-agents.py [session_dir] > agents-daily.csv
Columns: day, agents started, wall h (first..last record, split by day), active h (gaps <= 10 min),
output tokens (M). Wall time includes waits on locks/jobs; active excludes long idle gaps.
"""
import datetime as dt
import glob
import json
import os
import sys
from collections import defaultdict

D = sys.argv[1] if len(sys.argv) > 1 else os.path.expanduser(
    '~/.claude/projects/-srv-agents-work-rustframework/6c225397-120f-4980-bd14-0b60e315c225/subagents')
GAP = 600.0

started = defaultdict(int)
wall = defaultdict(float)
active = defaultdict(float)
tok = defaultdict(int)


def day(t):
    return dt.datetime.fromtimestamp(t).strftime('%Y-%m-%d')


def spread(acc, a, b):
    """Add the interval [a, b] to acc split at local midnights."""
    while a < b:
        d0 = dt.datetime.fromtimestamp(a)
        nxt = (d0 + dt.timedelta(days=1)).replace(hour=0, minute=0, second=0, microsecond=0).timestamp()
        e = min(b, nxt)
        acc[day(a)] += (e - a) / 3600
        a = e


for j in glob.glob(D + '/agent-*.jsonl'):
    ts = []
    with open(j, 'rb') as f:
        for line in f:
            if b'"timestamp"' not in line:
                continue
            try:
                r = json.loads(line)
            except ValueError:
                continue
            t = r.get('timestamp')
            if t:
                ts.append(dt.datetime.fromisoformat(t.replace('Z', '+00:00')).timestamp())
            u = (r.get('message') or {}).get('usage') if isinstance(r.get('message'), dict) else None
            if u and ts:
                tok[day(ts[-1])] += u.get('output_tokens', 0)
    if len(ts) < 2:
        continue
    ts.sort()
    started[day(ts[0])] += 1
    spread(wall, ts[0], ts[-1])
    for a, b in zip(ts, ts[1:]):
        if b - a <= GAP:
            spread(active, a, b)

print('day,agents,wall_h,active_h,out_mtok')
for d in sorted(set(wall) | set(started)):
    print(f'{d},{started[d]},{wall[d]:.1f},{active[d]:.1f},{tok[d] / 1e6:.2f}')
