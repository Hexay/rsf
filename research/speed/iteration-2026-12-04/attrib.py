#!/usr/bin/env python3
"""Attribute each agent's background-job seconds (miner JSON) to the lock state of its own worktrees (out/.locks.log).
usage: attrib.py MINE_JSON LOCKS_LOG SINCE UNTIL [--exclude T0 T1]   prints agent-hours per state, 10 s resolution"""
import json, re, sys, collections

STEP = 10
mine, log, since, until = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4])
excl = (int(sys.argv[6]), int(sys.argv[7])) if len(sys.argv) > 7 and sys.argv[5] == '--exclude' else None
TREE = re.compile(r'/srv/agents/work/(rf-[\w.-]+)')


def kind(name, cmd):
    if name == 'gate':
        if cmd.startswith('[wave]'):
            return 'wave'
        if 'ab-bytes' in cmd or '[full' in cmd or '[med' in cmd or '[small' in cmd:
            full = re.search(r'\[full', cmd) is not None
            return 'ab-full' if full else 'ab-small/med'
        return 'gate-other'
    if name == 'build':
        if 'prepush' in cmd:
            return 'prepush'
        if 'regress:pin' in cmd:
            return 'pin-build'
        return 'cargo'
    return name


iv = collections.defaultdict(list)  # tree -> [(t0, got, end, kind)]
bisect = []
for line in open(log, errors='replace'):
    f = line.rstrip('\n').split(' ', 6)
    if len(f) < 7 or not f[4].startswith('rc=') or not f[1].isdigit() or f[0] not in ('gate', 'build', 'vanilla'):
        continue
    t0, got, end = int(f[1]), int(f[2]), int(f[3])
    if end < since or t0 > until:
        continue
    tree, cmd = f[5], f[6]
    if tree.startswith('rf-bisect') and f[0] == 'build':
        bisect.append((t0, got, end))
        continue
    iv[tree].append((t0, got, end, kind(f[0], cmd)))

RANK = ['gate hold: ab-full', 'gate hold: ab-small/med', 'gate hold: gate-other', 'build hold: prepush', 'gate wait: ab-full',
        'gate wait: ab-small/med', 'gate wait: gate-other', 'build wait: prepush', 'build hold: pin-build', 'build hold: cargo',
        'build wait: pin-build', 'build wait: cargo', 'vanilla hold', 'vanilla wait', 'replay-at build (rf-bisect busy)',
        'no lock (job running)']


def state(trees, t, has_rat):
    best = None
    for tr in trees:
        for t0, got, end, k in iv.get(tr, ()):
            if t0 <= t < end:
                if k == 'vanilla':
                    s = 'vanilla hold' if t >= got else 'vanilla wait'
                else:
                    lk = 'gate' if k.startswith(('ab-', 'gate-', 'wave')) else 'build'
                    s = f'{lk} {"hold" if t >= got else "wait"}: {k}'
                if s in RANK and (best is None or RANK.index(s) < RANK.index(best)):
                    best = s
    if best is None and has_rat and any(a <= t < e for a, g, e in bisect):
        best = 'replay-at build (rf-bisect busy)'
    return best or 'no lock (job running)'


agents = json.load(open(mine))
tot = collections.Counter()
per = {}
for a in agents:
    jobs = [j for j in a.get('jobs', []) if j.get('t1')]
    trees = set()
    for j in jobs:
        trees.update(TREE.findall(j.get('cmd', '')))
    trees = {t for t in trees if not t.startswith('rf-bisect')}
    secs = {}
    for j in jobs:
        rat = 'replay-at' in j.get('cmd', '')
        for t in range(int(max(j['t0'], since)) // STEP * STEP, int(min(j['t1'], until)), STEP):
            if excl and excl[0] <= t < excl[1]:
                continue
            secs[t] = secs.get(t) or rat
    c = collections.Counter(state(trees, t, r) for t, r in secs.items())
    per[a['label']] = c
    tot.update(c)
print(f'{"state":36} {"agent-h":>8}')
for s, n in tot.most_common():
    print(f'{s:36} {n*STEP/3600:8.1f}')
print(f'{"total job-covered":36} {sum(tot.values())*STEP/3600:8.1f}')
