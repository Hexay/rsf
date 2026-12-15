#!/usr/bin/env python3
"""One arm file for a queue-probe capture (docs/net/PASSIVE-CAPTURE.md § Queue probes): every probe of the given
auto-*.toml whose fn has no vector yet, so a capture arms every chunk still missing vectors in one pass.

usage: tools/autoprobe-arm.py OUT.toml PROBES.toml… [--have DIR]… [--first Type,Type…] [--only FNS.txt]
  --have DIR: a vectors dir (`<fn>.jsonl` files, e.g. out/autoprobe/vec-er); its fns are left out.
  --only FNS.txt: only these fns (one per line): a targeted recapture.
  --first: those declaring Types' probes go first (the tap patches in file order).
Every vector probe also records the ALWAYS statics.
"""
import pathlib, sys, tomllib

# `Powergrid.enabled && PowergridManager.ServerInstance != null` (isSpawned is null without an instance); rsf-io reads both
ALWAYS = ('Powergrid.enabled', 'PowergridManager.ServerInstance.isSpawned')
VECTOR_KEYS = ('state', 'graph', 'statics', 'clock', 'rng', 'invokes', 'roots', 'save')


def value(v):
    if isinstance(v, bool):
        return 'true' if v else 'false'
    if isinstance(v, int):
        return str(v)
    if isinstance(v, str):
        return '"' + v.replace('\\', '\\\\').replace('"', '\\"') + '"'
    if isinstance(v, list):
        return '[' + ', '.join(value(x) for x in v) + ']'
    if isinstance(v, dict):
        return '{ ' + ', '.join(f'{k} = {value(x)}' for k, x in v.items()) + ' }'
    raise ValueError(f'unsupported value {v!r}')


def block(pr):
    if any(k in pr for k in VECTOR_KEYS):
        pr = {**pr, 'statics': list(dict.fromkeys([*pr.get('statics', []), *ALWAYS]))}
    return '[[probe]]\n' + ''.join(f'{k} = {value(v)}\n' for k, v in pr.items()) + '\n'


def main():
    args = sys.argv[1:]
    opts = ('--have', '--first', '--only')
    have_dirs = [args[i + 1] for i, a in enumerate(args) if a == '--have']
    only = {l.strip() for i, a in enumerate(args) if a == '--only' for l in open(args[i + 1]) if l.strip()}
    first = {t for i, a in enumerate(args) if a == '--first' for t in args[i + 1].split(',')}
    rest = [a for i, a in enumerate(args) if a not in opts and (i == 0 or args[i - 1] not in opts)]
    if len(rest) < 2:
        sys.exit(__doc__)
    out, inputs = pathlib.Path(rest[0]), [pathlib.Path(p) for p in rest[1:]]
    # never read the file being written
    if any(out.resolve() == p.resolve() for p in inputs):
        sys.exit(f'autoprobe-arm: {out} is also an input')
    have = {p.stem for d in have_dirs for p in pathlib.Path(d).glob('*.jsonl')}
    probes = []
    for p in inputs:
        with open(p, 'rb') as f:
            probes += tomllib.load(f).get('probe', [])
    keep = [pr for pr in probes if pr['fn'] not in have and (not only or pr['fn'] in only)]
    keep.sort(key=lambda pr: pr['fn'].rsplit('.', 1)[0] not in first)
    head = f'# Arm file from {len(inputs)} probe files (tools/autoprobe-arm.py)\n'
    out.write_text(head + ''.join(map(block, keep)))
    lead = sum(pr['fn'].rsplit('.', 1)[0] in first for pr in keep)
    print(f'autoprobe-arm: {len(keep)} probes to {out} ({lead} of --first Types first), {len(probes) - len(keep)} left out (--have/--only)')


if __name__ == '__main__':
    main()
