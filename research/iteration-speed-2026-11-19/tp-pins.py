"""Pins and regress ceilings over time on origin/master.

Usage: python3 tp-pins.py [repo]
- Ceilings of the entries present at the first snapshot, summed per snapshot (same-set trend).
- `rsf.pins` sections: top-level fields of SpawnPins (crates/rsf-server/src/gather/pins.rs) and lines of
  pin-named files per module, now vs the first snapshot.
"""
import collections
import re
import subprocess
import sys
import tomllib

REPO = sys.argv[1] if len(sys.argv) > 1 else '/srv/agents/work/rustframework'
DAYS = ['2026-11-05', '2026-11-10', '2026-11-13', '2026-11-17', '2026-11-19']
KEYS = ('max_differ', 'max_state_diffs', 'max_unequal_probes')
PIN = re.compile(r'(pins?(_records)?\.rs$|^pin_|^pinned\.rs$|puppet|_ticks\.rs$)')


def git(*a):
    return subprocess.run(['git', '-C', REPO, *a], capture_output=True, text=True).stdout


def sha(day):
    return git('log', 'origin/master', '--first-parent', f'--before={day} 23:59', '-1', '--format=%h').strip()


def ceilings(s):
    out = {}
    for f in git('ls-tree', '--name-only', s, 'data/regress/').split():
        if f.endswith('.toml'):
            try:
                e = tomllib.loads(git('show', f'{s}:{f}')).get('expect', {})
            except tomllib.TOMLDecodeError:
                continue
            out[f] = tuple(e.get(k, 0) for k in KEYS)
    return out


def pin_loc(s):
    loc = collections.Counter()
    for line in git('grep', '-c', '', s, '--', 'crates/*.rs', 'tools/replay/*.rs').splitlines():
        _, path, n = line.rsplit(':', 2)
        if PIN.search(path.rsplit('/', 1)[-1]):
            parts = path.split('/')
            loc['/'.join(parts[1:4] if parts[1] == 'rsf-server' else parts[:2])] += int(n)
    return loc


def sections(s):
    src = git('show', f'{s}:crates/rsf-server/src/gather/pins.rs')
    m = re.search(r'pub struct SpawnPins \{(.*?)\n\}', src, re.S)
    return len(re.findall(r'^\s*pub [a-z_0-9]+:', m.group(1), re.M)) if m else 0


def main():
    shas = {d: sha(d) for d in DAYS}
    base = ceilings(shas[DAYS[0]])
    print(f'| day | entries | same {len(base)} entries: differ / state_diffs / unequal_probes | rsf.pins sections |')
    print('|---|---|---|---|')
    for d, s in shas.items():
        c = ceilings(s)
        same = [c[f] for f in base if f in c]
        sums = [sum(x[i] for x in same) for i in range(3)]
        print(f'| {d[5:]} | {len(c)} | {" / ".join(map(str, sums))} ({len(same)} kept) | {sections(s)} |')
    a, b = pin_loc(shas[DAYS[0]]), pin_loc(shas[DAYS[-1]])
    print('\n| pin code (module) | ' + DAYS[0][5:] + ' | ' + DAYS[-1][5:] + ' |\n|---|---|---|')
    for k, v in sorted(b.items(), key=lambda kv: -kv[1])[:12]:
        print(f'| {k} | {a[k]} | {v} |')
    print(f'| total | {sum(a.values())} | {sum(b.values())} |')


if __name__ == '__main__':
    main()
