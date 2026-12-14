"""The oracle batch's outputs from its per-fn state (docs/oracle/BATCH.md § Outputs): table.tsv, fails.md,
proven.tsv. Pure functions over out/oracle/{inputs/vanilla,results/<side>}; batch.py calls write_all."""

import json
import os
import re

SIDES = ("hand", "emit")
# ours' skip reasons meaning the side has no body for the fn (rsf_vectors::check, ServerPort::run)
UNPORTED = ("not ported", "no invoker")
STAND_INS = "ours: passes only with stand-ins"
COLS = ["fn", "side", "status", "inputs", "pass", "fail", "fail_unmodelled", "skip", "paired", "seeds", "trusted",
        "calls", "second", "first_diff", "first_input", "reason", "sha"]


def read_json(p):
    try:
        with open(p) as f:
            return json.load(f)
    except (OSError, ValueError):
        return None


def write_atomic(p, text):
    tmp = p + ".tmp"
    with open(tmp, "w") as f:
        f.write(text)
    os.replace(tmp, p)


def first_diff(why):
    """The value a fail names: `Type#id.field: vanilla …` → `Type.field`; FailUnmodelled's `<field>; <fail>` → the fail."""
    if "; " in why and not why.startswith(("ret", "static", "call")):
        why = why.split("; ", 1)[1]
    head = why.split(": ", 1)[0]
    m = re.match(r"^([\w.+<>`]+)#[^.]*\.(.+)$", head)
    return f"{m.group(1)}.{m.group(2)}" if m else head[:80]


def summarize(outcomes, tiers):
    """One fn's ours outcomes (`{src, outcome, why, paired, ret}` dicts) and `tiers` (src → rsf_vectors::tier::Tier) →
    counts, its distinct passes (evidence::Pass), first fail, top skip, and the fails on unlikely states, fewest
    changed fields first."""
    passes = {}
    r = {"pass": 0, "fail": 0, "failu": 0, "skip": 0, "paired": 0, "proving": 0, "first": None, "skips": {}, "unlikely": []}
    for o in sorted(outcomes, key=lambda o: o["src"]):
        k, tier = o["outcome"], tiers[o["src"]]
        if k in ("fail", "failu") and tier["origin"] == "unlikely":
            r["unlikely"].append([tier["differs"], o["src"], o["why"][:160]])
            continue
        r[k] += 1
        if k == "pass":
            r["paired"] += o["paired"]
            r["proving"] += o["paired"] > 0
            p = {"ret": o.get("ret"), "origin": tier["origin"], "paired": o["paired"] > 0, "stood": tier.get("stood", False)}
            passes[json.dumps(p, sort_keys=True)] = p
        elif k in ("fail", "failu") and (r["first"] is None or (k == "fail" and r["first"][2] == "failu")):
            r["first"] = (o["src"], o["why"], k)
        elif k == "skip":
            why = o["why"][:90]
            r["skips"][why] = r["skips"].get(why, 0) + 1
    r["passes"] = [passes[k] for k in sorted(passes)]
    r["unlikely"].sort()
    return r


def top(d):
    return max(d.items(), key=lambda kv: kv[1])[0] if d else ""


def row(fn, side, van, res, calls, verdicts):
    """A table row by the proof rule (BATCH.md § Proof). `verdicts`: (fn, side) → its `evidence::Proof` and the tier
    its second outcome came from ('' = the recordings')."""
    base = {"fn": fn, "side": side, "seeds": van.get("seeds", 0), "trusted": van.get("trusted", 0), "calls": calls,
            "inputs": van.get("inputs", 0), "first_diff": "", "first_input": "", "sha": "",
            "pass": 0, "fail": 0, "fail_unmodelled": 0, "skip": 0, "paired": 0, "second": "", "unlikely": []}
    if van.get("crashed"):
        return dict(base, status="SKIP", reason="vanilla crashed the oracle")
    if van.get("hung"):
        return dict(base, status="SKIP", reason=f"vanilla hung the oracle: {van['hung']}")
    if not van.get("inputs"):
        why = top(van.get("reasons", {})) or ("every input a no-op" if van.get("noop") else "no seed")
        return dict(base, status="SKIP", reason=f"vanilla: {why}")
    if res is None:
        return dict(base, status="SKIP", reason="ours not run yet")
    s = res["summary"]
    out = dict(base, sha=res.get("sha", ""), **{k: s[k] for k in ("pass", "fail", "skip", "paired")}, fail_unmodelled=s["failu"], unlikely=s["unlikely"])
    verdict, second = verdicts[fn, side]
    if s["first"]:
        bench = s["first"][2] == "failu"  # summarize prefers a real fail
        out.update(status="BENCH" if bench else "FAIL", first_input=s["first"][0], first_diff=first_diff(s["first"][1]),
                   reason=("bench: field not set: " if bench else "") + s["first"][1][:160])
    elif verdict == "OneReturn":
        out.update(status="SKIP", reason=f"ours: passes return only {json.dumps([p['ret'] for p in s['passes']])[:60]}")
    elif verdict == "OnlyUnlikely":
        out.update(status="SKIP", reason="ours: passes only on unlikely states")
    elif verdict == "OnlyStandIns":
        out.update(status="SKIP", reason=STAND_INS)
    elif verdict == "Proven":
        out.update(status="PASS", reason=f"{s['proving']} inputs paired", second=second)
    else:
        out.update(status="SKIP", reason=f"ours: {top(s['skips'])}" if s["skips"] else "ours: passes pair no value")
    return out


def unported(r):
    return r["status"] == "SKIP" and r["pass"] == 0 and any(u in r["reason"] for u in UNPORTED)


def proven(rows):
    """fn → its proving row: the hand side's PASS, or the emitted body's where no hand port runs."""
    by = {}
    for r in rows:
        by.setdefault(r["fn"], {})[r["side"]] = r
    out = {}
    for fn, s in sorted(by.items()):
        hand, emit = s.get("hand"), s.get("emit")
        if hand and hand["status"] == "PASS":
            out[fn] = hand
        elif emit and emit["status"] == "PASS" and (hand is None or unported(hand)):
            out[fn] = emit
    return out


def fails_md(rows, inputs_dir):
    fails = sorted((r for r in rows if r["status"] == "FAIL"), key=lambda r: (-r["calls"], -r["fail"], r["fn"]))
    lines = ["# Oracle fails, ranked by census calls", "",
             "Generated by tools/oracle/batch.py (docs/oracle/BATCH.md § Fail list). `side`: hand = the hand port, emit = the",
             "emitted body (translator line). `fail_unmodelled` counts are ours' unset pre fields (binds line).",
             "Reproduce one input: the stepdiff line under each fn.", "",
             "| # | fn | side | calls | fail | fail-unmod | pass | inputs | first differing field |", "|---|---|---|---|---|---|---|---|---|"]
    for i, r in enumerate(fails, 1):
        lines.append(f"| {i} | {r['fn']} | {r['side']} | {r['calls']} | {r['fail']} | {r['fail_unmodelled']} | {r['pass']} | "
                     f"{r['inputs']} | `{r['first_diff']}` |")
    lines.append("")
    for r in fails:
        lines += [f"## {r['fn']} ({r['side']})", "", f"- first input `{r['first_input']}`: {r['reason']}",
                  f"- `task stepdiff -- {r['fn']} --input {inputs_dir}/vectors/{r['fn']}.jsonl#{r['first_input']}`", ""]
    bench = sorted((r for r in rows if r["status"] == "BENCH"), key=lambda r: (-r["calls"], r["fn"]))
    lines += ["## Bench: field not set", "", "Ours ran without a listed field and differed. The reason names the first unset field, which needn't be the",
              "cause: a difference on an unrelated field can still be a port bug.", "",
              "| fn | side | calls | inputs failing | pass | differing field | reason |", "|---|---|---|---|---|---|---|"]
    lines += [f"| {r['fn']} | {r['side']} | {r['calls']} | {r['fail_unmodelled']} | {r['pass']} | `{r['first_diff']}` | {r['reason']} |" for r in bench]
    lines.append("")
    odd = sorted((r["unlikely"][0] + [r, len(r["unlikely"])] for r in rows if r["unlikely"]), key=lambda x: (x[0], -x[3]["calls"], x[3]["fn"]))
    lines += ["## Differs on an unlikely state", "", "No fail and no proof (rsf_vectors::tier), fewest changed fields first: one changed field can still be a port bug.", "",
              "| changed fields | fn | side | calls | inputs | input | difference |", "|---|---|---|---|---|---|---|"]
    lines += [f"| {n} | {r['fn']} | {r['side']} | {r['calls']} | {inputs} | `{src}` | {why} |" for n, src, why, r, inputs in odd]
    lines.append("")
    lines += ["## Stand-in only", "", "Every likely pass ran with an entity recorded by net id alone (BATCH.md § Proof): no proof.", ""]
    lines += [f"- {r['fn']} ({r['side']}): {r['pass']} passes" for r in rows if r["reason"] == STAND_INS] + [""]
    skips = {}
    for r in rows:
        if r["status"] == "SKIP":
            k = re.sub(r"\d+", "N", r["reason"])[:100]
            skips[k] = skips.get(k, 0) + 1
    lines += ["## Skip reasons (fns)", ""] + [f"- {n} × {k}" for k, n in sorted(skips.items(), key=lambda kv: -kv[1])[:40]]
    return "\n".join(lines) + "\n"


def write_all(out, fns, census, sha, verdicts):
    """Every output from out/oracle's state; returns (rows, proven)."""
    rows = []
    for fn in fns:
        van = read_json(f"{out}/inputs/vanilla/{fn}.json") or {}
        for side in SIDES:
            res = read_json(f"{out}/results/{side}/{fn}.json")
            if res is None and not os.path.isdir(f"{out}/results/{side}"):
                continue
            rows.append(row(fn, side, van, res, census.get(fn.replace("+", "."), 0), verdicts))
    write_atomic(f"{out}/table.tsv", "\t".join(COLS) + "\n" + "".join(
        "\t".join(str(r.get(c, "")).replace("\t", " ").replace("\n", " ") for c in COLS) + "\n" for r in rows))
    write_atomic(f"{out}/fails.md", fails_md(rows, f"{out}/inputs"))
    pv = proven(rows)
    write_atomic(f"{out}/proven.tsv", "# fn\tside\tpassing inputs\tpaired values\tsha\ttier of a second outcome the recordings lack (docs/oracle/BATCH.md § Proven)\n" + "".join(
        f"{fn}\t{r['side']}\t{r['pass']}\t{r['paired']}\t{r['sha'] or sha}\t{r['second']}\n" for fn, r in pv.items()))
    return rows, pv
