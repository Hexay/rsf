#!/usr/bin/env python3
"""Generated vector probe keys vs hand-written ones (tools/autoprobe.sh's validation, docs/net/AUTOPROBE.md).

usage: tools/autoprobe-check.py GENERATED.toml [HAND_DIR=data/vector-probes] [VECTORS=data/vectors]

Per fn both name: `state` precision (generated keys a hand probe also names / generated) and recall
(/ hand), and `written`: the fields vanilla wrote in the hand probe's captured vectors (post nodes) that the
generated probe records, by name or through the same `@Base` superset. Flags: rng/invokes/clock agreement.
"""
import json, pathlib, sys, tomllib


def probes(path):
    with open(path, 'rb') as f:
        return tomllib.load(f).get('probe', [])


def hand_index(hand_dir):
    by_fn = {}
    for p in sorted(pathlib.Path(hand_dir).glob('*.toml')):
        for pr in probes(p):
            by_fn.setdefault(pr['fn'], pr)
    def resolve(pr, depth=0):
        base = by_fn.get(pr.get('like')) if 'like' in pr and depth < 8 else None
        out = dict(resolve(base, depth + 1)) if base else {}
        out.update({k: v for k, v in pr.items() if k != 'like'})
        return out
    return {f: resolve(pr) for f, pr in by_fn.items()}


def written(vectors, fn):
    path = pathlib.Path(vectors) / f'{fn}.jsonl'
    out = set()
    if not path.exists():
        return None
    node_key = lambda n: (n.get('id'), n.get('type'), n.get('host'), n.get('at'))
    for line in path.open():
        rec = json.loads(line)
        pre = {node_key(n): n.get('v', {}) for n in rec.get('pre', {}).get('nodes', [])}
        for n in rec.get('post', {}).get('nodes', []):
            # post holds a node-id'd entity as a diff, an id-less part whole: count changed values only
            before = pre.get(node_key(n), {})
            out.update(k for k, v in n.get('v', {}).items() if k not in before or before[k] != v)
    return out


def main():
    gen_path = sys.argv[1]
    hand_dir = sys.argv[2] if len(sys.argv) > 2 else 'data/vector-probes'
    vectors = sys.argv[3] if len(sys.argv) > 3 else 'data/vectors'
    hand = hand_index(hand_dir)
    tp = gp = hp = wt = wc = 0
    for g in probes(gen_path):
        f = g['fn']
        h = hand.get(f)
        if not h:
            continue
        gs, hs = set(g.get('state', [])), set(h.get('state', []))
        gn, hn = {k for k in gs if not k.startswith('@')}, {k for k in hs if not k.startswith('@')}
        same_super = gs & hs - gn
        common = gn & hn
        w = written(vectors, f)
        miss = []
        if w is not None:
            covered = {k for k in w if k in gn or (k not in hn and same_super)}
            miss = sorted(w - covered)
            wt += len(w)
            wc += len(covered)
        tp += len(common); gp += len(gn); hp += len(hn)
        flags = ' '.join(f'{k}={int(bool(g.get(k)))}/{int(bool(h.get(k)))}' for k in ('rng', 'invokes', 'clock'))
        sup = f"gen {sorted(gs - gn)} hand {sorted(hs - hn)}"
        wtxt = '-' if w is None else f'{len(w) - len(miss)}/{len(w)}'
        print(f'{f}\tstate {len(common)}/{len(gn)} gen, {len(common)}/{len(hn)} hand\twritten {wtxt}\t{flags}\t@ {sup}\tmissed {miss[:8]}')
    pct = lambda a, b: f'{100 * a / b:.0f}%' if b else '-'
    print(f'== named state precision {pct(tp, gp)} ({tp}/{gp}), recall {pct(tp, hp)} ({tp}/{hp}); written recorded {pct(wc, wt)} ({wc}/{wt})')


if __name__ == '__main__':
    main()
