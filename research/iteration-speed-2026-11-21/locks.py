#!/usr/bin/env python3
"""Queue wait vs hold per stage from out/.locks.log (format: tools/locked.sh tail).

usage: python3 -I locks.py [--since 'YYYY-MM-DD HH:MM'] [--until …] [--log out/.locks.log] [--rows]
Times are UTC. A hold counts when it was requested inside the window. Prints markdown tables.
"""
import argparse
import collections
import datetime as dt
import re
import statistics

HEAD = re.compile(r'^(build|gate|vanilla|heavy) (\d+) (\d+|-) (\d+) rc=(\d+) (\S+) (.*)$')


def parse(path):
    recs = []
    for line in open(path, errors='replace'):
        m = HEAD.match(line.rstrip('\n'))
        if m:
            lock, req, acq, rel, rc, wt, cmd = m.groups()
            acq = int(acq) if acq != '-' else int(rel)
            recs.append(dict(lock=lock, req=int(req), acq=acq, rel=int(rel), rc=int(rc), wt=wt, cmd=cmd))
        elif recs:
            recs[-1]['cmd'] += ' ' + line.strip()  # bash -c bodies span lines
    return recs


def stage(r):
    c, wt, main = r['cmd'], r['wt'], r['wt'] == 'rustframework'
    remote = c.startswith('[remote] ')
    if r['lock'] == 'vanilla':
        return 'vanilla (vectors/truth/repro)'
    if r['lock'] == 'heavy':
        return 'heavy: merge-wave rsf_server rustc' if main else 'heavy: agent rsf_server rustc'
    if 'fixgate.sh --cargo' in c:
        return 'merge wave: build+test+clippy' if main else 'fixgate: build+test+clippy'
    if r['lock'] == 'gate':
        if main and '--update' in c:
            return 'merge wave: full regress'
        if 'ab-bytes' in c or 'det-twice' in c:
            return 'ab-bytes / det-twice'
        if main:
            return 'merge wave: attribution/retry'
        return 'fixgate: regress' if re.search(r'regress run -j \d+$', c) else 'filtered regress / pins'
    if 'bash -c' in c and 'check -q' in c and '--tests' in c:
        return 'prepush: clippy+check'
    if re.search(r'cargo (check|clippy)', c):
        return 'iterate: cargo check/clippy'
    if 'cargo test' in c:
        return 'iterate: cargo test'
    if 'cargo build' in c:
        return 'iterate: cargo build'
    return 'other build-lock'


def h(s):
    return s / 3600


def table(title, rows, key):
    print(f'\n### {title}\n')
    print('| ' + key + ' | runs | fail | queue h | hold h | median wait s | p90 wait s | median hold s |')
    print('|---|---:|---:|---:|---:|---:|---:|---:|')
    tw = th = 0
    for k, rs in sorted(rows.items(), key=lambda kv: -sum(r['acq'] - r['req'] + r['rel'] - r['acq'] for r in kv[1])):
        w = [r['acq'] - r['req'] for r in rs]
        d = [r['rel'] - r['acq'] for r in rs]
        tw += sum(w); th += sum(d)
        p90 = sorted(w)[int(0.9 * (len(w) - 1))]
        print(f'| {k} | {len(rs)} | {sum(r["rc"] != 0 for r in rs)} | {h(sum(w)):.1f} | {h(sum(d)):.1f} | '
              f'{statistics.median(w):.0f} | {p90:.0f} | {statistics.median(d):.0f} |')
    print(f'| **total** | {sum(map(len, rows.values()))} | | **{h(tw):.1f}** | **{h(th):.1f}** | | | |')


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--log', default='out/.locks.log')
    ap.add_argument('--since', default='2026-11-21 11:00')
    ap.add_argument('--until', default='2026-11-21 23:15')
    ap.add_argument('--rows', action='store_true', help='also print per-worktree tables')
    a = ap.parse_args()
    utc = dt.timezone.utc
    s = dt.datetime.fromisoformat(a.since).replace(tzinfo=utc).timestamp()
    u = dt.datetime.fromisoformat(a.until).replace(tzinfo=utc).timestamp()
    recs = [r for r in parse(a.log) if s <= r['req'] < u]
    by_stage = collections.defaultdict(list)
    for r in recs:
        r['stage'] = stage(r)
        by_stage[r['stage']].append(r)
    table('By stage (lock queue wait vs hold)', by_stage, 'stage')

    # wait split: which holder kind was ahead is not logged; report gate waits overlapping a merge wave instead
    waves = sorted((r['acq'], r['rel']) for r in recs if r['stage'].startswith('merge wave'))
    def overlap(a0, a1):
        return sum(max(0, min(a1, w1) - max(a0, w0)) for w0, w1 in waves)
    gw = [r for r in recs if r['lock'] == 'gate' and not r['wt'] == 'rustframework']
    tot = sum(r['acq'] - r['req'] for r in gw)
    ov = sum(overlap(r['req'], r['acq']) for r in gw)
    print(f'\nAgent gate-lock waits: {h(tot):.1f} h, of which {h(ov):.1f} h overlapped a merge-wave hold.')
    bw = [r for r in recs if r['lock'] == 'build' and not r['wt'] == 'rustframework']
    tot = sum(r['acq'] - r['req'] for r in bw)
    ov = sum(overlap(r['req'], r['acq']) for r in bw)
    print(f'Agent build-lock waits: {h(tot):.1f} h, of which {h(ov):.1f} h overlapped a merge-wave hold.')
    rem = [r for r in bw if r['cmd'].startswith('[remote]')]
    print(f'Remote build holds: {len(rem)} of {len(bw)}, {h(sum(r["rel"] - r["acq"] for r in rem)):.1f} h held.')

    # merge-wave lock busy fraction of the window
    busy = sum(b - a for a, b in waves)
    print(f'Merge-wave holds: {len(waves)} ({h(busy):.1f} h of {h(u - s):.1f} h window).')

    # repeated prepush/fixgate per worktree (repeat runs = failure loops)
    print('\n### Prepush / fixgate runs per worktree (repeats)\n')
    print('| worktree | prepush runs (fail) | fixgate cargo runs (fail) | fixgate regress runs (fail) | queue h | hold h |')
    print('|---|---:|---:|---:|---:|---:|')
    per = collections.defaultdict(list)
    for r in recs:
        if r['wt'] != 'rustframework':
            per[r['wt'].removesuffix('-gate')].append(r)
    for wt, rs in sorted(per.items(), key=lambda kv: -sum(r['rel'] - r['req'] for r in kv[1])):
        def cnt(st):
            x = [r for r in rs if r['stage'] == st]
            return f'{len(x)} ({sum(r["rc"] != 0 for r in x)})'
        print(f'| {wt} | {cnt("prepush: clippy+check")} | {cnt("fixgate: build+test+clippy")} | {cnt("fixgate: regress")} | '
              f'{h(sum(r["acq"] - r["req"] for r in rs)):.1f} | {h(sum(r["rel"] - r["acq"] for r in rs)):.1f} |')
    if a.rows:
        for st, rs in by_stage.items():
            d = collections.defaultdict(list)
            for r in rs:
                d[r['wt']].append(r)
            table(st, d, 'worktree')


if __name__ == '__main__':
    main()
