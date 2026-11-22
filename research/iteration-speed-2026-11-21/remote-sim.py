#!/usr/bin/env python3
"""What-if for the build lock: actual (2 local + 2 remote) vs 2 local only, and vs remote for check/clippy only.

usage: python3 -I remote-sim.py [out/.locks.log]
Replays the window's agent build-lock requests FIFO (merge holds pinned at their real times on local
slots, taking priority). A remote hold moved local is scaled by that stage's local/remote median hold.
Prints agent hours of queue + hold per policy. Ignores yield-to-merge-build waits (same in every policy).
"""
import collections
import heapq
import statistics
import sys

sys.path.insert(0, __file__.rsplit('/', 1)[0])
from locks import parse, stage  # noqa: E402

S, U = 1795258800, 1795302900  # 2026-11-21 11:00 .. 23:15 UTC


def main():
    recs = [r for r in parse(sys.argv[1] if len(sys.argv) > 1 else 'out/.locks.log')
            if S <= r['req'] < U and r['lock'] == 'build']
    for r in recs:
        r['stage'] = stage(r)
        r['remote'] = r['cmd'].startswith('[remote]')
        r['hold'] = r['rel'] - r['acq']
    med = collections.defaultdict(list)
    for r in recs:
        med[(r['stage'], r['remote'])].append(r['hold'])
    ratio = {}
    for st in {r['stage'] for r in recs}:
        lo, re_ = med.get((st, False)), med.get((st, True))
        ratio[st] = statistics.median(lo) / statistics.median(re_) if lo and re_ else 1.0
    merges = [r for r in recs if r['wt'] == 'rustframework']
    agents = sorted((r for r in recs if r['wt'] != 'rustframework'), key=lambda r: r['req'])
    actual = sum(r['rel'] - r['req'] for r in agents)

    def sim(remote_ok, n_remote):
        local = [0.0, 0.0]
        remote = [0.0] * n_remote
        busy = sorted((m['acq'], m['rel']) for m in merges)
        tot = 0.0
        for r in agents:
            # a merge occupies the first local slot for its hold
            for a, b in busy:
                if a <= r['req'] < b:
                    local[0] = max(local[0], b)
            hold_l = r['hold'] * (ratio[r['stage']] if r['remote'] else 1.0)
            hold_r = r['hold'] / (ratio[r['stage']] if not r['remote'] else 1.0) if ratio[r['stage']] else r['hold']
            li = min(range(2), key=lambda i: local[i])
            start_l = max(r['req'], local[li])
            done_l = start_l + hold_l
            if remote_ok(r) and remote:
                ri = min(range(len(remote)), key=lambda i: remote[i])
                start_r = max(r['req'], remote[ri])
                # locked.sh tries local first, remote only while no local slot is free
                if start_l > r['req'] and start_r < start_l:
                    remote[ri] = start_r + hold_r
                    tot += remote[ri] - r['req']
                    continue
            local[li] = done_l
            tot += done_l - r['req']
        return tot

    print(f'agent build-lock requests: {len(agents)}; actual queue+hold {actual / 3600:.1f} h')
    print(f'local/remote hold ratio by stage: { {k: round(v, 2) for k, v in ratio.items()} }')
    capable = ('iterate', 'fixgate')  # prepush's bash -c job stays local (tools/locked.sh header)
    print(f'sim, 2 local + 2 remote, as today: {sim(lambda r: r["stage"].startswith(capable), 2) / 3600:.1f} h')
    print(f'sim, 2 local + 2 remote, check/clippy only: {sim(lambda r: "check/clippy" in r["stage"], 2) / 3600:.1f} h')
    print(f'sim, 2 local only: {sim(lambda r: False, 0) / 3600:.1f} h')


if __name__ == '__main__':
    main()
