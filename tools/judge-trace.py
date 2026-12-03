#!/usr/bin/env python3
"""Reduces `strace -f -k -ttt -y` of a regress run (stdin) to the judge-module write check (stdout, JSON).

usage: judge-trace.py <replay binary>   (fed by tools/judge-trace.sh)
Frames in the replay binary resolve to source files through `addr2line -i` (inlined chains included). Judge
files are porttags' judged.rs JUDGES. Pass = `hashed_written_with_judge_frames` and
`judge_before_last_hashed_write` both empty. See research/speed/gate-throughput.md § Judge modules.
"""
import json
import re
import subprocess
import sys
from collections import defaultdict
from pathlib import Path

BIN = sys.argv[1]
JUDGED_RS = Path(__file__).resolve().parent / "porttags/src/judged.rs"
WRITE_SC = {"write", "writev", "pwrite64", "pwritev", "pwritev2", "ftruncate", "copy_file_range"}
PATH_SC = {"creat", "rename", "renameat", "renameat2", "unlink", "unlinkat", "linkat", "truncate"}
RUNDIR = re.compile(r"(?:^|[/\"<])out/regress/([^/]+)/last-[^/<>\"]+/([^/<>\"]+)")
HEAD = re.compile(r"^(\d+)\s+(\d+\.\d+)\s+(\w+)\((.*)$")
RESUMED = re.compile(r"^(\d+)\s+(\d+\.\d+)\s+<\.\.\. (\w+) resumed>(.*)$")
FRAME = re.compile(r"^ > (\S+?)\(.*\) \[0x([0-9a-f]+)\]")
# processes in execve order: the first is the regress parent, the rest its replay children
execs = []


def const_list(src, name):
    body = re.search(rf"const {name}: &\[&str\] = &\[(.*?)\];", src, re.S)
    return re.findall(r'"([^"]+)"', body.group(1)) if body else []


def judge_of(path, judges, not_judges):
    i = path.find("tools/replay/src/")
    rel = path[i:] if i >= 0 else ""
    return rel if rel.endswith(".rs") and rel not in not_judges and any(rel.startswith(j) for j in judges) else None


def hashed(name):
    # tools/wave-hashes.sh `sums`
    return re.search(r"\.(jsonl|sav|json)$", name) is not None and name not in ("report.json", "coverage.json")


def text_delta():
    for l in subprocess.run(["readelf", "-lW", BIN], capture_output=True, text=True).stdout.splitlines():
        f = l.split()
        if f and f[0] == "LOAD" and "E" in f[7:-1]:
            return int(f[2], 16) - int(f[1], 16)
    raise SystemExit("no executable LOAD segment")


def parse(lines):
    stacks, recs, tgid, unfinished, cur = {}, [], {}, {}, None
    execs.clear()

    def flush(rec):
        if rec is None:
            return
        pid, t, sc, args, frames = rec
        if sc in ("clone", "clone3", "fork", "vfork"):
            r = re.search(r"= (\d+)", args)
            if r:
                tgid[r.group(1)] = tgid.get(pid, pid) if "CLONE_THREAD" in args else r.group(1)
            return
        if sc == "execve":
            execs.append(tgid.get(pid, pid))
            return
        write = sc in WRITE_SC or sc in PATH_SC or (sc in ("openat", "open") and re.search(r"O_WRONLY|O_RDWR|O_CREAT|O_TRUNC", args))
        names = [m.group(2) for m in RUNDIR.finditer(args)] if write else []
        sid = stacks.setdefault(tuple(frames), len(stacks))
        known = re.match(r'(AT_FDCWD, "|\d+<)[^">]*replay-sendcount-known\.toml[">]', args) is not None
        recs.append((tgid.get(pid, pid), t, sc, names, known, sid))

    for line in lines:
        if line.startswith(" > "):
            m = FRAME.match(line)
            if cur is not None and m and m.group(1) == BIN:
                cur[4].append(int(m.group(2), 16))
            continue
        flush(cur)
        cur = None
        if m := RESUMED.match(line):
            t, sc, args = unfinished.pop(m.group(1), (float(m.group(2)), m.group(3), ""))
            cur = (m.group(1), t, sc, args + m.group(4), [])
        elif m := HEAD.match(line):
            if line.rstrip().endswith("<unfinished ...>"):
                unfinished[m.group(1)] = (float(m.group(2)), m.group(3), m.group(4))
            else:
                cur = (m.group(1), float(m.group(2)), m.group(3), m.group(4), [])
    flush(cur)
    return stacks, recs


def symbolize(addrs):
    delta, srcs, cur = text_delta(), {}, None
    p = subprocess.run(["addr2line", "-e", BIN, "-i", "-a"], input="".join(f"{a + delta - 1:#x}\n" for a in addrs), capture_output=True, text=True)
    for l in p.stdout.splitlines():
        if l.startswith("0x"):
            cur = int(l, 16) - delta + 1
            srcs[cur] = set()
        elif cur is not None:
            srcs[cur].add(l.split(":")[0])
    return srcs


def main():
    src = JUDGED_RS.read_text()
    judges, not_judges = const_list(src, "JUDGES"), set(const_list(src, "NOT_JUDGES"))
    stacks, recs = parse(sys.stdin)
    addrs = sorted({a for s in stacks for a in s})
    srcs = symbolize(addrs)
    smods = {sid: {j for a in s for f in srcs.get(a, ()) if (j := judge_of(f, judges, not_judges))} for s, sid in stacks.items()}
    files = defaultdict(lambda: {"hashed": False, "writes": 0, "judges": defaultdict(int)})
    procs = defaultdict(lambda: {"last_hashed_write": None, "first_judge": None, "known": set(), "hashed": set()})
    for pid, t, sc, names, known, sid in recs:
        js, p = smods[sid], procs[pid]
        if js and p["first_judge"] is None:
            p["first_judge"] = t
        if known:
            p["known"].add(f"{sc} by {sorted(js) or 'non-judge code'}")
        for n in names:
            f = files[n]
            f["hashed"], f["writes"] = hashed(n), f["writes"] + 1
            for j in js:
                f["judges"][j] += 1
            if f["hashed"]:
                p["hashed"].add(n)
                if p["last_hashed_write"] is None or t > p["last_hashed_write"]:
                    p["last_hashed_write"] = t
    writers = {pid for pid, p in procs.items() if p["last_hashed_write"]}
    root = execs[0] if execs else None
    sets = defaultdict(int)
    for pid in writers:
        sets[" ".join(sorted(procs[pid]["hashed"]))] += 1
    json.dump({
        "syscalls": len(recs), "stacks": len(stacks), "frames": len(addrs), "frames_resolved": sum(1 for a in addrs if srcs.get(a)),
        "replay_children": len(set(execs[1:])),
        "parent_hashed_writes": sorted(procs[root]["hashed"]) if root in procs else [],
        "hashed_sets_by_child_count": sets,
        "processes_writing_hashed": len(writers),
        "processes_running_judges": sum(1 for p in procs.values() if p["first_judge"]),
        "files": files,
        "known_toml_opens": sorted({k for pid, p in procs.items() for k in p["known"]}),
        "known_toml_opened_by_hashed_writers": sorted(pid for pid in writers if procs[pid]["known"]),
        "hashed_written_with_judge_frames": sorted(n for n, f in files.items() if f["hashed"] and f["judges"]),
        "judge_before_last_hashed_write": sorted(pid for pid in writers if procs[pid]["first_judge"] and procs[pid]["first_judge"] < procs[pid]["last_hashed_write"]),
    }, sys.stdout, indent=1, default=lambda o: sorted(o) if isinstance(o, set) else dict(o))
    print()


main()
