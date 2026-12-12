#!/usr/bin/env python3
"""Every non-passing vector, classed port / bench / capture / design, with the cause it shares with others, so
harness fixes rank by the fns they unlock (docs/net/VECTOR-LINE.md § Triage).

Classes: port (ours' code is wrong or missing), bench (the harness can't stage the pre state or read the result),
capture (vanilla's record lacks what the check needs: recapture or a probe change), design (a known, kept gap).
Inputs: an rsf-server bench log run with RSF_VECTORS_ALL=1 (`  <fn> <src>: <Outcome>` lines), the engine-free
crates' logs (`<fn>: pass N … (<reason> ×N, …)`; `not ported` there is another crate's fn and is dropped),
every data/vectors/server/**/known.txt (a legend code such as `T7` resolved through that file's `# … T7 …` line),
and tools/vector-triage.overrides (`<fn> <src>|* <class> <cause> # why`, which wins).
Rule order: override, then the known.txt reason's words, then the outcome's own shape.
Output: out/vecfirst/triage.tsv (fn, src, n, outcome, class, cause, rule, reason), read by tools/vector-queue.py;
stdout: per-class counts and the bench/capture causes ranked by fns unlocked.
usage: tools/vector-triage.py <ALL server log> <ef log dir> [--out out/vecfirst/triage.tsv]   (at the checkout root)
"""
import argparse, glob, os, re, sys
from collections import Counter, defaultdict

CLASSES = ('port', 'bench', 'capture', 'design')
OUT = 'out/vecfirst/triage.tsv'
SERVER = re.compile(r'^\s{2}(\S+) (\S+): (Pass|Skip|Fail|FailUnmodelled)(?:\("(.*)"\))?\s*$')
EF = re.compile(r'^(\S+): pass \d+ fail \d+ .*?\((.*)\)\s*$')
EF_PART = re.compile(r'^(.*) ×(\d+)$')
CODE = re.compile(r'([A-Z]{1,3}\d+)\b')
# (pattern over a known.txt reason, class); first match wins
WORDS = [
    (r'\(design\)|by design|design gap', 'design'),
    (r'tap limit|probe limit|\(capture\)|capture artifact|not recorded|unrecorded|does not record|recapture|'
     r'not probe state|node cap', 'capture'),
    (r'\(bench\)|\bbench\b|not settable|setter|euler|before its Spawn|no net id', 'bench'),
    (r'\(divergence\)|\bopen\b|not ported|unported|ours omits|ours writes|differ|ours sets|ours makes', 'port'),
]
# (pattern over a skip/fail message, class, cause); first match wins
SHAPES = [
    (r'^not ported', 'port', 'not ported'),
    (r'^unported', 'port', 'unported class or callee'),
    (r'invoker|^signature', 'port', 'no invoker (port signature)'),
    (r'before its Spawn|no net id', 'bench', 'entity before its Spawn (no net id)'),
    (r'engine raycast', 'design', 'engine raycast'),
    (r'node cap', 'capture', "graph at the probe's node cap"),
    # rsf-server's invoker binds args by vanilla's param name: a miss is ours' signature (`total` for `totalContainers`)
    (r'^arg (\w+) not recorded$', 'port', r'invoker arg name: \1'),
    (r'not recorded|^arg', 'capture', None),
    (r'^pre \w+\.(\S+?):', 'bench', r'pre \1'),
    (r'^no this', 'bench', 'no this'),
    (r'ret: vanilla .* ours none', 'port', 'fused port: ret not recordable'),
    (r'call \d+: vanilla', 'port', 'callee sequence'),
    (r'(?:^|[; ])(\w+)(?:#\d+)? ([\w.\[\]]+?)(?:\[\d+\])?: vanilla (?:<missing> ours|\S+(?: \S+)? ours <missing>)', 'port',
     r'save \1 \2 on one side'),
    # stepdiff on T7 found no differing statement: the ulps are in the math chain, not the bench's pose
    (r'rotation|\brot\b|aimDir|AimDir', 'port', 'rotation ulps (math chain)'),
]


def legends(path):
    out = {}
    for l in open(path, errors='replace'):
        if l.lstrip().startswith('#'):
            m = re.search(r'\b([A-Z]{1,3}\d+)\b(.*)', l)
            if m and m.group(1) not in out:
                out[m.group(1)] = l.strip('# \n')
    return out


def known():
    """(fn, src) -> reason, a leading legend code expanded."""
    out = {}
    for p in glob.glob('data/vectors/server/**/known.txt', recursive=True):
        leg = legends(p)
        for l in open(p, errors='replace'):
            # `<fn> <src>#<n> # why` or `<fn> <src> <n> # why`
            m = re.match(r'^(\S+)\s+([^\s#]+)(?:#|\s+)(\d+)\s+#\s*(.*)$', l.strip())
            if not m:
                continue
            fn, src, n, why = m.groups()
            code = CODE.match(why)
            out[(fn, f'{src}#{n}')] = f'{why} [{leg[code.group(1)]}]' if code and code.group(1) in leg else why
    return out


def overrides(path='tools/vector-triage.overrides'):
    out = []
    for l in open(path) if os.path.exists(path) else []:
        body, _, why = l.partition('#')
        f = body.split()
        if len(f) == 4 and f[2] in CLASSES:
            out.append((f[0], f[1], f[2], f[3], why.strip()))
    return out


def by_shape(msg):
    for pat, cls, cause in SHAPES:
        m = re.search(pat, msg)
        if m:
            return cls, m.expand(cause) if cause else re.sub(r'\d+', 'N', msg.split(':')[0])[:50]
    return 'port', 'value differs'


def classify(fn, src, msg, reason, ovs):
    for ofn, osrc, cls, cause, why in ovs:
        if ofn == fn and osrc in ('*', src):
            return cls, cause, 'override', why or reason or msg
    if reason:
        for pat, cls in WORDS:
            if re.search(pat, reason, re.I):
                code = CODE.match(reason)
                return cls, code.group(1) if code else re.sub(r'\d+', 'N', reason)[:40], 'known.txt', reason
    cls, cause = by_shape(msg)
    return cls, cause, 'shape', reason or msg


def rows(server_log, ef_dir):
    kn, ovs = known(), overrides()
    for l in open(server_log, errors='replace'):
        m = SERVER.match(l.rstrip('\n'))
        if m and m.group(3) != 'Pass':
            fn, src, kind, msg = m.groups()
            yield (fn, src, 1, kind) + classify(fn, src, msg or '', kn.get((fn, src)), ovs)
    for p in sorted(glob.glob(f'{ef_dir}/ef-*.log')):
        for l in open(p, errors='replace'):
            m = EF.match(l.strip())
            for part in m.group(2).split(', ') if m else []:
                pm = EF_PART.match(part)
                if pm and not pm.group(1).startswith('not ported'):
                    src = f'{os.path.basename(p)[3:-4]}:*'
                    yield (m.group(1), src, int(pm.group(2)), 'ef') + classify(m.group(1), src, pm.group(1), None, ovs)


def fn_classes(path=OUT):
    """fn -> the class covering most of its non-passing vectors in a triage.tsv (ties: CLASSES order)."""
    if not os.path.exists(path):
        print(f'vector-triage: no {path}; run tools/vector-triage.py first', file=sys.stderr)
        return {}
    w = defaultdict(Counter)
    for l in open(path).readlines()[1:]:
        f = l.split('\t')
        w[f[0]][f[4]] += int(f[2])
    return {fn: max(c, key=lambda k: (c[k], -CLASSES.index(k))) for fn, c in w.items()}


def report(rs):
    vec, fns = Counter(), defaultdict(set)
    for r in rs:
        vec[r[4]] += r[2]
        fns[r[4]].add(r[0])
    print('class    vectors  fns')
    for c in CLASSES:
        print(f'{c:<8} {vec[c]:>7}  {len(fns[c]):>3}')
    blockers = defaultdict(set)
    for r in rs:
        blockers[r[0]].add(r[5])
    for c in ('bench', 'capture'):
        by = defaultdict(set)
        for r in rs:
            if r[4] == c:
                by[r[5]].add(r[0])
        # `only`: fns this cause is the last blocker of, i.e. the ones its fix passes outright
        print(f'\n{c} causes, by fns unlocked (only = its fns with no other blocker):')
        for cause, s in sorted(by.items(), key=lambda kv: (-sum(blockers[f] == {kv[0]} for f in kv[1]), -len(kv[1]), kv[0]))[:20]:
            print(f'{len(s):>4}  only {sum(blockers[f] == {cause} for f in s):>3}  {cause}')


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('server_log')
    ap.add_argument('ef_dir')
    ap.add_argument('--out', default=OUT)
    a = ap.parse_args()
    rs = list(rows(a.server_log, a.ef_dir))
    if not any(r[1].count(':') == 0 for r in rs):
        sys.exit(f'vector-triage: no outcome lines in {a.server_log} (run the bench with RSF_VECTORS_ALL=1)')
    os.makedirs(os.path.dirname(a.out), exist_ok=True)
    with open(a.out, 'w') as f:
        f.write('fn\tsrc\tn\toutcome\tclass\tcause\trule\treason\n')
        f.writelines('\t'.join(str(x).replace('\t', ' ')[:300] for x in r) + '\n' for r in rs)
    report(rs)
    print(f'\n-> {a.out}')


if __name__ == '__main__':
    main()
