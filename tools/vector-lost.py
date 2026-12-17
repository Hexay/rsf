#!/usr/bin/env python3
"""data/vectors/lost-keys.tsv and lost-reads.tsv for rsf_vectors::lost: the keys the old probe tap wrote as null whatever
they held, and the fns that read one. Run it again after adding vectors without `enc`, or for a new game build.
usage: tools/vector-lost.py <build> <vector dir>…   (from the checkout root)
"""
import json, os, re, subprocess, sys, tempfile
from collections import defaultdict

KEYS, READS = 'data/vectors/lost-keys.tsv', 'data/vectors/lost-reads.tsv'


def names(key):
    """`Ns.Type/Nested::Name`1(Params)` → its names, as in vector-outcomes.py."""
    ty, _, m = key.partition('::')
    m = re.sub(r'`#?\d+$', '', m[:m.index('(')])
    outer, slash, nested = re.sub(r'`#?\d+', '', ty).partition('/')
    nested = slash.replace('/', '.') + nested.replace('/', '.')
    return {f'{t}{nested}.{m}' for t in (outer, outer.rpartition('.')[2])}


def null(x):
    return x is None or isinstance(x, list) and any(map(null, x)) or isinstance(x, dict) and any(map(null, x.values()))


def nulls(dirs):
    """(node type, key) of every null an old-tap vector holds; a static's type is empty."""
    found = set()
    for d in dirs:
        for root, _, files in os.walk(d):
            for name in files:
                if not name.endswith('.jsonl'):
                    continue
                with open(os.path.join(root, name)) as f:
                    for line in f:
                        v = json.loads(line) if '"pre"' in line else {}
                        if 'fn' not in v or 'enc' in v:
                            continue
                        for snap in (v['pre'], v.get('post') or {}):
                            for n in snap.get('nodes', []):
                                found.update((n['type'], k) for k, x in n['v'].items() if null(x))
                            found.update(('', k) for k, x in snap.get('s', {}).items() if null(x))
    return found


def write(path, build, what, rows):
    if not rows:
        sys.exit(f'vector-lost: no rows for {path}')
    with open(path, 'w') as f:
        f.write(f'# build {build}: {what} (tools/vector-lost.py)\n')
        f.write('\n'.join(rows) + '\n')
    print(f'{path}: {len(rows)} rows')


def main():
    if len(sys.argv) < 3:
        sys.exit(__doc__.strip().splitlines()[-1])
    build, dirs = sys.argv[1], sys.argv[2:]
    found = sorted(nulls(dirs))
    with tempfile.NamedTemporaryFile('w', suffix='.tsv') as t:
        t.write('\n'.join('\t'.join(k) for k in found) + '\n')
        t.flush()
        r = subprocess.run(['task', '-s', 'rsre', '--', 'xref', build, 'lost-nulls', t.name], capture_output=True, text=True)
    if r.returncode:
        sys.exit(r.stderr[-2000:] or r.stdout[-2000:])
    keys, reads = set(), defaultdict(set)
    for line in r.stdout.splitlines():
        kind, *row = line.split('\t')
        if kind == 'key':
            keys.add('\t'.join(row))
        elif kind == 'read':
            key, member, source = row
            for n in names(key):
                reads[n, member].add(source)
    print(f'{len(found)} keys hold a null, {len({tuple(k.split(chr(9))[:2]) for k in keys})} of an always-lost type')
    write(KEYS, build, 'node type (empty: static), key, member, its C# type', sorted(keys))
    # overloads share a name; a member's source is the same for all of them
    write(READS, build, 'fn, member it reads, where its value comes from (call, saved, prefab)', [f'{f}\t{m}\t{min(s)}' for (f, m), s in sorted(reads.items())])


main()
