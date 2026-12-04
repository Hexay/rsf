#!/usr/bin/env python3
"""A/B report.txt stats. usage: abstats.py OUT_DIR LISTFILE (report.txt paths, one per line)"""
import os, re, sys

out = sys.argv[1]
rows = []
for p in open(sys.argv[2]).read().split():
    head = open(p, errors='replace').read(600)
    if not head.startswith(('b: ', 'a: ', 'control')) and '\nb: regress' not in head:
        continue
    head = open(p, errors='replace').read(4000)
    side = {}
    for s in 'ab':
        m = re.search(rf'^{s}: regress: (\d+) pass, (\d+) fail, (\d+) missing/changed, (\d+) error of (\d+) in ([\d.]+)s', head, re.M)
        if m:
            side[s] = tuple(float(x) for x in m.groups())
    m = re.search(r'^a: (\d+) of (\d+) entries same from cached', head, re.M)
    cached = int(m.group(1)) if m else None
    if 'b' not in side:
        continue
    n = int(side['b'][4])
    tos = len(re.findall(r'timed out|timeout', open(p, errors='replace').read()))
    rows.append((os.path.getmtime(p), p.replace(out + '/', ''), n, side.get('a'), side['b'], cached, tos))
rows.sort()
tot = {'a': 0, 'b': 0}
for t, p, n, a, b, c, tos in rows:
    at = a[5] if a else 0
    tot['a'] += at
    tot['b'] += b[5]
    print(f'{p[:60]:60} n={n:3} A={at:6.0f}s Berr={int(b[3]):3} Aerr={int(a[3]) if a else "-":>3} B={b[5]:6.0f}s Acached={c} timeouts={tos}')
print(f'{len(rows)} reports: A {tot["a"]/3600:.1f} h, B {tot["b"]/3600:.1f} h')
