"""Build-lock queue on one day: agent wait vs free slots vs merge-wave intervals.

usage: python3 -I agents-buildq.py <MM-DD> [repo root]
locks.log line: name requested acquired released rc=N worktree cmd. Merge waves = out/merge-wave/<YYYYMMDD-HHMMSS>
(birth time .. last file mtime). 'free' = fewer than BUILD_SLOTS (2) holders.
"""
import os, sys, glob, datetime as dt

day = sys.argv[1]; root = sys.argv[2] if len(sys.argv) > 2 else '/srv/agents/work/rustframework'
W, H, A = [], [], []
for l in open(root + '/out/.locks.log'):
    p = l.split()
    if len(p) < 6 or p[0] != 'build' or not all(x.isdigit() for x in p[1:4]): continue
    a, b, c = map(int, p[1:4])
    if dt.datetime.fromtimestamp(a).strftime('%m-%d') != day: continue
    merge = 'fixgate' in l or 'merge' in l
    if b > a and not merge: W.append((a, b))
    H.append((b, c))
    if not merge: A.append(b - a)
waves = []
for d in glob.glob(root + f'/out/merge-wave/2026{day.replace("-", "")}-*'):
    st = os.stat(d)
    s = getattr(st, 'st_birthtime', None) or dt.datetime.strptime(os.path.basename(d), '%Y%m%d-%H%M%S').timestamp()
    e = max([os.stat(f).st_mtime for f in glob.glob(d + '/**', recursive=True)] or [s])
    waves.append((s, e))
t0 = min(x[0] for x in W + H); t1 = max(x[1] for x in W + H)
tot = dict(wait=0, wait_free=0, wait_free_wave=0, wave=0)
for t in range(t0, t1, 5):
    w = sum(1 for a, b in W if a <= t < b); h = sum(1 for b, c in H if b <= t < c)
    inw = any(s <= t < e for s, e in waves)
    tot['wave'] += 5 * inw
    if w:
        tot['wait'] += 5
        if h < 2:
            tot['wait_free'] += 5; tot['wait_free_wave'] += 5 * inw
print(f'{day}: {len(A)} agent builds, queue {sum(A) / 3600:.1f} agent-h (median {sorted(A)[len(A) // 2]} s); '
      f'{len(waves)} merge waves covering {tot["wave"] / 3600:.1f} h of {(t1 - t0) / 3600:.1f} h')
print(f'time with agent waiters {tot["wait"] / 3600:.1f} h; with a slot free {tot["wait_free"] / 3600:.1f} h, '
      f'of which inside a merge wave {tot["wait_free_wave"] / 3600:.1f} h')
