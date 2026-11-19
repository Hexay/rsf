"""Verification mix per port tag: per-function vectors vs probe attributes (e2e replay/regress only).

Usage: python3 tp-verify.py [repo] [build] > verify.md
- vector: a data/vectors/**/<Type.Method>.jsonl exists for the tag and its crate implements
  rsf_vectors::check::Port (the crate's vector/ module dispatches by fn name; skips not counted).
- probe: `#[port]`/`#[hit]` within the tag's doc block (replay probes + selective gate only).
Area = crate, or rsf-server's top module.
"""
import collections
import glob
import json
import os
import re
import sys

REPO = sys.argv[1] if len(sys.argv) > 1 else '/srv/agents/work/rustframework'
BUILD = sys.argv[2] if len(sys.argv) > 2 else '26139947'


def main():
    led = json.load(open(f'{REPO}/out/ledger/{BUILD}.json'))
    vec = collections.Counter()
    for p in glob.glob(f'{REPO}/data/vectors/**/*.jsonl', recursive=True):
        vec[os.path.basename(p)[:-6]] += 1
    vec_crates = {p.split('/crates/')[1].split('/')[0]
                  for p in glob.glob(f'{REPO}/crates/*/src/vector/mod.rs')}
    cache = {}
    rows = collections.defaultdict(collections.Counter)
    vec_tagged = set()
    for t in led['Tags']:
        path, line = t['Where'].rsplit(':', 1)
        crate = path.split('/')[1]
        area = crate
        if crate == 'rsf-server':
            area = 'server/' + path.split('/')[3].removesuffix('.rs')
        if path not in cache:
            cache[path] = open(f'{REPO}/{path}', errors='replace').read().split('\n')
        lines = cache[path]
        i = int(line)
        block = []
        while i < len(lines) and (lines[i].lstrip().startswith(('///', '#[')) or not lines[i].strip()):
            block.append(lines[i])
            i += 1
        probe = any(re.match(r'\s*#\[([\w:]*::)?(port|hit)\b', b) for b in block)
        name = '.'.join(t['Tag'].split('.')[-2:])
        has_vec = crate in vec_crates and name in vec
        if has_vec:
            vec_tagged.add(name)
        r = rows[area]
        r['tags'] += 1
        r['vector'] += has_vec
        r['probe'] += probe and not has_vec
        r['neither'] += not probe and not has_vec
    tot = collections.Counter()
    print('| area | tags | vector | probe only | neither |\n|---|---|---|---|---|')
    for a, r in sorted(rows.items(), key=lambda kv: -kv[1]['tags']):
        tot.update(r)
        if r['tags'] >= 40:
            print(f"| {a} | {r['tags']} | {r['vector']} | {r['probe']} | {r['neither']} |")
    small = {k: v for k, v in rows.items() if v['tags'] < 40}
    st = collections.Counter()
    for v in small.values():
        st.update(v)
    print(f"| {len(small)} smaller areas | {st['tags']} | {st['vector']} | {st['probe']} | {st['neither']} |")
    print(f"| **total** | {tot['tags']} | {tot['vector']} | {tot['probe']} | {tot['neither']} |")
    print(f"\nvector fns: {len(vec)} names; with a tag in a vector crate: {len(vec_tagged)}; "
          f"vector crates: {sorted(vec_crates)}")


if __name__ == '__main__':
    main()
