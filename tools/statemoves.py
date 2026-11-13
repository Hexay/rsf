"""statemoves.py <base report.json> <new report.json>: world-state diff groups whose count changed
between two replays of one window."""
import json
import sys


def groups(path):
    st = json.load(open(path)).get('state') or {}
    out = {}
    for g in st.get('groups', []):
        key = ' '.join(str(g.get(k)) for k in ('prefab', 'path', 'kind') if g.get(k) is not None)
        out[key] = (g.get('count', 0), (g.get('examples') or [''])[0])
    return out


a, b = groups(sys.argv[1]), groups(sys.argv[2])
for k in sorted(set(a) | set(b)):
    ca, cb = a.get(k, (0, ''))[0], b.get(k, (0, ''))[0]
    if ca != cb:
        print(f'{cb - ca:+d} {k} ({ca}->{cb}) {str(b.get(k, a.get(k))[1])[:160]}')
