#!/usr/bin/env python3
"""data/vectors/{reads,enum-paths}.tsv for rsf_vectors::reads (docs/oracle/BATCH.md § Tiers): per vector fn, the member
names it or a callee can load, of those on the vectors' paths; and the recorded paths holding an enum. Member names are
folded: `<X>k__BackingField`, `_x`, `m_x` and `X` are one.
usage (checkout root): tools/vector-reads.py paths > P; task rsre -- xref <build> enum-paths P > T;
       task rsre -- xref <build> read-sets > R; tools/vector-reads.py tables <build> T R
"""
import glob, json, re, sys
from collections import defaultdict

VECTORS = ['data/vectors', 'out/autoprobe/vec-er', 'out/autoprobe/vec-near', 'out/autoprobe/vec-all', 'out/gen/vec']

# library code reaches a game member only through a delegate (its target is a callee of the fn that made it) or an
# override of an interface or object method; following those made nearly every fn read everything
LIBRARY = ('System.', 'UnityEngine.', 'Unity.', 'Mono.', 'Microsoft.', 'Newtonsoft.', 'TMPro.', 'ProtoBuf.', 'SilentOrbit.', '<PrivateImplementationDetails>')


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
    m = re.sub(r'`\d+$', '', m[:m.index('(')])
    outer, slash, nested = re.sub(r'`\d+', '', ty).partition('/')
    nested = slash.replace('/', '.') + nested.replace('/', '.')
    return {f'{t}{nested}.{m}' for t in (outer, outer.rpartition('.')[2])}


def reads(path, fns, leaves):
    """fn → the folded `leaves` its call closure loads, or {'*'} once a delegate call hides the callee."""
    own, next_, keys = defaultdict(set), defaultdict(set), defaultdict(set)
    with open(path) as f:
        for line in f:
            if line.startswith('-- '):
                continue
            kind, key, to = line.rstrip('\n').split('\t')
            if key.startswith(LIBRARY):
                continue
            if key not in own:
                own[key]
                for n in names(key) & fns:
                    keys[n].add(key)
            if kind == 'R':
                own[key].add('*' if to == '*' else fold(to))
            elif to.startswith('UnityEngine.Events.UnityEvent') and '::Invoke(' in to or re.search(r'::(Send|Broadcast)Message(Upwards)?\(', to):
                own[key].add('*')
            elif not to.startswith(LIBRARY):
                next_[key].add(to)
    out = {}
    for fn, roots in keys.items():
        seen, todo, got = set(roots), list(roots), set()
        while todo and '*' not in got:
            k = todo.pop()
            got |= own.get(k, set())
            new = next_.get(k, set()) - seen
            seen |= new
            todo += new
        out[fn] = {'*'} if '*' in got else got & leaves
    return out, set().union(*own.values())


def tables(build, types, read_sets):
    fns, leaves = set(), set()
    for v in vectors():
        fns.add(v['fn'].replace('+', '.'))
        for n in v['pre'].get('nodes', []):
            leaves |= {fold(s) for k in n.get('v') or {} for s in k.split('.')}
    got, loaded = reads(read_sets, fns, leaves)
    with open('data/vectors/reads.tsv', 'w') as f:
        f.write(f'# build {build}: fn, folded member names it or a callee loads (`*` = any) (tools/vector-reads.py)\n')
        f.write('*\t' + ','.join(sorted(leaves & loaded)) + '\n')
        f.writelines(f'{n}\t{",".join(sorted(r))}\n' for n, r in sorted(got.items()))
    with open(types) as f, open('data/vectors/enum-paths.tsv', 'w') as o:
        o.write(f'# build {build}: owner, path, flags|values, the defined bits|values (tools/vector-reads.py)\n')
        o.writelines(line for line in f if not line.startswith('-- '))
    wide = sum('*' in r for r in got.values())
    print(f'reads.tsv: {len(got)} of {len(fns)} fns, {wide} read anything')


if sys.argv[1:] == ['paths']:
    paths()
elif len(sys.argv) == 5 and sys.argv[1] == 'tables':
    tables(*sys.argv[2:])
else:
    sys.exit(__doc__)
