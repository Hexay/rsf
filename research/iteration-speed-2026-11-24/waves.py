#!/usr/bin/env python3
"""Merge waves per 24 h window from out/coord/logs/wave*.log (end = file mtime, start = end - last [Ns]).

usage: python3 -I waves.py [--until 'YYYY-MM-DD HH:MM'] [--logs out/coord/logs] [--rows]
"""
import argparse
import datetime as dt
import glob
import os
import re
import statistics


def parse(p):
    t = open(p, errors='replace').read()
    secs = [int(x) for x in re.findall(r'^\[(\d+)s\]', t, re.M)]
    g = lambda rx: (m.group(1) if (m := re.search(rx, t, re.M)) else None)
    merged = re.search(r'merged (\d+): (\S*);', t)
    return dict(name=os.path.basename(p), end=os.path.getmtime(p), wall=max(secs, default=0),
                built=int(g(r'^\[(\d+)s\] built') or 0), regress=float(g(r'in ([\d.]+)s \(pruned') or 0),
                entries=int(g(r' of (\d+) in ') or 0), n=int(merged.group(1)) if merged else 0,
                landed=len(re.findall(r'^(?:VERIFIED|LANDED) ', t, re.M)), missed=len(re.findall(r'^NOT LANDED', t, re.M)),
                why=('preflight' if 'PREFLIGHT' in t else 'gate' if 'FAIL' in t else ''))


def med(xs):
    return statistics.median(xs) if xs else 0


def summary(label, ws):
    ok = [w for w in ws if w['landed']]
    bad = [w for w in ws if w['missed']]
    print(f"| {label} | {len(ws)} | {sum(w['landed'] for w in ws)} | {len(bad)} ({sum(w['wall'] for w in bad) / 3600:.1f} h) | "
          f"{sum(w['wall'] for w in ws) / 3600:.1f} | {med([w['wall'] for w in ok]):.0f} | {med([w['built'] for w in ok]):.0f} | "
          f"{med([w['regress'] for w in ok]):.0f} | {med([w['entries'] for w in ok]):.0f} |")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--logs', default='out/coord/logs')
    ap.add_argument('--until', default=None)
    ap.add_argument('--rows', action='store_true')
    a = ap.parse_args()
    utc = dt.timezone.utc
    u = dt.datetime.fromisoformat(a.until).replace(tzinfo=utc).timestamp() if a.until else dt.datetime.now(utc).timestamp()
    ws = sorted((parse(p) for p in glob.glob(f'{a.logs}/wave*.log')), key=lambda w: w['end'])
    print('| window | waves | landed | failed waves (wall) | wave wall h | median wall s | median built s | median regress s | entries |')
    print('|---|---:|---:|---:|---:|---:|---:|---:|---:|')
    for k, label in ((1, 'last 24 h'), (2, 'prev 24 h')):
        sel = [w for w in ws if u - k * 86400 <= w['end'] < u - (k - 1) * 86400]
        summary(label, sel)
        gaps = [max(0, b['end'] - b['wall'] - x['end']) for x, b in zip(sel, sel[1:])]
        print(f'| ↳ {label}: idle between waves | | | | {sum(gaps) / 3600:.1f} h | median gap {med(gaps):.0f} s | | | |')
        # wall - built - regress: waiting for the gate holder ahead (an agent's ab-bytes or regress) after the build
        gw = [w['wall'] - w['built'] - w['regress'] for w in sel if w['regress']]
        print(f'| ↳ {label}: gate wait inside waves | | | | {sum(gw) / 3600:.1f} h | median {med(gw):.0f} s, >60 s in {sum(x > 60 for x in gw)} | | | |')
        if a.rows:
            for w in sel:
                t = dt.datetime.fromtimestamp(w['end'], utc).strftime('%m-%dT%H:%M')
                print('   ', w['name'], t, w['wall'], w['built'], w['regress'], w['entries'], w['landed'], w['missed'], w['why'])


if __name__ == '__main__':
    main()
