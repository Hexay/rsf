#!/usr/bin/env python3
"""data/vectors/outcomes.tsv for rsf_vectors::evidence::returns: every bool and enum fn with what its IL can return
(`constant` = that is the whole body, `one` value, `many`), and the constant fns of any other type.
Names are `Type[.Nested].Method`, with and without namespace.
usage: task rsre -- xref <build> return-values > <tsv>; tools/vector-outcomes.py <build> <tsv>   (from the checkout root)
"""
import re, sys
from collections import defaultdict

OUT = 'data/vectors/outcomes.tsv'


def names(key):
    """`Ns.Type/Nested::Name`1(Params)` → its names."""
    ty, _, m = key.partition('::')
    m = re.sub(r'`\d+$', '', m[:m.index('(')])
    outer, slash, nested = re.sub(r'`\d+', '', ty).partition('/')
    nested = slash.replace('/', '.') + nested.replace('/', '.')
    return {f'{t}{nested}.{m}' for t in (outer, outer.rpartition('.')[2])}


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__.strip().splitlines()[-1])
    build, path = sys.argv[1:]
    kinds = defaultdict(set)
    with open(path) as f:
        for line in f:
            if line.startswith('-- '):  # rsre's row count
                continue
            key, kind, many = line.rstrip('\n').split('\t')
            for n in names(key):
                kinds[n].add((kind, many))
    rows = []
    for n, got in kinds.items():
        # overloads and same-named types share a name: the weakest of them
        kind = next((k for k in ('enum', 'bool') if any(g == k for g, _ in got)), 'other')
        values = next(v for v in ('many', 'one', 'constant') if any(g == v for _, g in got))
        if kind != 'other' or values == 'constant':
            rows.append(f'{n}\t{kind}\t{values}')
    if not rows:
        sys.exit(f'vector-outcomes: {path} holds no method')
    with open(OUT, 'w') as f:
        f.write(f'# build {build}: fn, return type, values its IL can return (tools/vector-outcomes.py)\n')
        f.write('\n'.join(sorted(rows)) + '\n')
    print(f'{OUT}: {len(rows)} fns')


main()
