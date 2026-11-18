#!/usr/bin/env python3
"""Top self/inclusive functions from a `samply record -s --unstable-presymbolicate` profile.

    python3 research/iteration-speed-2026-11-18-samply.py <prof.json.gz> [N] [filter-substring]

Inclusive % counts each function once per sample (recursion-safe). Prints the N largest.
"""
import gzip
import json
import sys
from collections import Counter

path = sys.argv[1]
n = int(sys.argv[2]) if len(sys.argv) > 2 else 25
filt = sys.argv[3] if len(sys.argv) > 3 else ""
prof = json.load(gzip.open(path) if path.endswith(".gz") else open(path))
syms = {}  # lib debug name → {address: outermost symbol name} (from samply's .syms.json sidecar)
try:
    sj = json.load(open(path.replace(".json.gz", ".json.syms.json")))
    st = sj["string_table"]
    for lib in sj.get("data", []):
        tab = lib["symbol_table"]
        syms[lib["debug_name"]] = {a: st[tab[i]["symbol"]] for a, i in lib["known_addresses"]}
except (OSError, KeyError, ValueError):
    pass


def name_of(thread, frame_idx, libs):
    ft, ftab, st = thread["frameTable"], thread["funcTable"], thread["stringArray"]
    nm = st[ftab["name"][ft["func"][frame_idx]]]
    if nm.startswith("0x") and syms:
        res = ftab["resource"][ft["func"][frame_idx]]
        lib = libs[thread["resourceTable"]["lib"][res]] if res is not None and res >= 0 else None
        hit = syms.get(lib["debugName"], {}).get(int(nm, 16)) if lib else None
        if hit:
            return hit
    return nm


selfc, incl, total = Counter(), Counter(), 0
for th in prof["threads"]:
    samples, stack = th["samples"], th["stackTable"]
    cache = {}
    for s in samples["stack"]:
        if s is None:
            continue
        w = 1
        total += w
        names = []
        x = s
        while x is not None:
            f = stack["frame"][x]
            if f not in cache:
                cache[f] = name_of(th, f, prof.get("libs", []))
            names.append(cache[f])
            x = stack["prefix"][x]
        selfc[names[0]] += w
        for nm in set(names):
            incl[nm] += w
print(f"{total} samples")
print("== self")
for k, v in selfc.most_common(n):
    print(f"{100*v/total:5.1f}% {k[:150]}")
print("== inclusive" + (f" (filter {filt})" if filt else ""))
shown = 0
for k, v in incl.most_common():
    if filt in k:
        print(f"{100*v/total:5.1f}% {k[:150]}")
        shown += 1
        if shown >= n:
            break
