#!/usr/bin/env python3
"""Wire-exact judge for regress outputs (research/porting-workflow-v2.md § Decisions; docs/net/replay/WIRE-JUDGE.md).

  wire-judge.py verdicts <regress log>...       final non-PASS verdict per entry (a later log wins), one per line:
                                                <entry>\t<FAIL|ERROR|MISSING>\t<wire|internal|error>\t<reasons>
  wire-judge.py quarantined <dir>               entries whose tracked item is an open quarantine
  wire-judge.py payload <store> <worktree>      per entry under <store> (out/regress), <worktree>'s newest run: each
                                                payload≠ action <entry>\t<conn>#<n>\t<rpc>\t<offset>\t<vanilla>\t<ours>
  wire-judge.py track <entry> <kind> <reasons> [--wave W] [--commit C] [--branches a,b] [--cause X] [--owner O]
                [--dir data/tracked] [--dry]    write or extend data/tracked/<entry>.toml (--dry: print it)
  wire-judge.py full < <changed paths>          exit 0 and `<reasons>: <path> (+N more)` when a path is in FULL_SET

A FAIL is `internal` when every WORSE reason is an internal metric (state≠, probes≠); anything else that is worse
(differ, payload≠, unmapped, kicked, cause back, sendcount, a det prefix shrinking, an unmeasured metric, an unknown reason)
is `wire`. ERROR and MISSING lines are `error`: no output to judge.
"""
import fnmatch
import json
import re
import sys
from datetime import date
from pathlib import Path

INTERNAL = re.compile(r"^(state≠|probes≠) (\d+)>(\d+)$")
METRIC = re.compile(r"^(\S+) (\d+)([<>])(\d+)$")
LINE = re.compile(r"^(PASS|FAIL|ERROR|MISSING)\s+(\S+)\s*(.*)$")
WORSE = re.compile(r" — WORSE: (.*?)(?: — | \[\d+(?:\.\d+)?s(?: cached)?\]|$)")


def reasons_of(rest):
    m = WORSE.search(rest)
    return [r.strip() for r in m.group(1).split("; ")] if m else []


def classify(status, reasons):
    if status != "FAIL":
        return "error"
    if reasons and all(INTERNAL.match(r) for r in reasons):
        return "internal"
    return "wire"


def verdicts(logs):
    final = {}
    for log in logs:
        p = Path(log)
        if not p.is_file():
            continue
        for line in p.read_text(errors="replace").splitlines():
            m = LINE.match(line)
            if m:
                final[m.group(2)] = (m.group(1), m.group(3))
    for entry, (status, rest) in final.items():
        if status == "PASS":
            continue
        rs = reasons_of(rest)
        why = "; ".join(rs) if rs else rest[:300]
        print(f"{entry}\t{status}\t{classify(status, rs)}\t{why}")


def q(s):
    return '"' + str(s).replace("\\", "\\\\").replace('"', '\\"') + '"'


def num(s):
    return s if s.isdigit() else q(s)


def track(argv):
    entry, kind, reasons = argv[:3]
    opt = {"wave": "", "commit": "", "branches": "", "cause": "", "owner": "exactness", "dir": "data/tracked"}
    dry = False
    it = iter(argv[3:])
    for a in it:
        if a == "--dry":
            dry = True
        elif a.startswith("--") and a[2:] in opt:
            opt[a[2:]] = next(it)
        else:
            sys.exit(f"wire-judge: unknown argument {a}")
    moves = []
    for r in reasons.split("; "):
        m = METRIC.match(r)
        moves.append((m.group(1), m.group(4), m.group(2)) if m else (r, "", ""))
    path = Path(opt["dir"]) / f"{entry}.toml"
    head = path.read_text() if path.is_file() else (
        f"entry = {q(entry)}\nkind = {q(kind)}\nstatus = \"open\"\nowner = {q(opt['owner'])}\n"
        f"cause = {q(opt['cause'] or 'unknown')}\nopened = {q(date.today().isoformat())}\n")
    obs = "".join(
        f"\n[[seen]]\nwhen = {q(date.today().isoformat())}\nkind = {q(kind)}\nmetric = {q(metric)}\n"
        f"before = {num(before)}\nafter = {num(after)}\ncommit = {q(opt['commit'])}\nwave = {q(opt['wave'])}\n"
        f"branches = [{', '.join(q(b) for b in opt['branches'].split(',') if b)}]\n"
        for metric, before, after in moves)
    if dry:
        print(f"# {path}{' (exists: appended)' if path.is_file() else ''}\n{head}{obs}", end="")
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(head + obs)
    print(path)


def quarantined(d):
    import tomllib
    for p in sorted(Path(d).glob("*.toml")):
        t = tomllib.loads(p.read_text())
        if t.get("kind") == "quarantine" and t.get("status") == "open":
            print(t.get("entry", p.stem))


def newest_run(entry_dir, owner):
    """The newest `last-<owner>-<pid>/` run (no tag) with a report.json (replay regress rundir.rs)."""
    runs = [d / "report.json" for d in entry_dir.glob(f"last-{owner}-*") if re.fullmatch(rf"last-{re.escape(owner)}-\d+", d.name)]
    return max((p for p in runs if p.is_file()), key=lambda p: p.stat().st_mtime, default=None)


def byte(x):
    return "end" if x is None else f"{x:#04x}"


def payload(store, owner):
    for d in sorted(Path(store).iterdir()):
        rep = newest_run(d, owner) if d.is_dir() else None
        try:
            r = json.loads(rep.read_text()) if rep else {}
        except (OSError, ValueError):
            continue
        for c in r.get("connections", []):
            for a in c.get("report", {}).get("actions", []):
                p = a.get("payload")
                if p and not a.get("unmapped"):
                    print(f"{d.name}\t{c.get('conn')}#{a['n']}\t{p['rpc']}\t{p['offset']}\t{byte(p['vanilla'])}\t{byte(p['ours'])}")


# The fast gate replays every entry, not a sample, when a push touches one of these (FASTGATE.md § Full set):
# code whose effect a sample can't bound (timing, clocks, determinism, RNG order, saves) or that judges every entry.
FULL_SET = [
    ("crates/rsf-server/src/metabolism/tod*", "time of day"),
    ("crates/rsf-server/src/clocks/*", "clocks"),
    ("crates/rsf-server/src/determinism/*", "determinism"),
    ("crates/rsf-server/src/rand/*", "RNG order"),
    ("crates/*/src/rng.rs", "RNG order"),
    ("crates/rsf-server/src/persist/*", "save"),
    ("tools/replay/src/payload*.rs", "judge"),
    ("tools/replay/src/remap.rs", "judge"),
    ("tools/replay/src/client.rs", "judge"),
    ("tools/replay/src/align.rs", "judge"),
    ("tools/replay/src/view.rs", "judge"),
    ("tools/replay/src/det/judge.rs", "judge"),
    ("tools/replay/src/regress/outcome*.rs", "judge"),
    ("tools/replay/src/regress/noise.rs", "judge"),
    ("tools/wire-judge.py", "judge"),
    ("tools/wave-judge.sh", "judge"),
    ("tools/replay/src/regress/run.rs", "gate"),
    ("tools/replay/src/regress/cache.rs", "gate"),
    ("tools/fastgate.sh", "gate"),
]


def full(paths):
    """`<reason>: <first path> (+N more)` and exit 0 when any changed path is in FULL_SET, else exit 1."""
    hits = [(p, why) for p in paths for pat, why in FULL_SET if fnmatch.fnmatchcase(p, pat)]
    if not hits:
        sys.exit(1)
    reasons = ", ".join(dict.fromkeys(why for _, why in hits))
    more = f" (+{len(hits) - 1} more)" if len(hits) > 1 else ""
    print(f"{reasons}: {hits[0][0]}{more}")


def main():
    if len(sys.argv) == 4 and sys.argv[1] == "payload":
        payload(sys.argv[2], sys.argv[3])
    elif len(sys.argv) == 2 and sys.argv[1] == "full":
        full([p.strip() for p in sys.stdin if p.strip()])
    elif len(sys.argv) >= 3 and sys.argv[1] == "verdicts":
        verdicts(sys.argv[2:])
    elif len(sys.argv) == 3 and sys.argv[1] == "quarantined":
        quarantined(sys.argv[2])
    elif len(sys.argv) >= 5 and sys.argv[1] == "track":
        track(sys.argv[2:])
    else:
        sys.exit(__doc__.split("\n\n")[1])


if __name__ == "__main__":
    main()
