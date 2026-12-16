#!/usr/bin/env python3
"""data/vectors/{reads,enum-paths}.tsv for rsf_vectors::reads (docs/oracle/BATCH.md § Tiers): per vector fn and type of
`this`, the member names it can read, of those on the vectors' paths; and the recorded paths holding an enum. Member
names are folded: `<X>k__BackingField`, `_x`, `m_x` and `X` are one.
usage (checkout root): tools/vector-reads.py paths > P; task rsre -- xref <build> enum-paths P > T;
       tools/vector-reads.py fns <build> > F; task rsre -- xref <build> reads-by F > R; tools/vector-reads.py tables <build> T R
"""
import glob, json, re, sys
from collections import defaultdict

VECTORS = ['data/vectors', 'out/autoprobe/vec-er', 'out/autoprobe/vec-near', 'out/autoprobe/vec-all', 'out/gen/vec', 'out/oracle/itemgen']
WIDE = 200  # an override set past this is written `*` (any): they grow to a third of all names, each a little different


def fold(name):
    name = re.sub(r'^<(.+)>k__BackingField$', r'\1', name.partition('@')[0])
    return re.sub(r'^(m_|_)', '', name).lower()


def vectors():
    for root in VECTORS:
        for p in glob.glob(f'{root}/**/*.jsonl', recursive=True):
            with open(p) as f:
                yield from (v for v in map(json.loads, f) if 'pre' in v and 'fn' in v)


def paths():
    seen = set()
    for v in vectors():
        for n in v['pre'].get('nodes', []):
            seen |= {(n['type'], k) for k in n.get('v') or {}}
        seen |= {('arg:' + v['fn'].replace('+', '.'), k) for k in v.get('args') or {}}
    sys.stdout.writelines(f'{a}\t{b}\n' for a, b in sorted(seen))


def names(key):
    """`Ns.Type/Nested::Name`1(Params)` → its names, as tools/vector-outcomes.py."""
    ty, _, m = key.partition('::')
    m = re.sub(r'`#?\d+$', '', m[:m.index('(')])
    outer, slash, nested = re.sub(r'`#?\d+', '', ty).partition('/')
    nested = slash.replace('/', '.') + nested.replace('/', '.')
    return {f'{t}{nested}.{m}' for t in (outer, outer.rpartition('.')[2])}


def this(v):
    """As rsf_vectors::Vector::this."""
    nodes = v['pre'].get('nodes') or [{'type': ''}]
    return nodes[0]['type']


def fns(build):
    around = defaultdict(set)
    for v in vectors():
        around[v['fn'].replace('+', '.'), this(v)] |= {n['type'] for n in v['pre'].get('nodes', [])}
    keys = defaultdict(set)
    with open(f'out/decomp/{build}/index.json') as f:
        for m in json.load(f)['Methods']:
            for n in names(m['Key']):
                keys[n].add(m['Key'])
    for (fn, ty), types in sorted(around.items()):
        sys.stdout.writelines(f'{k}\t{ty}\t{",".join(sorted(types))}\n' for k in sorted(keys[fn]))


def tables(build, types, reads_by):
    wanted, leaves = set(), set()
    for v in vectors():
        wanted.add((v['fn'].replace('+', '.'), this(v)))
        for m in (*(n.get('v') or {} for n in v['pre'].get('nodes', [])), v['pre'].get('s') or {}):
            leaves |= {fold(s) for k in m for s in k.split('.')}
    # an overloaded fn's rows join: the recorded one isn't known here
    rows, every = defaultdict(lambda: (set(), set(), set())), set()
    with open(reads_by) as f:
        for key, ty, *sets, invokes in (l.rstrip('\n').split('\t') for l in f if not l.startswith('-- ')):
            direct, over = ({fold(x) for x in s.split(',') if x} for s in sets)
            if key == '*':
                every = direct
                continue
            for fn in names(key):
                if (fn, ty) in wanted:
                    for into, got in zip(rows[fn, ty], (direct & leaves, over & leaves, {invokes} - {'0'})):
                        into |= got
    with open('data/vectors/reads.tsv', 'w') as f:
        f.write(f'# build {build}: fn, type of this, folded names it can read, those it reads only through an override on another object (`*` = any),\n')
        f.write('# 1 = it can call a delegate, whose reads are not here (tools/vector-reads.py). The row `*`: every name any method reads.\n')
        f.write('*\t\t' + ','.join(sorted(leaves & every)) + '\t\t\n')
        over = lambda d, o: '*' if len(o - d) > WIDE else ','.join(sorted(o - d))  # noqa: E731
        f.writelines(f'{fn}\t{ty}\t{",".join(sorted(d))}\t{over(d, o)}\t{"".join(i)}\n' for (fn, ty), (d, o, i) in sorted(rows.items()))
    with open(types) as f, open('data/vectors/enum-paths.tsv', 'w') as o:
        o.write(f'# build {build}: owner, path, flags|values, the defined bits|values (tools/vector-reads.py)\n')
        o.writelines(line for line in f if not line.startswith('-- '))
    print(f'reads.tsv: {len(rows)} of {len(wanted)} fn and type pairs, {sum(bool(i) for _, _, i in rows.values())} call a delegate')


match sys.argv[1:]:
    case ['paths']: paths()
    case ['fns', build]: fns(build)
    case ['tables', build, types, reads_by]: tables(build, types, reads_by)
    case _: sys.exit(__doc__)
