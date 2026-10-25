"""compare.py <trace latest.json> <rsf-game passes/<scene>/inputs.json> [--top N] : vanilla's traced
globals (Shader.SetGlobal* first, else the last CommandBuffer.SetGlobal*) vs ours by name: largest
relative differences, then names only one side sets."""
import argparse
import json


def flat(v):
    if isinstance(v, (int, float)):
        return [float(v)]
    if isinstance(v, list):
        return [x for e in v for x in flat(e)]
    return []


def vanilla_globals(snap):
    out = {}
    for e in snap['entries']:
        if e['kind'] not in ('global', 'cmd_global') or not e['name']:
            continue
        if e['kind'] == 'global' or e['name'] not in out:
            out[e['name']] = (flat(e['value']), e['callers'][0] if e['callers'] else '')
    return out


def rel(a, b):
    n = min(len(a), len(b))
    if n == 0:
        return None
    return max(abs(x - y) / max(abs(x), abs(y), 1e-6) for x, y in zip(a[:n], b[:n]))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('trace')
    ap.add_argument('inputs')
    ap.add_argument('--top', type=int, default=40)
    a = ap.parse_args()
    van = vanilla_globals(json.load(open(a.trace, encoding='utf-8')))
    ours = {k: flat(v) for k, v in json.load(open(a.inputs, encoding='utf-8')).items()}
    both = sorted(((rel(van[k][0], ours[k]), k) for k in van.keys() & ours.keys()),
                  key=lambda r: -(r[0] or 0))
    print(f'{len(both)} shared, {len(van.keys() - ours.keys())} vanilla-only, '
          f'{len(ours.keys() - van.keys())} ours-only')
    print('\nlargest relative differences (vanilla | ours | setter):')
    for r, k in both[:a.top]:
        v, who = van[k]
        print(f'  {k:40s} {r if r is not None else float("nan"):8.3f}  {[round(x, 4) for x in v[:4]]} | '
              f'{[round(x, 4) for x in ours[k][:4]]} | {who[:70]}')
    print('\nvanilla sets, ours lacks:')
    for k in sorted(van.keys() - ours.keys())[:a.top]:
        print(f'  {k:40s} {[round(x, 4) for x in van[k][0][:4]]} | {van[k][1][:70]}')
    print('\nours sets, vanilla never did (in this trace):')
    print('  ' + ', '.join(sorted(ours.keys() - van.keys())[:a.top]))


if __name__ == '__main__':
    main()
