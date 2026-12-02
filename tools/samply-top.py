#!/usr/bin/env python3
"""Flat profile of a samply recording: inclusive and self % per function on the busiest thread.

usage: tools/samply-top.py <profile.json> [--grep SUBSTR] [--top N]
  <profile.json> as given to `samply record -s --unstable-presymbolicate -o <profile.json>.gz`:
  reads <profile.json>.gz and its <profile.json>.syms.json sidecar (names come from the sidecar;
  Rust hashes stripped). Sorted by inclusive share; --grep keeps names containing SUBSTR.
"""
import argparse
import bisect
import gzip
import json
import re
from collections import Counter


def symbol_tables(syms):
    strings = syms["string_table"]
    out = {}
    for d in syms["data"]:
        rows = sorted((r["rva"], strings[r["symbol"]]) for r in d["symbol_table"])
        out[d["debug_name"]] = ([r[0] for r in rows], [r[1] for r in rows])
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("profile")
    ap.add_argument("--grep")
    ap.add_argument("--top", type=int, default=60)
    a = ap.parse_args()
    prof = json.load(gzip.open(a.profile + ".gz"))
    tables = symbol_tables(json.load(open(a.profile + ".syms.json")))
    t = max(prof["threads"], key=lambda t: t["samples"]["length"])
    frames, funcs, stacks, res = t["frameTable"], t["funcTable"], t["stackTable"], t["resourceTable"]
    libs = prof["libs"]

    names = {}

    def name(fi):
        if fi in names:
            return names[fi]
        f = frames["func"][fi]
        r = funcs["resource"][f]
        lib = libs[res["lib"][r]]["debugName"] if r is not None and r >= 0 else None
        addr = frames["address"][fi]
        n = t["stringArray"][funcs["name"][f]]
        if lib in tables and addr >= 0:
            keys, syms = tables[lib]
            i = bisect.bisect_right(keys, addr) - 1
            if i >= 0:
                n = re.sub(r"::h[0-9a-f]{16}$", "", syms[i])
        names[fi] = n
        return n

    chains = {}

    def chain(s):
        if s not in chains:
            out, x = [], s
            while x is not None:
                out.append(name(stacks["frame"][x]))
                x = stacks["prefix"][x]
            chains[s] = out
        return chains[s]

    incl, self_, n = Counter(), Counter(), 0
    for s in t["samples"]["stack"]:
        if s is None:
            continue
        n += 1
        c = chain(s)
        self_[c[0]] += 1
        for f in set(c):
            incl[f] += 1
    print(f"{n} samples, thread {t['name']}")
    shown = 0
    for f, c in incl.most_common():
        if a.grep and a.grep not in f:
            continue
        print(f"{100 * c / n:5.1f}% incl {100 * self_[f] / n:5.1f}% self  {f[:160]}")
        shown += 1
        if shown >= a.top:
            break


if __name__ == "__main__":
    main()
