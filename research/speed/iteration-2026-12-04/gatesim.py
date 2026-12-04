#!/usr/bin/env python3
"""Trace-driven replay of the local gate queue (tools/locked.sh: main slot + small lane) over out/.locks.log holds.
usage: gatesim.py LOG SINCE UNTIL [--policy now|med2|decl|both] [--f2 F] [--age S]
Open loop: each hold keeps its observed request time and duration; remote-lane holds are left out.
med2: med ab-bytes/det-twice/regress holds may take the small lane (duration x F, -j 7 -> 3).
decl: an unknown-count gate hold whose observed hold was under 600 s is declared small (LOCK_ENTRIES)."""
import re, sys, argparse

ap = argparse.ArgumentParser()
ap.add_argument('log'); ap.add_argument('since', type=int); ap.add_argument('until', type=int)
ap.add_argument('--policy', default='now'); ap.add_argument('--f2', type=float, default=1.9)
ap.add_argument('--age', type=int, default=3600)
a = ap.parse_args()

jobs = []
for line in open(a.log, errors='replace'):
    f = line.rstrip('\n').split(' ', 6)
    if len(f) < 7 or f[0] != 'gate' or not f[4].startswith('rc='):
        continue
    t0, got, end, cmd = int(f[1]), int(f[2]), int(f[3]), f[6]
    if t0 < a.since or t0 > a.until or cmd.startswith('[remote]'):
        continue
    on2 = cmd.startswith('[lane2]')
    c = cmd[8:] if on2 else cmd
    m = re.match(r'\[(wave|small|med|full)(?: (\d+))?\] (.*)', c)
    cls = m.group(1) if m else 'full'
    body = m.group(3) if m else c
    eligible = bool(re.search(r'ab-bytes\.sh|det-twice\.sh|replay regress (run|pin)|task regress --', body))
    dur = end - got
    known = bool(m and m.group(2)) or cls == 'wave'
    if a.policy in ('decl', 'both') and cls == 'full' and not known and dur < 600:
        cls = 'small'
    l2 = cls == 'small' and eligible
    f2 = 1.0
    if a.policy in ('med2', 'both') and cls == 'med' and eligible:
        l2 = True
        f2 = a.f2
    jobs.append(dict(t0=t0, dur=dur, cls=cls, l2=l2, f2=f2, on2=on2, wait_obs=got - t0, tree=f[5]))

jobs.sort(key=lambda j: j['t0'])
prio = {'wave': 0, 'small': 1, 'med': 1, 'full': 2}


def rank(j, now):
    p = prio[j['cls']]
    if p == 2 and now - j['t0'] > a.age:
        p = 1
    return (p, j['t0'])


free_main = free_l2 = 0
t = jobs[0]['t0'] if jobs else 0
pending = []
i = 0
done = []
# event loop at 1 s granularity is slow over a day; step to the next event instead
while i < len(jobs) or pending:
    while i < len(jobs) and jobs[i]['t0'] <= t:
        pending.append(jobs[i]); i += 1
    started = True
    while started and pending:
        started = False
        # small lane: oldest lane2-eligible ticket
        l2q = sorted((j for j in pending if j['l2']), key=lambda j: j['t0'])
        # a med prefers a free main slot when it heads that queue (locked.sh: lane2 after main for med)
        if l2q and free_l2 <= t and not (l2q[0]['cls'] == 'med' and free_main <= t
                                         and min(pending, key=lambda j: rank(j, t)) is l2q[0]):
            j = l2q[0]
            d = j['dur'] if j['on2'] else j['dur'] * j['f2']
            j['start'], j['slot'] = t, 'lane2'; free_l2 = t + d
            pending.remove(j); done.append(j); started = True; continue
        if free_main <= t:
            j = min(pending, key=lambda j: rank(j, t))
            # a lane2-observed hold on main runs at -j 7: keep its observed time (conservative)
            j['start'], j['slot'] = t, 'main'; free_main = t + j['dur']
            pending.remove(j); done.append(j); started = True
    nxt = [x for x in (free_main, free_l2) if x > t]
    if i < len(jobs):
        nxt.append(jobs[i]['t0'])
    if not nxt:
        nxt = [t + 1]
    t = max(t + 1, min(nxt)) if pending or i < len(jobs) else t + 1

from collections import defaultdict
agg = defaultdict(lambda: [0, 0.0, 0.0, 0.0])
for j in done:
    k = j['cls']
    hold = (j['dur'] * j['f2']) if (j['slot'] == 'lane2' and not j['on2']) else j['dur']
    g = agg[k]; g[0] += 1; g[1] += j['start'] - j['t0']; g[2] += j['wait_obs']; g[3] += hold
tw = sum(g[1] + g[3] for g in agg.values())
print(f'policy={a.policy} f2={a.f2}  class: n  sim_wait_h  obs_wait_h  hold_h')
for k, (n, w, wo, h) in sorted(agg.items()):
    print(f'  {k:6} {n:4} {w/3600:8.1f} {wo/3600:8.1f} {h/3600:8.1f}')
print(f'  total sim wait {sum(g[1] for g in agg.values())/3600:.1f} h, wait+hold {tw/3600:.1f} h')
