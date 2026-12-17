#!/usr/bin/env python3
"""One per-fn vector status over every harness: rsf-server's RSF_VECTORS_STATUS json plus the engine-free crates'
vector tests (`<fn>: pass N fail N [fail-unmodelled N] skip N [proving N] (reasons)` lines of their --nocapture logs, `ef-<crate>.log`).
A crate's `not ported` skips are another crate's fn: dropped. Output: the RSF_VECTORS_STATUS shape, what
`porttags fnlocal --status` and `porttags select --vectors` read.
`--sum` adds status files per fn (missing ones skipped).
usage: tools/vector-status.py <server status.json | -> <ef log dir> | --sum <status.json>…   (json on stdout)
"""
import json, os, re, sys
from collections import Counter, defaultdict

EF = ['io', 'farm', 'deploy', 'vehicle', 'npc']
LINE = re.compile(r'^(\S+): pass (\d+) fail (\d+)(?: fail-unmodelled (\d+))? skip (\d+)(?: proving (\d+))?(?: proving-old (\d+) save-unlisted (\d+))?(?: constant (\d+) rets (\S+))?(?: \((.*)\))?$')
# rsf_vectors::run::RET
RET = 'ret='


def ef_status(logdir):
    out = defaultdict(Counter)
    for c in EF:
        log = f'{logdir}/ef-{c}.log'
        if not os.path.exists(log):
            print(f'vector-status: no {log}', file=sys.stderr)
            continue
        for l in open(log, errors='replace'):
            m = LINE.match(l.rstrip('\n'))
            if not m:
                continue
            f, p, fl, fu, sk, pr, old, unl, const, rets, why = m.groups()
            notp = sum(int(n) for r, n in re.findall(r'([^,]+?) ×(\d+)', why or '') if r.strip() == 'not ported')
            out[f].update({'pass': int(p), 'fail': int(fl), 'fail_unmodelled': int(fu or 0), 'skip': int(sk) - notp, 'proving': int(pr or 0),
                           'proving_old': int(old or pr or 0), 'save_unlisted': int(unl or 0), 'constant': int(const or 0)})
            if rets and rets != '-':
                out[f].update({RET + r: int(n) for r, _, n in (x.rpartition(':') for x in rets.split('|'))})
    return out


def merged(server, logdir):
    st = defaultdict(Counter)
    for f, c in (server or {}).items():
        st[f].update(c)
    for f, c in ef_status(logdir).items():
        st[f].update(c)
    keys = ('pass', 'fail', 'skip', 'fail_unmodelled', 'proving', 'proving_old', 'save_unlisted', 'constant', 'untrusted_fail', 'unported')
    return {f: {k: c.get(k, 0) for k in (*keys, *(k for k in c if k.startswith(RET)))} for f, c in st.items()}


def summed(paths):
    st = defaultdict(Counter)
    for p in paths:
        if os.path.exists(p):
            for f, c in json.load(open(p)).items():
                st[f].update(c)
    return {f: dict(c) for f, c in st.items()}


def main():
    if sys.argv[1:2] == ['--sum']:
        json.dump(summed(sys.argv[2:]), sys.stdout, sort_keys=True)
        return
    if len(sys.argv) != 3:
        sys.exit(__doc__.strip().splitlines()[-1])
    server = None if sys.argv[1] == '-' else json.load(open(sys.argv[1]))
    json.dump(merged(server, sys.argv[2]), sys.stdout, sort_keys=True)


if __name__ == '__main__':
    main()
