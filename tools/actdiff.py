"""actdiff.py <base report.json> <new report.json>: actions whose missing/extra keys changed between
two replays of one window, per connection (a regress entry's move, action by action)."""
import json
import sys


def acts(path):
    r = json.load(open(path))
    out = {}
    for c in r.get('connections', []):
        for a in c['report']['actions']:
            key = (c['conn'], a.get('n'), a['label'])
            out[key] = (sorted(a.get('missing', [])), sorted(a.get('extra', [])), a.get('t'))
    return out


def main():
    a, b = acts(sys.argv[1]), acts(sys.argv[2])
    better = worse = 0
    for k in sorted(set(a) | set(b), key=lambda k: (str(k[0]), k[1] or 0)):
        va, vb = a.get(k, ([], [], None)), b.get(k, ([], [], None))
        if va[:2] == vb[:2]:
            continue
        da, db = bool(va[0] or va[1]), bool(vb[0] or vb[1])
        tag = 'WORSE' if db and not da else 'BETTER' if da and not db else 'MOVED'
        better += tag == 'BETTER'
        worse += tag == 'WORSE'
        print(f'{tag:6} conn …{str(k[0])[-4:]} #{k[1]} {k[2]} t={vb[2] if vb[2] is not None else va[2]}')
        print(f'   base missing {va[0]} extra {va[1]}')
        print(f'   new  missing {vb[0]} extra {vb[1]}')
    print(f'better {better} worse {worse}')


main()
