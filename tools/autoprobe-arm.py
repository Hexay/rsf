#!/usr/bin/env python3
"""One arm file for a queue-probe capture (docs/net/PASSIVE-CAPTURE.md § Queue probes): every probe of the given
auto-*.toml whose fn has no vector yet, so a capture arms every chunk still missing vectors in one pass.

usage: tools/autoprobe-arm.py OUT.toml PROBES.toml… [--have DIR]…
  --have DIR: a vectors dir (`<fn>.jsonl` files, e.g. out/autoprobe/vec-er); its fns are left out.
"""
import pathlib, sys, tomllib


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


def main():
    args = sys.argv[1:]
    have_dirs = [args[i + 1] for i, a in enumerate(args) if a == '--have']
    rest = [a for i, a in enumerate(args) if a != '--have' and (i == 0 or args[i - 1] != '--have')]
    if len(rest) < 2:
        sys.exit(__doc__)
    out, inputs = pathlib.Path(rest[0]), [pathlib.Path(p) for p in rest[1:]]
    # never read the file being written
    if any(out.resolve() == p.resolve() for p in inputs):
        sys.exit(f'autoprobe-arm: {out} is also an input')
    have = {p.stem for d in have_dirs for p in pathlib.Path(d).glob('*.jsonl')}
    lines, kept, skipped = [f'# Arm file from {", ".join(map(str, inputs))} (tools/autoprobe-arm.py)\n'], 0, 0
    for p in inputs:
        with open(p, 'rb') as f:
            for pr in tomllib.load(f).get('probe', []):
                if pr['fn'] in have:
                    skipped += 1
                    continue
                lines.append('[[probe]]\n' + ''.join(f'{k} = {value(v)}\n' for k, v in pr.items()) + '\n')
                kept += 1
    out.write_text(''.join(lines))
    print(f'autoprobe-arm: {kept} probes to {out}, {skipped} with vectors left out')


if __name__ == '__main__':
    main()
