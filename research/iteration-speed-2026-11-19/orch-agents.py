"""Fleet state over time from subagent transcripts: generating / tool work / fg poll / idle on a bg job
(by job class) / parked for the coordinator. Also branch pushes (ready times) and coordinator-message kinds.
usage: python3 -I orch-agents.py <subagents-dir> <outdir> [since=2026-11-11]
Writes <outdir>/fleet-hourly.tsv, fleet-agents.tsv, pushes.tsv; prints a summary.
"""
import collections, datetime as dt, glob, json, os, re, sys

sub, outdir = sys.argv[1], sys.argv[2]
since = sys.argv[3] if len(sys.argv) > 3 else "2026-11-11"
os.makedirs(outdir, exist_ok=True)
PARK_CAP = 4 * 3600  # a coordinator gap longer than this = agent dormant, not alive


def T(s):
    return dt.datetime.fromisoformat(s.replace("Z", "+00:00")).timestamp()


BGID = {}  # bg task id -> launching command (filled per transcript)


def jobclass(cmd):
    m = re.search(r"tasks/(\w+)\.output", cmd)
    if m and POLL.search(cmd) and m.group(1) in BGID:
        return jobclass(BGID[m.group(1)])
    for name, rx in (
        ("other agents (fifo/coordination)", r"\.fifo|SendMessage"),
        ("merge", r"merge-wave|git (-C \S+ )?merge "),
        ("gate (fixgate/task gate)", r"gate"),
        ("regress", r"regress"),
        ("cargo build/test/clippy", r"build|cargo|clippy|test"),
        ("plugins verify/load", r"plugins"),
        ("gate (fixgate/task gate)", r"fixgate|task gate|locked\.sh gate \S+ regress run --update"),
        ("regress", r"regress (run|bisect)|regress-bisect|replay-at"),
        ("cargo build/test/clippy", r"cargo|clippy"),
        ("vanilla/botfarm/repro", r"botfarm|repro|locked\.sh vanilla|capture|RustDedicated|truth"),
        ("world/scenario/vectors", r"world\.sh|trace\.sh|scenario|vectors|soak|verify\.sh"),
        ("replay (single)", r"replay"),
    ):
        if re.search(rx, cmd):
            return name
    return "other"


POLL = re.compile(r"tail --pid|tail -f|\bsleep\b|until |while .*sleep|wait \$|timeout \d+ tail")
hourly = collections.defaultdict(lambda: collections.defaultdict(float))
totals = collections.defaultdict(float)
agents_rows, pushes, coord_kinds = [], [], collections.Counter()
coord_wait = collections.defaultdict(list)


def add(state, t0, t1):
    if t1 <= t0:
        return
    totals[state] += t1 - t0
    while t0 < t1:
        e = min(t1, (t0 // 3600 + 1) * 3600)
        hourly[dt.datetime.fromtimestamp(t0, dt.timezone.utc).strftime("%m-%d %H")][state] += e - t0
        t0 = e


for f in sorted(glob.glob(os.path.join(sub, "agent-*.jsonl"))):
    meta = {}
    try:
        meta = json.load(open(f[:-6] + ".meta.json"))
    except (OSError, ValueError):
        pass
    tools, recs = {}, []
    for line in open(f, errors="replace"):
        try:
            d = json.loads(line)
        except ValueError:
            continue
        ts = d.get("timestamp")
        if not ts or d.get("type") not in ("user", "assistant"):
            continue
        t = T(ts)
        m = d["message"] if isinstance(d.get("message"), dict) else {}
        c = m.get("content")
        if d["type"] == "assistant":
            uses = []
            for x in c if isinstance(c, list) else []:
                if x.get("type") == "tool_use":
                    inp = x.get("input") or {}
                    cmd = inp.get("command", "") if x["name"] == "Bash" else x["name"]
                    tools[x["id"]] = (cmd, bool(inp.get("run_in_background")), x["name"])
                    uses.append(x["id"])
                    if x["name"] == "Bash":
                        for b in re.findall(r"push[^|;&]*?origin\s+(?:HEAD:)?(?:\+)?([\w./-]+)", cmd):
                            pushes.append((b.split(":")[-1], t, meta.get("description", "")))
            recs.append((t, "A", uses))
        else:
            o = d.get("origin") or {}
            if o.get("kind") == "task-notification":
                tid = re.search(r"<tool-use-id>(\S+?)</tool-use-id>", c if isinstance(c, str) else json.dumps(c))
                recs.append((t, "N", tid.group(1) if tid else None))
            elif o.get("kind") == "coordinator":
                txt = c if isinstance(c, str) else json.dumps(c)
                recs.append((t, "C", txt[:400]))
            else:
                res = [x.get("tool_use_id") for x in c if isinstance(x, dict) and x.get("type") == "tool_result"] if isinstance(c, list) else []
                for x in c if isinstance(c, list) else []:
                    if isinstance(x, dict) and x.get("type") == "tool_result":
                        bid = re.search(r"Command running in background with ID: (\w+)", str(x.get("content"))[:200])
                        if bid:
                            BGID[bid.group(1)] = tools.get(x.get("tool_use_id"), ("",))[0]
                recs.append((t, "R" if res else "U", res))
    if not recs:
        continue
    recs.sort(key=lambda r: r[0])
    if dt.datetime.fromtimestamp(recs[-1][0], dt.timezone.utc).strftime("%Y-%m-%d") < since:
        continue
    open_fg = {}
    alive = 0.0
    for (t0, k0, p0), (t1, k1, p1) in zip(recs, recs[1:]):
        if k0 == "A":
            for u in p0:
                cmd, bg, name = tools.get(u, ("", False, ""))
                if not bg and name not in ("Agent",):
                    open_fg[u] = (t0, cmd, name)
        if k0 == "R":
            for u in p0:
                open_fg.pop(u, None)
        gap = t1 - t0
        if open_fg:
            cmd = next(iter(open_fg.values()))[1]
            st = ("fg poll/wait: " + jobclass(cmd)) if POLL.search(cmd) else "tool work (fg)"
        elif k1 in ("A",):
            st = "generating"
        elif k1 == "R":
            st = "tool work (fg)"
        elif k1 == "N":
            cmd = tools.get(p1, ("", True, ""))[0]
            st = "idle on bg: " + jobclass(cmd)
        elif k1 == "C":
            if gap > PARK_CAP:
                st = None
            else:
                st = "parked for coordinator"
                coord_wait["all"].append(gap)
        else:
            st = "other/user"
        if st:
            add(st, t0, t1)
            alive += gap
        if k1 == "C":
            txt = p1.lower()
            kind = ("merged/landed notice" if re.search(r"merged|landed|on master|ratchet", txt) else
                    "nudge/status" if re.search(r"status|still|are you|progress|wrap|hand ?over|token", txt) else
                    "new work/instruction")
            coord_kinds[kind] += 1
            if st:
                coord_wait[kind].append(gap)
    agents_rows.append((os.path.basename(f)[6:-6], meta.get("description", ""), recs[0][0], recs[-1][0], alive))

with open(os.path.join(outdir, "fleet-hourly.tsv"), "w") as fh:
    states = sorted(totals)
    fh.write("hour\t" + "\t".join(states) + "\n")
    for h in sorted(hourly):
        fh.write(h + "\t" + "\t".join(f"{hourly[h][s]/3600:.2f}" for s in states) + "\n")
with open(os.path.join(outdir, "fleet-agents.tsv"), "w") as fh:
    for r in agents_rows:
        fh.write("\t".join(map(str, r)) + "\n")
with open(os.path.join(outdir, "pushes.tsv"), "w") as fh:
    for b, t, desc in pushes:
        fh.write(f"{b}\t{t:.0f}\t{desc}\n")

tot = sum(totals.values())
print(f"agents: {len(agents_rows)}, alive agent-h {tot/3600:.0f}")
print("| state | agent-h | % |")
print("|---|---|---|")
for s, v in sorted(totals.items(), key=lambda kv: -kv[1]):
    print(f"| {s} | {v/3600:.1f} | {100*v/tot:.1f} |")
print("\ncoordinator messages:", dict(coord_kinds))
for k, v in coord_wait.items():
    v = sorted(v)
    print(f"- parked before '{k}': n={len(v)} median {v[len(v)//2]/60:.0f} min p90 {v[int(.9*len(v))]/60:.0f} sum {sum(v)/3600:.1f} h")
