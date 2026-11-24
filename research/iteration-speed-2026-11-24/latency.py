#!/usr/bin/env python3
"""Push → land latency per landed branch: agents' `git push … fix-x` (transcripts) vs merge waves (out/coord/logs).

usage: python3 -I latency.py [--until 'YYYY-MM-DD HH:MM'] [--logs out/coord/logs] [--project DIR]
For each VERIFIED branch: first push after its previous landing → wave start (end mtime − last [Ns]) → wave end.
"""
import argparse
import datetime as dt
import glob
import json
import os
import re
import statistics

PUSH = re.compile(r'git (?:-C \S+ )?push\b[^\n;&|]*?\b(fix-[\w-]+)')


def ts(s):
    return dt.datetime.fromisoformat(s.replace('Z', '+00:00')).timestamp()


def pushes(project, since):
    out = []
    for p in glob.glob(f'{project}/*/subagents/*.jsonl'):
        if os.path.getmtime(p) < since:
            continue
        for line in open(p, errors='replace'):
            if 'git' not in line or 'push' not in line:
                continue
            try:
                r = json.loads(line)
            except ValueError:
                continue
            if 'timestamp' not in r:
                continue
            for b in (r.get('message') or {}).get('content') or []:
                if isinstance(b, dict) and b.get('type') == 'tool_use':
                    for m in PUSH.finditer(str((b.get('input') or {}).get('command', ''))):
                        out.append((ts(r['timestamp']), m.group(1)))
    return sorted(out)


def waves(logs):
    out = []
    for p in glob.glob(f'{logs}/wave*.log'):
        t = open(p, errors='replace').read()
        secs = [int(x) for x in re.findall(r'^\[(\d+)s\]', t, re.M)]
        end = os.path.getmtime(p)
        out.append((end - max(secs, default=0), end, re.findall(r'^VERIFIED (\S+)', t, re.M)))
    return sorted(out)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--logs', default='out/coord/logs')
    ap.add_argument('--until')
    ap.add_argument('--project', default=os.path.expanduser('~/.claude/projects/-srv-agents-work-rustframework'))
    a = ap.parse_args()
    utc = dt.timezone.utc
    u = dt.datetime.fromisoformat(a.until).replace(tzinfo=utc).timestamp() if a.until else dt.datetime.now(utc).timestamp()
    ps, ws = pushes(a.project, u - 3 * 86400), waves(a.logs)
    landed_at = {}
    rows = {1: [], 2: []}
    for start, end, br in ws:
        for b in br:
            prev = landed_at.get(b, 0)
            first = next((t for t, x in ps if x == b and prev < t <= start), None)
            landed_at[b] = end
            k = 1 if u - 86400 <= end < u else 2 if u - 2 * 86400 <= end < u - 86400 else None
            if k and first:
                rows[k].append((start - first, end - start))
    print('| window | landed with a push found | push → wave start, median / sum h | wave, median s | push → land, median min |')
    print('|---|---:|---:|---:|---:|')
    for k, label in ((1, 'last 24 h'), (2, 'prev 24 h')):
        r = rows[k]
        if r:
            print(f'| {label} | {len(r)} | {statistics.median(x for x, _ in r) / 60:.0f} min / {sum(x for x, _ in r) / 3600:.1f} h | '
                  f'{statistics.median(y for _, y in r):.0f} | {statistics.median(x + y for x, y in r) / 60:.0f} |')


if __name__ == '__main__':
    main()
