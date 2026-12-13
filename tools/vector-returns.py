#!/usr/bin/env python3
"""data/vectors/returns.tsv: the value-returning fns some vector of which lacks its return (`ret = false`, or a
capture that never recorded it). rsf_vectors::paired: such a vector is no evidence for its fn. Return types are
read off the decompiled declarations; a fn whose declaration isn't found is listed with type `?` (not evidence).
Rerun after adding vectors (PROBES.md § Vectors).
usage: tools/vector-returns.py [--check]   (from the checkout root; needs out/decomp/<build>/src)
"""
import glob, json, os, re, sys
from collections import defaultdict

BUILD = '26139947'
OUT = 'data/vectors/returns.tsv'
MODS = r'(?:(?:public|private|protected|internal|static|virtual|override|sealed|abstract|async|new|unsafe|extern|readonly|partial)\s+)*'


def fns():
    """Fns with a vector that has no `ret` key."""
    out = set()
    for p in glob.glob('data/vectors/**/*.jsonl', recursive=True):
        with open(p) as f:
            for line in f:
                v = json.loads(line) if line.strip() else None
                if v and 'ret' not in v:
                    out.add(v['fn'])
    return out


def sources():
    files = defaultdict(list)
    for p in glob.glob(f'out/decomp/{BUILD}/src/**/*.cs', recursive=True):
        files[os.path.basename(p)[:-3]].append(p)
    return files


def returns(files, fn):
    """The declared return types of `Type[+Nested].Method`, by the class's own indentation."""
    ty, _, m = fn.rpartition('.')
    if m.startswith('set_') or m in ('.ctor', '.cctor', 'ctor', 'cctor'):
        return {'void'}
    if m.startswith('get_'):
        return {'(getter)'}
    path = re.split(r'[+.]', ty)
    while len(path) > 1 and path[0] not in files:  # namespaces
        path = path[1:]
    outer, nested = path[0], path[1:]
    got = set()
    for p in files.get(outer, []):
        with open(p, errors='replace') as f:
            lines = f.read().split('\n')
        depth = 1 + len(nested)
        inside = not nested
        decl = re.compile('^' + '\t' * depth + r'(?!\t)' + MODS + r'([\w.<>\[\],?() ]+?)\s+(?:[\w.<>]+\.)?' + re.escape(m) + r'(?:<[^>(]*>)?\s*\(')
        for l in lines:
            if nested and re.match('^' + '\t' * (depth - 1) + r'(?!\t)\S', l) and re.search(r'\b(class|struct)\b', l):
                inside = re.search(r'\b' + re.escape(nested[-1].split('`')[0]) + r'\b', l) is not None
            d = decl.match(l) if inside else None
            if d and d[1].split()[0] not in ('return', 'await', 'else', 'throw'):
                got.add(d[1].strip())
    return got


def main():
    files = sources()
    if not files:
        sys.exit(f'vector-returns: no out/decomp/{BUILD}/src')
    rows = ['# fn\treturn type: value-returning fns with a vector lacking its return (tools/vector-returns.py)']
    for f in sorted(fns()):
        t = returns(files, f)
        if t != {'void'}:
            rows.append(f'{f}\t{" | ".join(sorted(t)) or "?"}')
    text = '\n'.join(rows) + '\n'
    if '--check' in sys.argv:
        with open(OUT) as f:
            sys.exit(0 if f.read() == text else f'{OUT} is stale: run tools/vector-returns.py')
    with open(OUT, 'w') as f:
        f.write(text)
    print(f'{OUT}: {len(rows) - 1} fns')


main()
