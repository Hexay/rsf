#!/usr/bin/env python3
"""Per-lock wait/hold by job class over a window of out/.locks.log. usage: locks24.py LOG SINCE UNTIL [--list CLASS]"""
import re, sys, collections

CLASSES = [
    ('prepush', r'prepush|fixgate\.sh --cargo out/prepush'),
    ('wave-cargo', r'fixgate\.sh --cargo out/gate/'),
    ('replay-at', r'replay-at|-p replay\b.*--profile sim|--profile sim .*-p replay\b'),
    ('ab-bytes', r'ab-bytes\.sh'),
    ('det-twice', r'det-twice'),
    ('wave-regress', r'^\[wave\]'),
    ('regress-pin', r'regress:pin|regress pin'),
    ('regress-run', r'regress run|task regress'),
    ('rustc', r'rustc-wrap\.sh'),
    ('vectors', r'vectors'),
    ('cargo-test', r'cargo test'),
    ('cargo-check', r'cargo (check|clippy)'),
    ('cargo-build', r'cargo build|rcargo\.sh build'),
    ('vanilla', r'botfarm|RustDedicated|truth|repro'),
]


def classify(cmd):
    for name, rx in CLASSES:
        if re.search(rx, cmd):
            return name
    return 'other'


def gate_tag(cmd):
    m = re.match(r'(\[lane2\] |\[remote\] )?\[(small|med|full|wave)( \d+)?\]', cmd)
    if not m:
        return ''
    return (m.group(1) or '').strip() + m.group(2)


def main():
    log, since, until = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
    want = sys.argv[5] if len(sys.argv) > 5 and sys.argv[4] == '--list' else None
    agg = collections.defaultdict(lambda: [0, 0.0, 0.0, 0])
    for line in open(log, errors='replace'):
        f = line.rstrip('\n').split(' ', 6)
        if len(f) < 7 or not f[4].startswith('rc=') or not f[1].isdigit():
            continue
        name, t0, got, end, rc, tree, cmd = f[0], int(f[1]), int(f[2]), int(f[3]), f[4], f[5], f[6]
        if end < since or t0 > until:
            continue
        c = classify(cmd)
        if name == 'gate':
            c = f'{c}:{gate_tag(cmd) or "?"}'
        k = (name, c)
        a = agg[k]
        a[0] += 1
        a[1] += got - t0
        a[2] += end - got
        a[3] += rc != 'rc=0'
        if want and want == f'{name}/{c}':
            print(f'{t0} wait={got-t0} hold={end-got} {rc} {tree} {cmd[:110]}')
    if want:
        return
    print(f'{"lock":8} {"class":22} {"n":>4} {"wait_h":>7} {"hold_h":>7} {"fail":>4}')
    for (name, c), (n, w, h, fl) in sorted(agg.items(), key=lambda kv: -(kv[1][1] + kv[1][2])):
        print(f'{name:8} {c:22} {n:4} {w/3600:7.1f} {h/3600:7.1f} {fl:4}')


main()
