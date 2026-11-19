"""Port vs vanilla body size on a random sample of resolved tags; optionally dump pairs for reading.

Usage: python3 tp-pairs.py [n=300] [dump_dir]
Prints Rust/C# line ratios by crate. dump_dir gets <i>.rs / <i>.cs pairs (decompile text: keep it
out of tracked files).
"""
import collections
import importlib.util
import json
import os
import random
import re
import statistics
import sys

REPO = '/srv/agents/work/rustframework'
spec = importlib.util.spec_from_file_location('surface', os.path.join(os.path.dirname(__file__), 'tp-surface.py'))
surface = importlib.util.module_from_spec(spec)
spec.loader.exec_module(surface)
surface.SRC = f'{REPO}/out/decomp/26139947/src'  # its import read our argv as a repo path


def rust_fn(path, line):
    """Lines of the fn whose doc block holds the tag at 1-based `line`."""
    ls = open(f'{REPO}/{path}', errors='replace').read().split('\n')
    i = line
    while i < len(ls) and not re.search(r'\bfn\s+\w+', ls[i]):
        i += 1
    depth, out, opened = 0, [], False
    for l in ls[i:]:
        out.append(l)
        depth += l.count('{') - l.count('}')
        opened = opened or '{' in l
        if opened and depth <= 0:
            break
    return '\n'.join(out)


def main():
    n = int(sys.argv[1]) if len(sys.argv) > 1 else 300
    dump = sys.argv[2] if len(sys.argv) > 2 else None
    led = json.load(open(f'{REPO}/out/ledger/26139947.json'))
    tags = [t for t in led['Tags'] if t['Kind'] == 'method' and len(t['Keys']) == 1]
    random.seed(7)
    ratios = collections.defaultdict(list)
    kept = 0
    for t in random.sample(tags, min(n, len(tags))):
        k = t['Keys'][0]
        ty, rest = k.split('::', 1)
        cs = surface.body(ty, rest.split('(')[0])
        if not cs or cs.count('\n') < 3:
            continue
        path, line = t['Where'].rsplit(':', 1)
        rs = rust_fn(path, int(line))
        a, b = rs.count('\n') + 1, cs.count('\n') + 1
        ratios[path.split('/')[1]].append(a / b)
        if dump and kept < 12:
            os.makedirs(dump, exist_ok=True)
            open(f'{dump}/{kept}.rs', 'w').write(f'// {t["Where"]} {t["Tag"]}\n{rs}\n')
            open(f'{dump}/{kept}.cs', 'w').write(cs)
        kept += 1
    allr = [r for v in ratios.values() for r in v]
    print(f'{len(allr)} pairs; Rust/C# lines median {statistics.median(allr):.2f}, '
          f'p25 {statistics.quantiles(allr, n=4)[0]:.2f}, p75 {statistics.quantiles(allr, n=4)[2]:.2f}')
    for c, v in sorted(ratios.items(), key=lambda kv: -len(kv[1])):
        if len(v) >= 5:
            print(f'- {c}: {len(v)} pairs, median {statistics.median(v):.2f}')


if __name__ == '__main__':
    main()
