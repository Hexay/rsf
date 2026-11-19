"""Do recent ports sit on ported callees? Callee status for a sample of tags added since a commit.

Usage: python3 tp-deps.py [since_sha=96ddac4b] [n=60]
Runs `rsre xref callees` per sampled method (~2 s each; background it). Callees outside
Assembly-CSharp, trivial ones (IL <= 12) and the shared engine helpers (systems.toml `shared`)
are counted apart. Needs DOTNET_ROLL_FORWARD=Major on a .NET-10-only machine (rsre targets net9).
"""
import collections
import fnmatch
import json
import os
import random
import re
import subprocess
import sys
import tomllib

REPO = '/srv/agents/work/rustframework'
SINCE = sys.argv[1] if len(sys.argv) > 1 else '96ddac4b'
N = int(sys.argv[2]) if len(sys.argv) > 2 else 60
TAG = re.compile(r'///\s*port:\s*([^\s]+)')


def tags_at(sha):
    out = subprocess.run(['git', '-C', REPO, 'grep', '-h', '/// port:', sha, '--', 'crates/*.rs'],
                         capture_output=True, text=True).stdout
    return {m.group(1) for m in map(TAG.search, out.splitlines()) if m}


def main():
    led = json.load(open(f'{REPO}/out/ledger/26139947.json'))
    idx = {m['Key']: m for m in json.load(open(f'{REPO}/out/decomp/26139947/index.json'))['Methods']}
    cen = {m['Key']: m['Status'] for m in json.load(open(f'{REPO}/out/census/26139947.json'))['Methods']}
    shared = tomllib.load(open(f'{REPO}/data/systems.toml', 'rb'))['closure']['shared']
    ported = {k for t in led['Tags'] for k in t['Keys']}
    new = tags_at('origin/master') - tags_at(SINCE)
    keys = [t['Keys'][0] for t in led['Tags'] if t['Tag'] in new and len(t['Keys']) == 1]
    random.seed(3)
    sample = random.sample(keys, min(N, len(keys)))
    env = dict(os.environ, DOTNET_ROLL_FORWARD='Major')
    st = collections.Counter()
    callers_with_unported = 0
    for k in sample:
        out = subprocess.run(['dotnet', f'{REPO}/tools/rsre/bin/Release/net9.0/rsre.dll', 'xref', '26139947',
                              'callees', k], capture_output=True, text=True, env=env).stdout
        any_un = False
        for line in out.splitlines():
            m = re.search(r'->\s+(\S+\(.*?\))\s+\[', line)
            if not m:
                continue
            c = m.group(1)
            meta = idx.get(c)
            dotted = c.split('(')[0].replace('::', '.').replace('/', '.')
            if not meta or meta['Assembly'] != 'Assembly-CSharp':
                st['engine/other assembly'] += 1
            elif c in ported:
                st['ported'] += 1
            elif any(fnmatch.fnmatch(dotted, g) or fnmatch.fnmatch(dotted.split('.', 1)[-1], g) for g in shared):
                st['shared helper, unported'] += 1
            elif meta['IlSize'] <= 12:
                st['trivial, unported'] += 1
            elif cen.get(c) == 'pinned':
                st['pinned'] += 1
            else:
                st['unported'] += 1
                any_un = True
        callers_with_unported += any_un
    print(f'{len(new)} tags added since {SINCE}; sampled {len(sample)}')
    tot = sum(st.values())
    for k, v in st.most_common():
        print(f'- {k}: {v} ({100 * v // tot}%)')
    print(f'- sampled ports with >= 1 non-trivial unported callee: {callers_with_unported}/{len(sample)}')


if __name__ == '__main__':
    main()
