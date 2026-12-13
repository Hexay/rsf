#!/usr/bin/env python3
"""data/vectors/lost-members.tsv and lost-reads.tsv for rsf_vectors::lost: the members whose type the old probe tap wrote
as null whatever it held, with the types that have them, and the fns reading one (`saved` = the entity's disk save has it).
usage: task rsre -- xref <build> lost-nulls > <tsv>; tools/vector-lost.py <build> <tsv>   (from the checkout root)
"""
import re, sys
from collections import defaultdict

MEMBERS, READS = 'data/vectors/lost-members.tsv', 'data/vectors/lost-reads.tsv'


def names(key):
    """`Ns.Type/Nested::Name`1(Params)` → its names, as in vector-outcomes.py."""
    ty, _, m = key.partition('::')
    m = re.sub(r'`#?\d+$', '', m[:m.index('(')])
    outer, slash, nested = re.sub(r'`#?\d+', '', ty).partition('/')
    nested = slash.replace('/', '.') + nested.replace('/', '.')
    return {f'{t}{nested}.{m}' for t in (outer, outer.rpartition('.')[2])}


def write(path, build, what, rows):
    if not rows:
        sys.exit(f'vector-lost: no rows for {path}')
    with open(path, 'w') as f:
        f.write(f'# build {build}: {what} (tools/vector-lost.py)\n')
        f.write('\n'.join(rows) + '\n')
    print(f'{path}: {len(rows)} rows')


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__.strip().splitlines()[-1])
    build, path = sys.argv[1:]
    members, reads = [], defaultdict(set)
    with open(path) as f:
        for line in f:
            kind, *row = line.rstrip('\n').split('\t')
            if kind == 'member':
                members.append('\t'.join(row))
            elif kind == 'read':
                key, member, saved = row
                for n in names(key):
                    reads[n, member].add(saved)
    write(MEMBERS, build, 'member, its C# type, the types that have it', members)
    # overloads share a name: one unsaved read makes it unsaved
    write(READS, build, 'fn, member it reads, whether a disk save carries it', [f'{f}\t{m}\t{max(s)}' for (f, m), s in sorted(reads.items())])


main()
