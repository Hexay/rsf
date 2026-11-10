import os, sys, glob, datetime as D, statistics as S

d = sys.argv[1]


def m(p):
    try:
        return os.path.getmtime(p)
    except OSError:
        return None


rows = []
for s in sorted(glob.glob(d + '/s[0-9]*'), key=lambda p: int(p.rsplit('/s', 1)[1])):
    rows.append((os.path.basename(s), m(s + '/window.sav'), m(s + '/window.end.sav'), m(s + '/replay.log'), m(s + '/scenario.json')))
t0 = min(r[1] for r in rows if r[1])
f = lambda x: '%7.0f' % (x - t0) if x else '      -'
play = [r[2] - r[1] for r in rows if r[1] and r[2]]
rep = [r[3] - r[2] for r in rows if r[2] and r[3]]
for r in rows:
    print(r[0].ljust(4), f(r[1]), f(r[2]), f(r[3]), 'play %4.0f replay %4.0f' % ((r[2] - r[1]) if r[2] else 0, (r[3] - r[2]) if r[3] else 0))
print('t0', D.datetime.fromtimestamp(t0), 'play median %.0f sum %.0f; replay median %.0f sum %.0f; last end %.0f' % (
    S.median(play), sum(play), S.median(rep), sum(rep), max(r[4] or 0 for r in rows) - t0))
