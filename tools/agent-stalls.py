#!/usr/bin/env python3
"""Agents stuck in one foreground tool call: an open tool_use with no result for over --min minutes.

usage: python3 -I tools/agent-stalls.py [--min 20] [--hours 6] [--project ~/.claude/projects/-srv-agents-work-rustframework]
Prints `<minutes open> <agent description> <tool>: <command>` per stuck agent; exit 1 if any.
A hung foreground call never times out by itself (2026-11-23: one python loop held an agent 13.2 h), so a
coordinator runs this between merge waves and stops or messages the agent it names.
"""
import argparse
import datetime as dt
import glob
import json
import os
import time


def ts(s):
    return dt.datetime.fromisoformat(s.replace('Z', '+00:00')).timestamp()


def open_calls(path):
    """Tool calls in a transcript that have no result yet: {id: (start, tool, snippet)}."""
    pending = {}
    for line in open(path, errors='replace'):
        try:
            r = json.loads(line)
        except ValueError:
            continue
        c = (r.get('message') or {}).get('content')
        if not isinstance(c, list):
            continue
        for b in c:
            if b.get('type') == 'tool_use' and 'timestamp' in r:
                i = b.get('input') or {}
                pending[b['id']] = (ts(r['timestamp']), b['name'], str(i.get('command') or i.get('description') or '')[:140])
            elif b.get('type') == 'tool_result':
                pending.pop(b.get('tool_use_id'), None)
    return pending


def describe(path):
    meta = path.removesuffix('.jsonl') + '.meta.json'
    try:
        return json.load(open(meta)).get('description', '')[:40]
    except (OSError, ValueError):
        return os.path.basename(path)[:40]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--min', type=float, default=20)
    ap.add_argument('--hours', type=float, default=6)
    ap.add_argument('--project', default=os.path.expanduser('~/.claude/projects/-srv-agents-work-rustframework'))
    a = ap.parse_args()
    now = time.time()
    stuck = 0
    for path in glob.glob(f'{a.project}/**/*.jsonl', recursive=True):
        if now - os.path.getmtime(path) > a.hours * 3600:
            continue
        for t0, tool, cmd in open_calls(path).values():
            # Agent/Task calls are a parent waiting on a subagent, not a stall
            if tool not in ('Agent', 'Task') and now - t0 > a.min * 60:
                stuck += 1
                print(f'{(now - t0) / 60:6.0f}m {describe(path):40s} {tool}: {cmd.replace(chr(10), " ")}')
    if not stuck:
        print(f'no foreground call open over {a.min:g} min')
    return 1 if stuck else 0


if __name__ == '__main__':
    raise SystemExit(main())
