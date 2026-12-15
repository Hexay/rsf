"""Memory-gated admission for tools/locked.sh's heavy, vanilla, gate, synth and light grants (docs/net/LOCKS.md § Memory admission).

usage: mem-admit.py admit --out <main out/> --class <heavy|vanilla|gate|synth|light> --rank <ticket name> --locker <locked.sh pid> --tree <checkout> -- <cmd…>
  run by the `flock` child that just won a slot. Exit 0: admitted, its reservation recorded. 75: no room now, hand the
  slot back and ask again. 79: it can never fit, or waited MEM_MAX_S: fail. The reason goes to <out>/.mem/wait.<locker>.
usage: mem-admit.py status --out <main out/>      who holds what, and the room left

Room = limit - margin - used - reserves. limit: the user slice's memory.high; used: its anon + shmem (page cache gives
way, these don't). A holder reserves its peak minus what its process tree has resident already.
Env (tests): MEM_CGROUP (dir with memory.stat and memory.high), MEM_MARGIN_G, MEM_PEAK_HEAVY_G, MEM_STUCK_S, MEM_MAX_S,
MEM_LIGHT_RANK_S, MEM_RANK_S, MEM_STALE_S, MEM_STALL_S.
"""
import fcntl, glob, json, os, re, sys, time

G = 2**30
# GiB, research/speed/build-memory.md § Budget and § Admission: the largest peak measured per job
HEAVY = float(os.environ.get("MEM_PEAK_HEAVY_G", 16))
VANILLA = 4.0
SYNTH = 2.5
LIGHT = 1.5
REPLAY = 1.9
MARGIN = float(os.environ.get("MEM_MARGIN_G", 4))
STUCK_S = float(os.environ.get("MEM_STUCK_S", 600))
MAX_S = float(os.environ.get("MEM_MAX_S", 5400))
# a better-ranked waiter holds others back at once when it is a gate (class 0), else after this long
RANK_S = float(os.environ.get("MEM_RANK_S", 300))
# ... but none for longer than this: what it waits for may itself wait on us (a build dir lock)
RANK_MAX_S = 900
LIGHT_RANK_S = float(os.environ.get("MEM_LIGHT_RANK_S", 900))
# a waiter asks every second: one silent for this long holds nobody back until it asks again
STALE_S = float(os.environ.get("MEM_STALE_S", 30))
STALL_S = float(os.environ.get("MEM_STALL_S", 60))
LOCKS = {"heavy": (".heavy*.lock",), "vanilla": (".vanilla*.lock",), "gate": ("regress/.gate.lock", "regress/.gate-small.lock"),
         "synth": (".synth.lock",), "light": (".light*.lock",)}


def peak(cls, cmd):
    """Reserve in bytes for a job of `cls` running `cmd`."""
    words = " ".join(cmd).split()

    def opt(name, default):
        v = next((words[i + 1] for i, w in enumerate(words[:-1]) if w == name), None) or \
            next((w.split("=", 1)[1] for w in words if w.startswith(name + "=")), None)
        return int(v) if v and v.isdigit() else default

    if cls in ("heavy", "synth", "light"):
        return {"heavy": HEAVY, "synth": SYNTH, "light": LIGHT}[cls] * G
    if cls == "vanilla" or "--vanillas" in " ".join(words):
        return VANILLA * max(1, opt("--vanillas", 1)) * G
    j = opt("-j", 7)
    cap = next((w.split("=", 1)[1] for w in words if w.startswith("LOCK_GATE_JMAX=")), "")
    j = min(j, int(cap)) if cap.isdigit() else j
    if "run" in words and any(w.endswith("regress") for w in words):
        names, skip = 0, False
        for w in words[words.index("run") + 1:]:
            if skip:
                skip = False
            elif w in ("-j", "--accept", "--keep", "--timeout", "--quick", "--canary"):
                skip = True
            elif not w.startswith("-"):
                names += 1
        j = min(j, names) if names else j
    return REPLAY * j * G


def procs():
    """pid → (ppid, start time)."""
    out = {}
    for p in os.listdir("/proc"):
        if p.isdigit():
            try:
                f = open(f"/proc/{p}/stat").read()
                f = f[f.rindex(")") + 2:].split()
                out[int(p)] = (int(f[1]), int(f[19]))
            except (OSError, ValueError):
                pass
    return out


def resident(pid):
    try:
        s = open(f"/proc/{pid}/status").read()
        return 1024 * sum(int(x) for x in re.findall(r"^Rss(?:Anon|Shmem):\s+(\d+)", s, re.M))
    except OSError:
        return 0


def cmdline(pid):
    try:
        return open(f"/proc/{pid}/cmdline", "rb").read().decode(errors="replace").rstrip("\0").split("\0")
    except OSError:
        return []


def held(out):
    """flock pid → class, for every gated lock held now."""
    ino = {}
    for cls, pats in LOCKS.items():
        for p in pats:
            for f in glob.glob(f"{glob.escape(out)}/{p}"):
                try:
                    ino[os.stat(f).st_ino] = (cls, os.path.realpath(f))
                except OSError:
                    pass
    got = {}
    for line in open("/proc/locks"):
        w = line.split()
        if w[1] == "->" or int(w[5].split(":")[2]) not in ino:
            continue
        cls, path = ino[int(w[5].split(":")[2])]
        try:
            fds = [os.readlink(f"/proc/{w[4]}/fd/{fd}") for fd in os.listdir(f"/proc/{w[4]}/fd")]
        except OSError:
            continue
        if path in fds:
            got[int(w[4])] = cls
    return got


def queued(out):
    """Pids of the locked.sh calls waiting in any lock's queue (a ticket goes when its slot is won)."""
    return {int(f.rsplit(".", 1)[1]) for f in glob.glob(f"{glob.escape(out)}/.locks.queue/*/*.*") if f.rsplit(".", 1)[1].isdigit()}


def memory():
    cg = os.environ.get("MEM_CGROUP") or f"/sys/fs/cgroup/user.slice/user-{os.getuid()}.slice"
    try:
        stat = dict(l.split() for l in open(f"{cg}/memory.stat"))
        high = open(f"{cg}/memory.high").read().strip()
    except OSError:
        return None
    total = 1024 * int(re.search(r"MemTotal:\s+(\d+)", open("/proc/meminfo").read())[1])
    return (total * 0.85 if high == "max" else int(high)), int(stat["anon"]) + int(stat["shmem"])


class State:
    def __init__(self, out, me=None):
        self.dir = f"{out}/.mem"
        os.makedirs(self.dir, exist_ok=True)
        self.ps = procs()
        self.kids = {}
        for p, (pp, _) in self.ps.items():
            self.kids.setdefault(pp, []).append(p)
        self.waits = self.records("wait")
        self.holders = []
        records = self.records("hold")
        for pid, cls in held(out).items():
            cmd = cmdline(pid)
            rec = records.get(pid)
            # a slot parked by hand (`flock … tail -f /dev/null`) runs nothing
            if pid == me or cmd[-3:] == ["tail", "-f", "/dev/null"]:
                continue
            # still deciding: it holds a slot but has no reservation, and gives the slot up if refused
            if rec is None and any(c.endswith("mem-admit.py") for c in cmd):
                continue
            tree = self.tree(pid)
            # an older locked.sh, or a bare flock, reserved nothing: its command line says what it runs
            want = rec["peak"] if rec else peak(cls, cmd)
            now = sum(resident(p) for p in tree)
            self.holders.append({"pid": pid, "cls": cls, "tree": tree, "now": now, "left": max(0, want - now),
                                 "old": rec is None, "cmd": " ".join(cmd[-12:] if rec is None else rec["cmd"])[:80]})

    def tree(self, pid):
        out, todo = set(), [pid]
        while todo:
            p = todo.pop()
            if p not in out:
                out.add(p)
                todo += self.kids.get(p, [])
        return out

    def records(self, kind):
        """`<kind>.<pid>` files of live pids; a dead or reused pid's is dropped."""
        out = {}
        for f in glob.glob(f"{self.dir}/{kind}.*"):
            pid = f.rsplit(".", 1)[1]
            try:
                # its mtime is the last ask: rewritten each time, by older copies too
                r = {**json.load(open(f)), "at": os.stat(f).st_mtime}
            except (OSError, ValueError):
                r = {}
            if pid.isdigit() and r.get("start") == self.ps.get(int(pid), (0, None))[1] and "start" in r:
                out[int(pid)] = r
            elif pid.isdigit():
                try:
                    os.unlink(f)
                except OSError:
                    pass
        return out

    def write(self, kind, pid, rec):
        tmp = f"{self.dir}/.tmp.{os.getpid()}"
        with open(tmp, "w") as f:
            json.dump({"start": self.ps[pid][1], **rec}, f)
        os.replace(tmp, f"{self.dir}/{kind}.{pid}")


def g(b):
    return f"{b / G:.1f}"


def who(hs):
    return ", ".join(f"{h['cls']} pid {h['pid']} {g(h['now'])}+{g(h['left'])}" + (" (older locked.sh)" if h["old"] else "") for h in hs) or "none"


def note(out, what, cls, locker, tree, text):
    """One line in out/.locks.log and on stderr."""
    try:
        with open(f"{out}/.locks.log", "a") as f:
            f.write(f"mem {what} {cls} {int(time.time())} locker={locker} {tree} {text}\n")
    except OSError:
        pass
    print(f"locked.sh: {cls} memory {what}: {text}", file=sys.stderr)


def admit(out, cls, rank, locker, tree, cmd):
    mem = memory()
    if mem is None:
        return 0
    limit, used = mem
    top = limit - MARGIN * G
    me = os.getppid()
    flock = int(open(f"/proc/{me}/stat").read().rsplit(")", 1)[1].split()[1])
    want = peak(cls, cmd)
    s = State(out, flock)
    up, p = set(), me
    while p in s.ps and p > 1:
        up.add(p)
        p = s.ps[p][0]
    prev = s.waits.get(locker, {})
    now = time.time()
    since = prev.get("since", now)
    rec = {"since": since, "rank": rank, "cls": cls, "want": want, "free_since": None}

    # a holder we run inside waits for us: its use counts, the rest of its peak doesn't
    inside = [h for h in s.holders if h["pid"] in up]
    others = [h for h in s.holders if h["pid"] not in up]
    # holders that all queue for a lock themselves (any: a build slot's holder may sit behind us for heavy) can't finish
    # before one of them gets in: their reserves don't count either
    running = [h for h in others if not h["tree"] & queued(out)]
    reserve = sum(h["left"] for h in (others if running else []))
    code, why = 0, ""
    if want > top:
        code, why = 79, f"never fits: needs {g(want)} GiB, {g(limit)} - {g(MARGIN * G)} margin allowed"
    elif used + reserve + want > top:
        why = f"needs {g(want)} GiB; {g(used)} used + {g(reserve)} reserved of {g(top)}; holders: {who(others)}"
        code = 75
        if not running:
            rec["free_since"] = prev.get("free_since") or now
            if now - rec["free_since"] > STUCK_S:
                code, why = 79, f"no job left to wait for, {int(now - rec['free_since'])} s: {why}"
    elif not inside and now - since < RANK_MAX_S:
        mine = (rank.split(".")[0] == "0", -since)
        for pid, w in heads({**s.waits, locker: {**rec, "at": now}}, now).items():
            first = w["rank"].split(".")[0] == "0"
            # a light job (~5 s) gives way only to a wait so long that light jobs may be what feeds it
            if cls == "light" and now - w["since"] <= LIGHT_RANK_S:
                continue
            if pid != locker and (first or now - w["since"] > RANK_S) and (first, -w["since"]) > mine:
                code, why = 75, f"behind {w['cls']} pid {pid}, waiting {int(now - w['since'])} s for {g(w['want'])} GiB"
                break
    if code == 75 and now - since > MAX_S:
        code, why = 79, f"waited {int(now - since)} s: {why}"
    if code == 0:
        s.write("hold", flock, {"peak": want, "cls": cls, "cmd": cmd[:12], "at": now})
        if prev:
            os.unlink(f"{s.dir}/wait.{locker}")
            note(out, "got", cls, locker, tree, f"after {int(now - since)} s")
    elif code == 79:
        note(out, "fail", cls, locker, tree, why)
    else:
        told = prev.get("told", 0)
        if now - told >= float(os.environ.get("LOCK_REPORT_S", 300)):
            note(out, "wait", cls, locker, tree, f"{int(now - since)} s: {why}")
            told = now
        s.waits[locker] = {**rec, "why": why, "told": told, "tree": tree}
        s.write("wait", locker, s.waits[locker])
        watchdog(s, out, top - used - sum(h["left"] for h in s.holders), now)
    if code == 0 and cls != "light" and os.path.exists(f"{s.dir}/stall"):
        os.unlink(f"{s.dir}/stall")
    return code


def heads(waits, now):
    """The waiter whose turn it is in each class: only the best ticket of a lock's queue asks, so one that was refused and
    then outranked, or that is paused, must not hold back the rest (LOCKS.md § Memory admission)."""
    out = {}
    for pid, w in waits.items():
        if now - w["at"] <= STALE_S and (w["cls"] not in out or w["rank"] < out[w["cls"]][1]["rank"]):
            out[w["cls"]] = (pid, w)
    return dict(out.values())


def watchdog(s, out, room, now):
    """One `mem stuck` line per LOCK_REPORT_S while `room` covers the longest waiter and nothing has been admitted for STALL_S."""
    path = f"{s.dir}/stall"
    pid, w = max(s.waits.items(), key=lambda x: (x[1]["rank"].split(".")[0] == "0", -x[1]["since"]))
    try:
        st = json.load(open(path))
    except (OSError, ValueError):
        st = {}
    if w["want"] > room:
        if st:
            os.unlink(path)
        return
    # nobody looked for a while: the room may have come and gone
    if now - st.get("seen", 0) > STALE_S:
        st = {"since": now}
    st["seen"] = now
    if now - st["since"] >= STALL_S and now - st.get("told", 0) >= float(os.environ.get("LOCK_REPORT_S", 300)):
        st["told"] = now
        blocked = "; ".join(f"{x['cls']} pid {p}: {x['why']}" for p, x in s.waits.items() if p != pid)
        note(out, "stuck", w["cls"], pid, w.get("tree", "?"), f"{int(now - st['since'])} s: room {g(room)} GiB covers its {g(w['want'])} GiB, "
             f"nothing admitted; it last asked {int(now - w.get('at', now))} s ago: {w['why']}; {blocked}")
    with open(path, "w") as f:
        json.dump(st, f)


def main():
    a = sys.argv[1:]
    cmd = []
    if "--" in a:
        i = a.index("--")
        a, cmd = a[:i], a[i + 1:]
    opt = dict(zip(a[1::2], a[2::2]))
    if not a or a[0] not in ("admit", "status") or "--out" not in opt:
        sys.exit(__doc__)
    out = opt["--out"]
    os.makedirs(f"{out}/.mem", exist_ok=True)
    with open(f"{out}/.mem/.lock", "w") as l:
        fcntl.flock(l, fcntl.LOCK_EX)
        if a[0] == "admit":
            return admit(out, opt["--class"], opt["--rank"], int(opt["--locker"]), opt.get("--tree", "?"), cmd)
        mem = memory()
        if mem is None:
            print("no memory cgroup here: nothing is gated")
            return 0
        s = State(out)
        left = sum(h["left"] for h in s.holders)
        print(f"{g(mem[1])} used + {g(left)} reserved of {g(mem[0])} - {g(MARGIN * G)} margin GiB: room {g(mem[0] - MARGIN * G - mem[1] - left)}")
        for h in s.holders:
            print(f"  holds {h['cls']} pid {h['pid']}: {g(h['now'])} now, {g(h['left'])} to its peak{' (older locked.sh)' if h['old'] else ''}: {h['cmd']}")
        for p, w in s.waits.items():
            print(f"  waits {w['cls']} pid {p} {int(time.time() - w['since'])} s: {w['why']}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
