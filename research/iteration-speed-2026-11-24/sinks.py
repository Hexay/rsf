#!/usr/bin/env python3
"""Agent-hours per sink, two miner JSON dumps side by side (mine-transcripts.py --json; idle→X is charged to X).

usage: python3 -I sinks.py last.json prev.json [--agents]
"""
import collections
import json
import sys


def sinks(path, by_agent=False):
    tot = collections.Counter()
    for a in json.load(open(path)):
        for k, v in a['attr'][0].items():
            k = k.removeprefix('idle→')
            tot[(a['label'][:28], k) if by_agent else k] += v / 3600
    return tot


def main():
    last, prev = sinks(sys.argv[1]), sinks(sys.argv[2])
    print('| sink | last 24 h | prev 24 h | Δ |\n|---|---:|---:|---:|')
    for k in sorted(set(last) | set(prev), key=lambda k: -(last[k] - prev[k])):
        if max(last[k], prev[k]) >= 0.5:
            print(f'| {k} | {last[k]:.1f} | {prev[k]:.1f} | {last[k] - prev[k]:+.1f} |')
    print(f'| **total** | {sum(last.values()):.1f} | {sum(prev.values()):.1f} | |')
    if '--agents' in sys.argv:
        for (agent, k), v in sorted(sinks(sys.argv[1], True).items(), key=lambda kv: -kv[1])[:30]:
            print(f'{v:5.1f} h  {agent:28s} {k}')


if __name__ == '__main__':
    main()
