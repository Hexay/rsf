"""compare.py <trace latest.json> <rsf-game passes/<scene>/inputs.json> [--top N] : vanilla's traced
values vs ours by name: largest relative differences, then names only one side sets. A name can
have several vanilla values (CommandBuffer and compute parameters differ per kernel, e.g. the cloud
march's `_StepCount` 64 vs its shadow map's 8): ours is matched to the closest."""
import argparse
import json


def flat(v):
    if isinstance(v, (int, float)):
        return [float(v)]
    if isinstance(v, list):
        return [x for e in v for x in flat(e)]
    return []


def vanilla_values(snap):
    """name -> [(value, setter)], one per distinct value."""
    out = {}
    for e in snap['entries']:
        if e['kind'] not in ('global', 'cmd_global', 'compute') or not e['name']:
            continue
        v = (flat(e['value']), e['callers'][0] if e['callers'] else '')
        if all(v[0] != w for w, _ in out.get(e['name'], [])):
            out.setdefault(e['name'], []).append(v)
    return out


def closest(cands, ours):
    return min(cands, key=lambda c: rel(c[0], ours) if rel(c[0], ours) is not None else 1e9)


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
    van = vanilla_values(json.load(open(a.trace, encoding='utf-8')))
    ours = {k: flat(v) for k, v in json.load(open(a.inputs, encoding='utf-8')).items()}
    both = sorted(((rel(closest(van[k], ours[k])[0], ours[k]), k) for k in van.keys() & ours.keys()),
                  key=lambda r: -(r[0] or 0))
    print(f'{len(both)} shared, {len(van.keys() - ours.keys())} vanilla-only, '
          f'{len(ours.keys() - van.keys())} ours-only')
    print('\nlargest relative differences (vanilla closest | ours | setter | other vanilla values):')
    for r, k in both[:a.top]:
        v, who = closest(van[k], ours[k])
        others = [[round(x, 3) for x in w[:4]] for w, _ in van[k] if w != v][:3]
        print(f'  {k:40s} {r if r is not None else float("nan"):8.3f}  {[round(x, 4) for x in v[:4]]} | '
              f'{[round(x, 4) for x in ours[k][:4]]} | {who[:60]}' + (f' | {others}' if others else ''))
    print('\nvanilla sets, ours lacks:')
    for k in sorted(van.keys() - ours.keys())[:a.top]:
        print(f'  {k:40s} {[round(x, 4) for x in van[k][0][0][:4]]} | {van[k][0][1][:70]}')
    print('\nours sets, vanilla never did (in this trace):')
    print('  ' + ', '.join(sorted(ours.keys() - van.keys())[:a.top]))


if __name__ == '__main__':
    main()
