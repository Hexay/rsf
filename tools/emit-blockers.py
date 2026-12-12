#!/usr/bin/env python3
"""Rank the `todo!` constructs that keep `rsre emit` bodies from being exact, by vectors and census calls.

usage: tools/emit-blockers.py <report.json> [--vectors DIR...] [--census out/census/<build>.json] [--md OUT] [--top N]

A fn is blocked by every construct its body has a `todo!` for; it is unlocked by a construct when that is its
only one ("sole"). Vectors: lines of `<T.M>.jsonl` under each DIR (nested `+` read as `.`), counted per name,
so overloads share them. Emit the census with `rsre emit <build> --keys <file>` (tools/rsre/README.md § emit).
"""
import argparse
import collections
import json
import os
import re
import sys

CATEGORY = [
    (re.compile(r"^(f32 local inlined by the decompiler).*"), r"\1"),
    (re.compile(r"^(unported Unity built-in) .*"), r"\1"),
    (re.compile(r"^(.*? of type|by-ref parameter|parameter type|return type|array of|box of|unbox of|constrained call on|operator|default\() .*"), r"\1 T"),
    (re.compile(r"^(rsf-unity signature differs): .*"), r"\1"),
    (re.compile(r"^(field|variable) \S+$"), r"\1 X"),
    (re.compile(r"^(call to generic method) .*"), r"\1"),
    (re.compile(r"\(([A-Za-z0-9_.]+)→([A-Za-z0-9_.]+)\)"), r"(\1→\2)"),
]


def category(todo: str) -> str:
    for rx, rep in CATEGORY:
        if rx.match(todo) or rx.search(todo):
            return rx.sub(rep, todo)
    return todo


def norm(tag: str) -> str:
    return tag.replace("+", ".").replace("/", ".")


def vector_counts(dirs):
    out = collections.Counter()
    for d in dirs:
        for root, _, files in os.walk(d):
            for f in files:
                if f.endswith(".jsonl"):
                    with open(os.path.join(root, f), "rb") as fh:
                        out[norm(f[:-6])] += sum(1 for _ in fh)
    return out


def census_calls(path):
    if not path:
        return {}
    with open(path) as fh:
        return {m["Key"]: m.get("Calls", 0) for m in json.load(fh)["Methods"]}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("report")
    ap.add_argument("--vectors", nargs="*", default=[])
    ap.add_argument("--census")
    ap.add_argument("--md")
    ap.add_argument("--top", type=int, default=40)
    a = ap.parse_args()
    with open(a.report) as fh:
        rows = json.load(fh)["rows"]
    vec = vector_counts(a.vectors)
    calls = census_calls(a.census)

    stat = collections.defaultdict(lambda: dict(fns=0, vfns=0, vecs=0, calls=0, sole=0, sole_vecs=0, sole_vfns=0, ex=collections.Counter()))
    tot = dict(fns=0, err=0, clean=0, todo=0, vfns=0, vclean=0, vecs=0, vclean_vecs=0, rsfunity=0)
    for r in rows:
        tot["fns"] += 1
        v = vec.get(norm(r["Tag"]), 0)
        c = calls.get(r["Key"], 0)
        if r.get("Error"):
            if "rsf-unity ports it" in r["Error"]:
                tot["rsfunity"] += 1
            else:
                tot["err"] += 1
                stat["(emit failed) " + r["Error"].split(":")[0]]["fns"] += 1
            continue
        tot["vfns"] += v > 0
        tot["vecs"] += v
        cats = sorted({category(t) for t in r["Todos"]})
        if not cats:
            tot["clean"] += 1
            tot["vclean"] += v > 0
            tot["vclean_vecs"] += v
            continue
        tot["todo"] += 1
        for k in cats:
            s = stat[k]
            s["fns"] += 1
            s["vfns"] += v > 0
            s["vecs"] += v
            s["calls"] += c
            if len(cats) == 1:
                s["sole"] += 1
                s["sole_vfns"] += v > 0
                s["sole_vecs"] += v
        for t in r["Todos"]:
            stat[category(t)]["ex"][t] += 1

    ranked = sorted(stat.items(), key=lambda kv: (-kv[1]["sole_vecs"], -kv[1]["vecs"], -kv[1]["sole"], -kv[1]["fns"], kv[0]))
    lines = [
        f"methods {tot['fns']}: {tot['clean']} clean, {tot['todo']} with todo!, {tot['err']} failed, {tot['rsfunity']} rsf-unity-ported",
        f"vectored {tot['vfns']} fns / {tot['vecs']} vectors: {tot['vclean']} fns / {tot['vclean_vecs']} vectors clean",
        "",
        "| # | construct | sole: fns (vectored) / vectors | any: fns (vectored) / vectors | census calls | examples |",
        "|---|---|---|---|---|---|",
    ]
    for i, (k, s) in enumerate(ranked[: a.top], 1):
        ex = "; ".join(f"{t} ({n})" for t, n in s["ex"].most_common(3)) if any(t != k for t in s["ex"]) else ""
        k_md = k.replace("|", "\\|")
        ex = ex.replace("|", "\\|")
        lines.append(f"| {i} | {k_md} | {s['sole']} ({s['sole_vfns']}) / {s['sole_vecs']} | {s['fns']} ({s['vfns']}) / {s['vecs']} | {s['calls']:.3g} | {ex} |")
    text = "\n".join(lines) + "\n"
    if a.md:
        with open(a.md, "w") as fh:
            fh.write(f"# emit blockers\n\n`{' '.join(sys.argv)}`\n\nRanked by vectors of fns the construct alone blocks, then by all it touches.\n\n" + text)
    sys.stdout.write("\n".join(lines[: min(len(lines), 5 + 25)]) + "\n")


if __name__ == "__main__":
    main()
