#!/usr/bin/env python3
"""Oracle batch (docs/oracle/BATCH.md): every seeded fn x its inputs through vanilla (`mono-oracle synth`) and ours
(rsf-server's vectors test, hand ports and emitted bodies) -> out/oracle/{table.tsv,fails.md,proven.tsv}.
Resumable and incremental: vanilla reruns a fn only when its seeds or the oracle changed, ours only when its
inputs changed or `porttags changed` names its tag since the last run. Background it; it takes build locks.

usage: tools/oracle/batch.py [--mut N] [--max-seeds N] [--only F,...] [--sides hand,emit] [--all] [--install]
                             [--skip-vanilla] [--seeds DIR ...]
  --all: ours reruns every fn; --install: copy proven.tsv to data/oracle/proven.tsv (porttags progress reads it)."""

import argparse
import glob
import hashlib
import json
import os
import shutil
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import limits  # noqa: E402
import table  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
OUT = os.path.join(ROOT, "out", "oracle")
# out/oracle/itemgen: `mono-oracle itemgen` seeds (docs/oracle/BATCH.md § Items)
SEEDS = ["data/vectors", "out/autoprobe/vec-er", "out/autoprobe/vec-near", "out/autoprobe/vec-all", "out/oracle/itemgen"]
MONO = os.path.join(ROOT, "tools/mono-oracle")
# vanilla's outputs depend on these sources only (the install is fixed per build)
ORACLE_SRCS = ["tools/mono-oracle/src", "crates/rsf-vectors/src", "crates/rsf-unity/src"]
EMIT_SRCS = ("crates/rsf-server/src/emit/", "crates/rsf-emit/")
MAX_RESTARTS = 50
# hand ports outside rsf-server: each crate's vector test reports only its own fns, "not ported" for the rest
ENGINE_FREE = ("rsf-io", "rsf-deploy", "rsf-farm", "rsf-vehicle", "rsf-npc")


def rank(o):
    """Which crate's outcome of one vector stands: a fail over a pass over a skip over `not ported`."""
    unported = o["outcome"] == "skip" and o["why"].startswith(table.UNPORTED)
    return {"fail": 4, "failu": 3, "pass": 2, "skip": 1}[o["outcome"]] - 1 * unported


def log(msg):
    print(f"[{time.strftime('%H:%M:%S')}] {msg}", flush=True)


def git(*args):
    return subprocess.run(["git", "-C", ROOT, *args], capture_output=True, text=True, check=True).stdout


def run(cmd, logname, env=None, cwd=ROOT):
    with open(os.path.join(OUT, "logs", logname), "a") as f:
        f.write(f"\n== {time.strftime('%F %T')} {' '.join(cmd)}\n")
        f.flush()
        return subprocess.run(cmd, cwd=cwd, env={**os.environ, **(env or {})}, stdout=f, stderr=subprocess.STDOUT).returncode


def norm(name):
    """`Outer+Inner.M(Int32)` (a tag or vector fn) -> `Outer.Inner.M`."""
    return name.split("(", 1)[0].replace("+", ".")


def oracle_key():
    """The built binary plus the sources' bytes on disk: untracked and uncommitted edits count (a new module isn't in
    `git ls-files`); the binary, since a run on a stale build would otherwise cache keys for the current sources."""
    h = hashlib.sha1()
    with open(f"{MONO}/target/release/mono-oracle", "rb") as fh:
        h.update(fh.read())
    for d in ORACLE_SRCS:
        for dirpath, dirs, files in sorted(os.walk(os.path.join(ROOT, d))):
            dirs.sort()
            for f in sorted(files):
                with open(os.path.join(dirpath, f), "rb") as fh:
                    h.update(f.encode() + fh.read())
    return h.hexdigest()[:16]


def vanilla(a):
    log("building mono-oracle")
    # local: remote-build.sh builds the main workspace, never this one (2026-12-12); an own --message-format keeps it here
    if run(["../locked.sh", "build", "nice", "-n", "10", "cargo", "build", "-q", "--release", "-j", "4", "--message-format", "short"],
           "build.log", cwd=MONO):
        sys.exit("batch: mono-oracle build failed (out/oracle/logs/build.log)")
    seeds = [os.path.join(ROOT, s) for s in (a.seeds or SEEDS) if os.path.isdir(os.path.join(ROOT, s))]
    cmd = [f"{MONO}/target/release/mono-oracle", "synth", f"{OUT}/inputs", "--mut", str(a.mut), "--max-seeds", str(a.max_seeds)]
    cmd += ["--only", a.only] if a.only else []
    env = {"RSF_ORACLE_BIN": oracle_key()}
    for i in range(MAX_RESTARTS):
        log(f"vanilla: synth over {len(seeds)} seed dirs (start {i + 1})")
        # cwd = logs: Mono drops mono_crash.*.json into its cwd
        with open(os.path.join(OUT, "logs", "synth.log"), "a") as f:
            rc, hung, why = limits.locked(cmd + seeds, f"{OUT}/inputs", f, {**os.environ, **env}, os.path.join(OUT, "logs"))
        if rc == 0:
            return
        if why:
            log(f"vanilla: synth killed on {hung} ({why}); recorded hung, restarting")
            continue
        if rc in (1, 2):
            sys.exit(f"batch: synth failed rc={rc} (out/oracle/logs/synth.log)")
        log(f"vanilla: synth died (rc {rc}); the fn it was on is recorded as crashed, restarting")
    sys.exit("batch: synth kept crashing")


def head_state():
    return {"sha": git("rev-parse", "HEAD").strip(), "dirty": bool(git("status", "--porcelain", "-uno", "--", "crates", "tools").strip())}


def changed(side, state):
    """Normalized names of fns whose code changed since this side's last run, or None for all of them."""
    last = state.get(side)
    if not last or last.get("dirty"):
        return None
    p = subprocess.run(["cargo", "run", "-q", "--release", "-j", "4", "-p", "porttags", "--", "changed", "--base", last["sha"]],
                       cwd=ROOT, capture_output=True, text=True)
    if p.returncode or p.stdout.startswith("ALL"):
        log(f"{side}: everything reruns ({(p.stdout or p.stderr).splitlines()[0][:160] if (p.stdout or p.stderr) else 'porttags failed'})")
        return None
    if side == "emit":
        paths = git("diff", "--name-only", last["sha"], "--").splitlines()
        if any(x.startswith(EMIT_SRCS) for x in paths):
            log("emit: emitted code changed, everything reruns")
            return None
    return {norm(t) for t in p.stdout.split()}


def ours(side, fns, vkeys, head):
    sel = os.path.join(OUT, f"sel-{side}")
    if os.path.lexists(sel):
        subprocess.run(["tools/rm-out.sh", sel], cwd=ROOT, check=True)
    os.makedirs(sel)
    for f in fns:
        os.symlink(f"{OUT}/inputs/vectors/{f}.jsonl", f"{sel}/{f}.jsonl")
    out = os.path.join(OUT, "runs", f"{time.strftime('%Y%m%d-%H%M%S')}-{side}.jsonl")
    env = {"RSF_VECTORS_DIR": sel, "RSF_VECTORS_OUTCOMES": out}
    feats = []
    if side == "emit":
        env["RSF_VECTORS_EMIT"] = "1"
        feats = ["--features", "emit"]
    log(f"{side}: ours on {len(fns)} fns")
    # each test fails on any vector fail: the outcomes file is the result
    run(["tools/locked.sh", "build", "nice", "-n", "10", "cargo", "test", "-q", "-j", "4", "--profile", "sim",
         "--no-default-features", *feats, "-p", "rsf-server", "--test", "vectors", "--", "server_vectors", "--nocapture"],
        f"ours-{side}.log", env)
    for c in ENGINE_FREE if side == "hand" else ():
        run(["tools/locked.sh", "build", "nice", "-n", "10", "cargo", "test", "-q", "-j", "4", "-p", c, "--test", "vectors",
             "--", "--nocapture"], f"ours-{side}.log", env)
    if not os.path.exists(out):
        sys.exit(f"batch: {side} wrote no outcomes (out/oracle/logs/ours-{side}.log)")
    best = {}
    with open(out) as fh:
        for line in fh:
            o = json.loads(line)
            k = (o["fn"], o["src"])
            if k not in best or rank(o) > rank(best[k]):
                best[k] = o
    by = {f: [] for f in fns}
    for (f, _), o in best.items():
        by.setdefault(f, []).append(o)
    os.makedirs(f"{OUT}/results/{side}", exist_ok=True)
    for f, outs in by.items():
        s = table.summarize(outs, tiers(f)) if outs else dict(table.summarize([], {}), skips={"no outcome (vectors not loaded)": 1})
        table.write_atomic(f"{OUT}/results/{side}/{f}.json", json.dumps({"vkey": vkeys.get(f), "sha": head["sha"], "summary": s}))


def tiers(fn):
    """src -> the tier synth wrote on the input (docs/oracle/BATCH.md § Tiers)."""
    with open(f"{OUT}/inputs/vectors/{fn}.jsonl") as f:
        return {v["src"]: v["judged"] for v in map(json.loads, f)}


def verdicts(fns):
    """(fn, side) -> (`evidence::Proof`, its second outcome's tier) (docs/oracle/BATCH.md § Proof)."""
    lines = []
    for side in table.SIDES:
        for f in fns:
            res = table.read_json(f"{OUT}/results/{side}/{f}.json")
            if res and "passes" in res["summary"]:
                lines.append(json.dumps({"fn": f, "side": side, "passes": res["summary"]["passes"]}))
    p = subprocess.run(["cargo", "run", "-q", "--release", "-j", "4", "-p", "rsf-vectors", "--bin", "proof"], cwd=ROOT,
                       input="\n".join(lines), stdout=subprocess.PIPE, text=True, check=True)
    return {(f, side): (v, second) for f, side, v, second in (x.split("\t") for x in p.stdout.splitlines())}


def census():
    calls = {}
    for p in glob.glob(os.path.join(ROOT, "out/census/*.json")):
        if p.endswith(".raw.json"):
            continue
        with open(p) as f:
            for m in json.load(f).get("Methods", []):
                calls[m["Name"]] = calls.get(m["Name"], 0) + m.get("Total", 0)
    return calls


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--mut", type=int, default=16)
    ap.add_argument("--max-seeds", type=int, default=24)
    ap.add_argument("--only", default="")
    ap.add_argument("--sides", default="hand,emit")
    ap.add_argument("--all", action="store_true")
    ap.add_argument("--install", action="store_true")
    ap.add_argument("--skip-vanilla", action="store_true")
    ap.add_argument("--seeds", nargs="*")
    a = ap.parse_args()
    os.makedirs(os.path.join(OUT, "logs"), exist_ok=True)
    os.makedirs(os.path.join(OUT, "runs"), exist_ok=True)
    if not a.skip_vanilla:
        vanilla(a)
    vans = {os.path.basename(p)[:-5]: table.read_json(p) or {} for p in glob.glob(f"{OUT}/inputs/vanilla/*.json")}
    only = [o for o in a.only.split(",") if o]
    picked = sorted(f for f, v in vans.items() if v.get("inputs") and (not only or any(f == o or f.startswith(o + ".") for o in only)))
    state = table.read_json(f"{OUT}/state.json") or {}
    head = head_state()
    for side in [s for s in a.sides.split(",") if s]:
        moved = None if a.all else changed(side, state)
        rerun = []
        for f in picked:
            res = table.read_json(f"{OUT}/results/{side}/{f}.json")
            if res is None or "passes" not in res["summary"] or res.get("vkey") != vans[f].get("key") or moved is None or norm(f) in moved:
                rerun.append(f)
        log(f"{side}: {len(rerun)} of {len(picked)} fns to run")
        if rerun:
            ours(side, rerun, {f: vans[f].get("key") for f in rerun}, head)
        if not only:
            state[side] = head
            table.write_atomic(f"{OUT}/state.json", json.dumps(state))
    rows, pv = table.write_all(OUT, sorted(vans), census(), head["sha"], verdicts(sorted(vans)))
    count = lambda side, st: sum(r["side"] == side and r["status"] == st for r in rows)  # noqa: E731
    for side in ("hand", "emit"):
        log(f"{side}: PASS {count(side, 'PASS')} FAIL {count(side, 'FAIL')} SKIP {count(side, 'SKIP')}")
    log(f"oracle-proven fns: {len(pv)} (out/oracle/proven.tsv); fails: out/oracle/fails.md")
    if a.install:
        shutil.copyfile(f"{OUT}/proven.tsv", os.path.join(ROOT, "data/oracle/proven.tsv"))
        log("installed data/oracle/proven.tsv")


if __name__ == "__main__":
    main()
