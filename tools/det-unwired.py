#!/usr/bin/env python3
"""Ported methods vanilla calls in a det recording that ours' run of the same entry never reaches.

Vanilla side: a census replay of the recording (RSF_TAP_CENSUS=1 det-record with INPUT=<its det-input.bin>), named
by `rsre census <build> <census.json> --repo <private root>` (that command writes <repo>/out/census, so never the
shared one). Ours side: the entry's newest `last-*/coverage.json`. Only tags that record a hit count: rsf-server,
non-const (crates/rsf-port/src/lib.rs). Each census is also diffed against the others given, so a method called in
one recording only is the scenario's, not boot's. research/det-unwired.md holds the reading.
usage: det-unwired.py <out dir> <entry>:<named census json>:<entry store dir>…
"""
import json, pathlib, sys

REPO = pathlib.Path(__file__).resolve().parent.parent


def newest_hits(store):
    c = sorted(store.glob('last-*/coverage.json'), key=lambda p: p.stat().st_mtime)
    return set(json.loads(c[-1].read_text())['hits']) if c else set()


def instrumented(tags):
    for t in tags:
        path, line = t.rsplit(':', 1)
        if not path.startswith('crates/rsf-server/'):
            continue
        src = (REPO / path).read_text().splitlines()
        sig = next((l for l in src[int(line) - 1:int(line) + 12] if ' fn ' in f' {l.strip()}'), '')
        if 'const fn' not in sig:
            return True
    return False


def main():
    out = pathlib.Path(sys.argv[1])
    union = set()
    for root in [out / 'regress'] + sorted((out / 'det').glob('repin-*/out/regress')):
        for st in root.glob('det-*'):
            union |= newest_hits(st)
    args = [a.split(':') for a in sys.argv[2:]]
    census = {n: {m['Name']: m for m in json.loads(pathlib.Path(c).read_text())['Methods']} for n, c, _ in args}
    for name, _, store in args:
        hits = newest_hits(pathlib.Path(store))
        others = set().union(*(set(c) for n, c in census.items() if n != name))
        called = [m for m in census[name].values() if m['Status'] == 'ported' and instrumented(m['Ours'])]
        missed = sorted(((m['Total'], m['Name'], m['Ours'][0], m['Name'] in union, m['Name'] in others)
                         for m in called if m['Name'] not in hits), reverse=True)
        own = [r for r in missed if not r[4]]
        print(f'## {name}\n\n{len(called)} instrumented ported methods called; ours misses {len(missed)} '
              f'({sum(not r[3] for r in missed)} reached by no det run); {len(own)} of the misses are this recording\'s only.\n')
        print('| vanilla calls | method | port tag | reached by another det run |\n|---:|---|---|---|')
        for total, m, tag, elsewhere, _ in own[:30]:
            print(f'| {total} | `{m}` | `{tag}` | {"yes" if elsewhere else "no"} |')
        print()


if __name__ == '__main__':
    main()
