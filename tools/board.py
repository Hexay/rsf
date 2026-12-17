#!/usr/bin/env python3
"""The vector board: every vector of every set through every harness, then `porttags board` on the records
(docs/net/BOARD.md). Run at a checkout's top.

usage: tools/board.py run [NAME] [--emit] [--bins ID] [--legs a,b] [--sets a,b] [--set NAME=DIR]… [--only RUN:GROUP] [--jobs N]
       tools/board.py build [--emit]      only the test binaries, kept in out/board/bins/<tree id>/
       tools/board.py show RUN [--top N] [--fn T.M]
       tools/board.py compare OLD NEW [--top N]
  run:    out/board/<NAME>/ (default: the tree id and the time); binaries of this tree are built if there are none
  --emit: the emitted bodies too (their builds are slow)
  --bins: run another tree's kept binaries; --only: the vectors of one group of an earlier run
"""
import argparse, glob, hashlib, json, os, shutil, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor

ROOT = subprocess.run(["git", "rev-parse", "--show-toplevel"], capture_output=True, text=True, check=True).stdout.strip()
OUT = f"{ROOT}/out/board"
SETS = f"{ROOT}/tools/board-sets.tsv"
KEEP_BINS = 6
# no vector finishes for this long (the bench's boot included): the leg hangs
STALL = 300
MAX_RESTARTS = 200

SIM = ["--profile", "sim", "--no-default-features"]
# leg: side, crate, test, cargo flags, env
LEGS = {
    "server": ("hand", "rsf-server", "vectors", SIM, {}),
    "io": ("hand", "rsf-io", "vectors", [], {}),
    "farm": ("hand", "rsf-farm", "vectors", [], {}),
    "deploy": ("hand", "rsf-deploy", "vectors", [], {}),
    "vehicle": ("hand", "rsf-vehicle", "vectors", [], {}),
    "npc": ("hand", "rsf-npc", "vectors", [], {}),
    "invoke": ("hand", "rsf-invoke", "vectors", ["--profile", "sim"], {}),
    "server-emit": ("emit", "rsf-server", "vectors", SIM + ["--features", "emit"], {"RSF_VECTORS_EMIT": "1"}),
    "io-emit": ("emit", "rsf-io", "emit_vectors", SIM + ["--features", "emit"], {}),
}


def git(*a):
    return subprocess.run(["git", "-C", ROOT, *a], capture_output=True, text=True, check=True).stdout


def tree_id():
    """HEAD's sha, with a hash of the uncommitted source when there is any."""
    sha = git("rev-parse", "--short=12", "HEAD").strip()
    paths = ["crates", "Cargo.toml", "Cargo.lock", "data/vectors"]
    h = hashlib.sha256(git("diff", "HEAD", "--", *paths).encode())
    new = git("ls-files", "-o", "--exclude-standard", "--", *paths).split("\n")[:-1]
    for p in new:
        h.update(p.encode() + open(f"{ROOT}/{p}", "rb").read())
    dirty = bool(new) or bool(git("diff", "--name-only", "HEAD", "--", *paths).strip())
    return f"{sha}-{h.hexdigest()[:8]}" if dirty else sha


def build(legs, bid):
    """Builds the legs' test binaries `out/board/bins/<bid>` lacks; a later build can't replace those copies."""
    d = f"{OUT}/bins/{bid}"
    os.makedirs(d, exist_ok=True)
    for leg in legs:
        side, crate, test, flags, _ = LEGS[leg]
        if os.path.exists(f"{d}/{leg}"):
            continue
        cmd = ["nice", "-n", "10", "cargo", "test", "-j", "4", "--no-run", "--message-format=json", *flags, "-p", crate, "--test", test]
        if crate == "rsf-server" or side == "emit":
            cmd = [f"{ROOT}/tools/locked.sh", "build", *cmd]
        t = time.time()
        with open(f"{d}/{leg}.build.log", "w") as err:
            r = subprocess.run(cmd, cwd=ROOT, stdout=subprocess.PIPE, stderr=err, text=True)
        exe = None
        for line in r.stdout.splitlines():
            m = json.loads(line) if line.startswith("{") else {}
            if m.get("executable") and m.get("target", {}).get("name") == test and "test" in m["target"].get("kind", []):
                exe = m["executable"]
        if r.returncode or not exe:
            print(f"board: {leg}: build FAILED ({d}/{leg}.build.log); its vectors stay unknown", file=sys.stderr)
            continue
        if tree_id() != bid:
            sys.exit(f"board: the tree changed while {leg} built; commit or stop editing, then run again")
        subprocess.run(["cp", "--reflink=auto", exe, f"{d}/.{leg}.tmp"], check=True)
        os.replace(f"{d}/.{leg}.tmp", f"{d}/{leg}")
        print(f"board: built {leg} in {time.time() - t:.0f} s", file=sys.stderr)
    old = sorted((p for p in glob.glob(f"{OUT}/bins/*") if p != d), key=os.path.getmtime, reverse=True)[KEEP_BINS - 1:]
    if old:
        subprocess.run([f"{ROOT}/tools/rm-out.sh", *old], check=False)


def sets(only, extra):
    """name → absolute directory, from tools/board-sets.tsv (a glob's `*` part goes into the name) and --set."""
    out = {n: os.path.abspath(d) for n, _, d in (e.partition("=") for e in extra)}
    for n, d in out.items():
        if not os.path.isdir(d):
            sys.exit(f"board: --set {n}: no directory {d}")
    for line in open(SETS):
        if line.startswith("#") or not line.strip():
            continue
        name, pat = line.rstrip("\n").split("\t")
        for p in sorted(glob.glob(f"{ROOT}/{pat}")):
            if os.path.isdir(p):
                pre, _, post = f"{ROOT}/{pat}".partition("*")
                out[name.replace("*", p[len(pre):len(p) - len(post)])] = p
    if only:
        missing = set(only) - set(out)
        if missing:
            sys.exit(f"board: no set {sorted(missing)}; there are {sorted(out)}")
        out = {k: v for k, v in out.items() if k in only}
    return out


def steam_dir():
    meta = json.loads(subprocess.run(["cargo", "metadata", "-q", "--format-version", "1", "--no-deps"], cwd=ROOT, capture_output=True, text=True, check=True).stdout)
    libs = glob.glob(f"{meta.get('build_directory') or meta['target_directory']}/sim/build/steamworks-sys-*/out/libsteam_api.so")
    return os.path.dirname(max(libs, key=os.path.getmtime)) if libs else None


def ended(path):
    if not os.path.exists(path):
        return False
    with open(path, "rb") as f:
        f.seek(max(0, os.path.getsize(path) - (1 << 22)))
        last = f.read().rstrip(b"\n").rsplit(b"\n", 1)[-1]
    try:
        return "end" in json.loads(last)
    except ValueError:
        return False


def position(path):
    try:
        return open(f"{path}.at", "rb").read(8)
    except FileNotFoundError:
        return None


def attempt(exe, crate, env, path, log):
    """One process of the leg, killed when no vector finishes for STALL seconds. Returns (exit code or why, rss KB)."""
    p = subprocess.Popen(["nice", "-n", "10", "/usr/bin/time", "-f", "maxrss %M", "-o", f"{path}.rss", exe, "--nocapture"], cwd=f"{ROOT}/crates/{crate}", env=env, stdout=log, stderr=log, start_new_session=True)
    seen, since = None, time.time()
    while True:
        try:
            rc = p.wait(timeout=2)
            break
        except subprocess.TimeoutExpired:
            now = (position(path), os.path.getsize(path) if os.path.exists(path) else 0)
            if now != seen:
                seen, since = now, time.time()
            elif time.time() - since > STALL:
                os.killpg(p.pid, 9)
                p.wait()
                return f"no vector finished for {STALL} s", 0
    try:
        rss = int(open(f"{path}.rss").read().split("maxrss ")[1].split()[0])
    except (OSError, IndexError, ValueError):
        rss = 0
    return rc, rss


def run_leg(leg, run, bins, env):
    side, crate, _, _, extra = LEGS[leg]
    path, t = f"{run}/{leg}.jsonl", time.time()
    s = {"leg": leg, "side": side, "complete": False, "restarts": 0, "maxrss_kb": 0, "last": None}
    exe = f"{bins}/{leg}"
    if os.path.exists(exe):
        with open(f"{run}/{leg}.log", "a") as log:
            while True:
                before = position(path)
                s["last"], rss = attempt(exe, crate, {**env, **extra, "RSF_BOARD_OUT": path, "CARGO_MANIFEST_DIR": f"{ROOT}/crates/{crate}"}, path, log)
                s["maxrss_kb"] = max(s["maxrss_kb"], rss)
                s["complete"] = ended(path)
                # an attempt that started no new vector died outside them: another would too
                if s["complete"] or position(path) == before or s["restarts"] >= MAX_RESTARTS:
                    break
                s["restarts"] += 1
    else:
        s["last"] = "no binary"
    s["secs"] = round(time.time() - t, 1)
    with open(f"{run}/{leg}.status.json", "w") as f:
        json.dump(s, f)
    note = "" if s["complete"] else f"  INCOMPLETE (last: {s['last']}; {run}/{leg}.log): its missing vectors are unknown"
    print(f"board: {leg}: {s['secs']} s, {s['maxrss_kb'] // 1024} MB, {s['restarts']} restarts{note}", file=sys.stderr)
    return s


def group(spec):
    """RUN:GROUP → (the group's vector list, its legs)."""
    run, _, gid = spec.rpartition(":")
    run = run_dir(run)
    g = {x["id"]: x for x in json.load(open(f"{run}/groups.json"))}.get(gid) or sys.exit(f"board: {run} has no group {gid}")
    side = "emit" if gid.startswith("E") else "hand"
    return f"{run}/groups/{gid}.only", g["legs"] or [k for k, v in LEGS.items() if v[0] == side]


def run_dir(name):
    d = name if os.path.isdir(name) else f"{OUT}/{name}"
    return os.path.abspath(d) if os.path.exists(f"{d}/run.json") else sys.exit(f"board: no run {name} under {OUT}")


def report(*args):
    exe = subprocess.run([f"{ROOT}/tools/porttags-build.sh"], cwd=ROOT, capture_output=True, text=True)
    if exe.returncode:
        sys.exit(f"board: porttags doesn't build:\n{exe.stderr[-2000:]}")
    return subprocess.run([exe.stdout.strip(), "board", *args], cwd=ROOT).returncode


def run(a):
    legs = a.legs.split(",") if a.legs else [k for k, v in LEGS.items() if v[0] == "hand" or a.emit]
    only = None
    if a.only:
        only, legs = group(a.only)
    bid = a.bins or tree_id()
    if a.bins is None:
        build(legs, bid)
    elif not os.path.isdir(f"{OUT}/bins/{bid}"):
        sys.exit(f"board: no kept binaries {bid}; there are {sorted(map(os.path.basename, glob.glob(f'{OUT}/bins/*')))}")
    name = a.name or f"{bid}-{time.strftime('%m%d-%H%M%S')}"
    d = f"{OUT}/{name}"
    if os.path.exists(f"{d}/run.json"):
        sys.exit(f"board: {d} exists")
    os.makedirs(d, exist_ok=True)
    dirs = sets(a.sets.split(",") if a.sets else None, a.set)
    if only:
        shutil.copyfile(only, f"{d}/only")
    # written before any leg runs: a leg that never reports is missing, not absent
    sides = {LEGS[k][0] for k in legs}
    # a group's rerun needs only the legs that had its vectors; elsewhere a leg left out is a missing one
    expected = legs if only else [k for k, v in LEGS.items() if v[0] in sides]
    with open(f"{d}/run.json", "w") as f:
        json.dump({"name": name, "bins": bid, "sha": bid.split("-")[0], "dirty": "-" in bid, "sets": dirs, "legs": {k: LEGS[k][0] for k in expected},"only": a.only, "started": int(time.time())}, f, indent=1)
    env = {**os.environ, "RSF_BOARD_SETS": ":".join(f"{k}={v}" for k, v in dirs.items())}
    env.pop("RSF_BOARD_ONLY", None)
    if only:
        env["RSF_BOARD_ONLY"] = f"{d}/only"
    if steam := steam_dir():
        env["LD_LIBRARY_PATH"] = steam + (":" + env["LD_LIBRARY_PATH"] if env.get("LD_LIBRARY_PATH") else "")
    t = time.time()
    with ThreadPoolExecutor(a.jobs) as ex:
        done = list(ex.map(lambda leg: run_leg(leg, d, f"{OUT}/bins/{bid}", env), legs))
    print(f"board: {d}: legs {time.time() - t:.0f} s", file=sys.stderr)
    rc = report("show", d, "--top", str(a.top))
    return rc or (0 if all(s["complete"] for s in done) else 3)


def main():
    ap = argparse.ArgumentParser(usage=__doc__)
    sub = ap.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("run")
    r.add_argument("name", nargs="?")
    for f in ("--bins", "--legs", "--sets", "--only"):
        r.add_argument(f)
    r.add_argument("--set", action="append", default=[])
    r.add_argument("--emit", action="store_true")
    r.add_argument("--jobs", type=int, default=3)
    r.add_argument("--top", type=int, default=25)
    b = sub.add_parser("build")
    b.add_argument("--emit", action="store_true")
    s = sub.add_parser("show")
    s.add_argument("run")
    s.add_argument("--top", type=int, default=25)
    s.add_argument("--fn")
    c = sub.add_parser("compare")
    c.add_argument("old")
    c.add_argument("new")
    c.add_argument("--top", type=int, default=25)
    a = ap.parse_args()
    if a.cmd == "run":
        sys.exit(run(a))
    if a.cmd == "build":
        build([k for k, v in LEGS.items() if v[0] == "hand" or a.emit], tree_id())
    elif a.cmd == "show":
        sys.exit(report("show", run_dir(a.run), "--top", str(a.top), *(["--fn", a.fn] if a.fn else [])))
    else:
        sys.exit(report("compare", run_dir(a.old), run_dir(a.new), "--top", str(a.top)))


if __name__ == "__main__":
    main()
