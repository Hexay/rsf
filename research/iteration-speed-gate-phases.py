"""Per fixgate run (out/gate/<checkout>-<stamp>/): build-lock queue, cargo hold, gate-lock queue, regress.
Uses btrfs birth times: dir birth = gate start, <stage>.txt birth = stage start, mtime = stage end."""
import os, re, subprocess, sys, glob, statistics as S

root = sys.argv[1]
since = sys.argv[2] if len(sys.argv) > 2 else ''


def bm(p):
    if not os.path.exists(p):
        return None, None
    o = subprocess.run(['stat', '-c', '%W %Y', p], capture_output=True, text=True).stdout.split()
    return float(o[0]), float(o[1])


rows = []
for d in sorted(glob.glob(root + '/*-20*')):
    stamp = d.rsplit('-', 2)[-2] + d.rsplit('-', 1)[-1]
    if stamp < since:
        continue
    g0, _ = bm(d)
    b0, b1 = bm(d + '/build.txt')
    _, t1 = bm(d + '/test.txt')
    _, c1 = bm(d + '/clippy.txt')
    r0, r1 = bm(d + '/regress.txt')
    if b0 is None:
        continue
    cend = c1 or t1 or b1
    row = dict(gate=os.path.basename(d), bq=b0 - g0, build=b1 - b0, test=(t1 - b1) if t1 else None,
               clippy=(c1 - t1) if c1 and t1 else None, cargo=cend - b0,
               gq=(r0 - cend) if r0 else None, regress=(r1 - r0) if r0 else None)
    if r0:
        tail = open(d + '/regress.txt', errors='ignore').read().strip().splitlines()[-1:]
        row['res'] = tail[0][:60] if tail else ''
        m = re.search(r' of (\d+) in ([\d.]+)s', tail[0] if tail else '')
        if m:
            row['run'] = float(m.group(2))
            row['gwait'] = row['regress'] - row['run']
            row['n'] = int(m.group(1))
            row['res'] = '%3d entries' % row['n']
    rows.append(row)
f = lambda v: '%6.0f' % v if v is not None else '     -'
print('%-40s %6s %6s %6s %6s %6s %6s %6s' % ('gate', 'bQ', 'build', 'test', 'clippy', 'gQ', 'regr', 'total'))
for r in rows:
    tot = sum(v for v in (r['bq'], r['cargo'], r['gq'], r['regress']) if v)
    print('%-34s bQ %s cargo %s gQ %s run %s total %s  %s' % (r['gate'][:34], f(r['bq']), f(r['cargo']), f(r.get('gwait')), f(r.get('run')), f(tot), r.get('res', '')))
for k in ('bq', 'cargo', 'gq', 'gwait', 'run', 'regress'):
    v = [r[k] for r in rows if r.get(k) is not None]
    if v:
        print('%-8s n=%2d median %6.0f  p90 %6.0f  sum %7.0f' % (k, len(v), S.median(v), sorted(v)[int(len(v) * .9) - 1 if len(v) > 1 else 0], sum(v)))
