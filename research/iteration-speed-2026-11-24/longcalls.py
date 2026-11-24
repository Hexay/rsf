#!/usr/bin/env python3
"""Longest foreground tool calls (tool_use → tool_result) per transcript, with a command snippet.

usage: python3 -I longcalls.py [--since ISO] [--until ISO] [-n N] [--grep RX] transcript.jsonl…
"""
import argparse
import datetime as dt
import json
import re


def ts(s):
    return dt.datetime.fromisoformat(s.replace('Z', '+00:00')).timestamp()


def calls(path):
    start, out = {}, []
    for line in open(path, errors='replace'):
        try:
            r = json.loads(line)
        except ValueError:
            continue
        c = (r.get('message') or {}).get('content')
        if not isinstance(c, list) or 'timestamp' not in r:
            continue
        for b in c:
            if b.get('type') == 'tool_use':
                i = b.get('input') or {}
                start[b['id']] = (ts(r['timestamp']), b['name'], str(i.get('command') or i.get('description') or i)[:160])
            elif b.get('type') == 'tool_result' and b.get('tool_use_id') in start:
                t0, name, cmd = start.pop(b['tool_use_id'])
                out.append((ts(r['timestamp']) - t0, t0, name, cmd))
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('files', nargs='+')
    ap.add_argument('--since')
    ap.add_argument('--until')
    ap.add_argument('-n', type=int, default=10)
    ap.add_argument('--grep')
    a = ap.parse_args()
    s = ts(a.since + '+00:00') if a.since else 0
    u = ts(a.until + '+00:00') if a.until else 1e12
    for f in a.files:
        cs = [c for c in calls(f) if s <= c[1] < u and (not a.grep or re.search(a.grep, c[3]))]
        cs.sort(reverse=True)
        print(f'## {f.rsplit("/", 1)[-1]}: {len(cs)} calls, {sum(c[0] for c in cs) / 3600:.1f} h')
        for d, t0, name, cmd in cs[:a.n]:
            when = dt.datetime.fromtimestamp(t0, dt.timezone.utc).strftime('%m-%dT%H:%M')
            print(f'{d / 60:7.1f}m {when} {name}: {cmd.replace(chr(10), " ")}')


if __name__ == '__main__':
    main()
