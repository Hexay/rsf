"""Orchestrator (main session) overhead: where its turns go, busy fraction, notification queue delay,
human prompts, compactions and re-discovery after them.
usage: python3 -I orch-main.py <main.jsonl> <outdir> [since=2026-11-11]
"""
import collections, datetime as dt, json, os, re, statistics as st, sys

path, outdir = sys.argv[1], sys.argv[2]
since = sys.argv[3] if len(sys.argv) > 3 else "2026-11-11"
os.makedirs(outdir, exist_ok=True)


def T(s):
    return dt.datetime.fromisoformat(s.replace("Z", "+00:00")).timestamp()


def hour(t):
    return dt.datetime.fromtimestamp(t, dt.timezone.utc).strftime("%m-%d %H")


CATS = [
    ("merge", r"merge-wave|git (-C \S+ )?merge|merge-tree|merge-verify|wave-attrib|Regress-Accept|cherry-pick|rebase|git (-C \S+ )?push|regress-accept|ratchet|conflict"),
    ("mem/disk/infra", r"\bdf\b|systemctl|memory\.(max|high|stat|pressure|current)|MemoryHigh|MemoryMax|\bdu -|btrfs|cache/cargo|sccache|EDQUOT|\bfree -|etime|RustDedicated|oom"),
    ("cleanup/kill", r"\bpkill|\bkill\b|worktree (remove|prune)|rm -rf|TaskStop"),
    ("watch agents/jobs", r"tail --pid|tasks/\S+\.output|pgrep|ps -|ps aux|\btail\b|\bsleep\b|out/gate/|\.log\b"),
    ("git status/log", r"git (-C \S+ )?(log|status|branch|show|diff|fetch|rev-parse|worktree list|ls-remote)"),
    ("regress/gate/replay", r"regress|fixgate|task gate|locked\.sh|replay"),
    ("build/test", r"cargo|clippy"),
]


def bash_cat(cmd):
    for name, rx in CATS:
        if re.search(rx, cmd):
            return name
    return "other bash"


NUDGE = re.compile(r"status|still (running|working|there)|are you|progress|what('s| is) (the )?(state|left)|wrap|hand ?over|stop|token|ping|report back|where are", re.I)

steps = collections.defaultdict(float)      # category -> seconds of main-session wall
steps_n = collections.Counter()
by_day = collections.defaultdict(lambda: collections.defaultdict(float))
busy = collections.defaultdict(float)       # hour -> turn seconds
queue, qdelay = collections.deque(), collections.defaultdict(list)
human = []
compacts = []
agent_prompts = []
sendmsgs = collections.Counter()
taskstops = 0
pending = None   # (t, cat) of the last tool_use until its result
last_t, buf = None, 0.0  # generation time is charged to the tool call it produced
turns = []


def charge(cat, s):
    steps[cat] += s

calls_after = []  # (t, cat) for re-discovery windows


def deliver(tid, t):
    for i, q in enumerate(queue):
        if q[2] == tid:
            qdelay[q[1]].append(t - q[0]); del queue[i]; return

for line in open(path, errors="replace"):
    try:
        d = json.loads(line)
    except ValueError:
        continue
    ty = d.get("type")
    ts = d.get("timestamp")
    if not ts or ts[:10] < since:
        continue
    t = T(ts)
    if ty == "queue-operation":
        # delivery = 'remove' (absorbed mid-turn) or the user record carrying the same task id
        c = d.get("content") or ""
        tid = re.search(r"<task-id>(\w+)</task-id>", c)
        if tid and d.get("operation") == "enqueue":
            kind = "agent turn ended" if tid.group(1).startswith("a") and len(tid.group(1)) > 12 else "bg job"
            queue.append((t, kind, tid.group(1)))
        elif tid and d.get("operation") == "remove":
            deliver(tid.group(1), t)
        continue
    if ty == "system":
        if d.get("subtype") == "turn_duration":
            turns.append((t - int(d.get("durationMs", 0)) / 1000, t))
        elif d.get("subtype") == "compact_boundary":
            compacts.append((t, (d.get("compactMetadata") or {}).get("preTokens")))
        continue
    m = d.get("message") if isinstance(d.get("message"), dict) else {}
    content = m.get("content")
    if ty == "user":
        if pending:
            charge(pending[1], min(t - pending[0], 3600)); pending = None
        if buf:
            charge("text reply/plan", buf); buf = 0
        last_t = t
        o = d.get("origin") or {}
        raw = content if isinstance(content, str) else json.dumps(content)[:3000]
        for tid in re.findall(r"<task-id>(\w+)</task-id>", raw):
            deliver(tid, t)
        if o.get("kind") == "human" and isinstance(content, str) and not content.startswith("<"):
            human.append((t, content))
        elif o.get("kind") == "human" and isinstance(content, list):
            txt = " ".join(x.get("text", "") for x in content if x.get("type") == "text")
            if txt and not txt.startswith("<"):
                human.append((t, txt))
        continue
    if ty != "assistant":
        continue
    if pending:
        charge(pending[1], min(t - pending[0], 3600)); pending = None
    if last_t and t - last_t < 900:
        buf += t - last_t
    last_t = t
    if not isinstance(content, list):
        continue
    for x in content:
        if x.get("type") != "tool_use":
            continue
        name, inp = x["name"], x.get("input") or {}
        if name == "Bash":
            cat = bash_cat(inp.get("command", ""))
        elif name == "Agent":
            cat = "spawn agent (brief)"
            agent_prompts.append((t, len(inp.get("prompt", "")), inp.get("description", "")))
        elif name == "SendMessage":
            msg = str(inp.get("message", inp.get("content", "")))
            k = "nudge/status" if NUDGE.search(msg[:300]) else "instruct/merged-notice"
            cat = "message agent: " + k
            sendmsgs[k] += 1
        elif name == "TaskStop":
            cat = "cleanup/kill"; taskstops += 1
        elif name in ("Edit", "Write"):
            fp = inp.get("file_path", "")
            cat = "memory files" if "/memory/" in fp else "edit docs/briefs" if re.search(r"\.md$|/briefs?/", fp) else "edit code/tools"
        elif name in ("Read", "Grep", "Glob"):
            cat = "read/search"
        else:
            cat = "tool:" + name
        charge(cat, buf); buf = 0; steps_n[cat] += 1
        pending = (t, cat)
        calls_after.append((t, cat))

tot = sum(steps.values())
out = []
P = out.append
P(f"## Orchestrator tool-step wall since {since} (tool_use → next assistant message; {tot/3600:.0f} h total)")
P("| category | h | % | steps |")
P("|---|---|---|---|")
for k, v in sorted(steps.items(), key=lambda kv: -kv[1]):
    P(f"| {k} | {v/3600:.1f} | {100*v/tot:.0f} | {steps_n[k]} |")

merged_turns = []
for s, e in sorted(turns):
    if merged_turns and s <= merged_turns[-1][1]:
        merged_turns[-1][1] = max(merged_turns[-1][1], e)
    else:
        merged_turns.append([s, e])
for s0, t in merged_turns:
    while s0 < t:
        e = min(t, (s0 // 3600 + 1) * 3600)
        busy[hour(s0)] += e - s0
        s0 = e
lens = sorted(e - s for s, e in merged_turns)
P(f"\n## Orchestrator turns: {len(merged_turns)} (union), median {st.median(lens):.0f} s, p90 {lens[int(.9*len(lens))]:.0f} s, "
  f"longest {lens[-1]/3600:.1f} h; turns > 30 min: {sum(x > 1800 for x in lens)} = {sum(x for x in lens if x > 1800)/3600:.0f} h")
P("\n## Orchestrator busy (union of turn intervals) per day, h of 24")
days = collections.defaultdict(float)
for h, s in busy.items():
    days[h[:5]] += s
P(" ".join(f"{d}:{s/3600:.1f}" for d, s in sorted(days.items())))
full = sum(1 for s in busy.values() if s > 0.9 * 3600)
P(f"hours ≥90% busy: {full} of {len(busy)} active hours")

P("\n## Notification queue delay (enqueue → delivered to the orchestrator)")
P("| kind | n | median s | p75 s | p90 s | sum h |")
P("|---|---|---|---|---|---|")
for k, v in qdelay.items():
    v = sorted(v)
    P(f"| {k} | {len(v)} | {st.median(v):.0f} | {v[int(.75*len(v))]:.0f} | {v[int(.9*len(v))]:.0f} | {sum(v)/3600:.1f} |")

P(f"\n## Messages to agents: {dict(sendmsgs)}; TaskStop calls: {taskstops}; Agent spawns: {len(agent_prompts)}, "
  f"brief median {st.median([a[1] for a in agent_prompts]) if agent_prompts else 0:.0f} chars")

P(f"\n## Human prompts since {since}: {len(human)}")
hd = collections.Counter(dt.datetime.fromtimestamp(t, dt.timezone.utc).strftime("%m-%d") for t, _ in human)
P(" ".join(f"{d}:{n}" for d, n in sorted(hd.items())))
rx = re.compile(r"wait|idle|merg|slow|long|stuck|status|what('s| is) happening|why", re.I)
hits = [(t, c) for t, c in human if rx.search(c)]
P(f"prompts about waiting/merging/status: {len(hits)}")
with open(os.path.join(outdir, "orch-human.tsv"), "w") as f:
    for t, c in human:
        f.write(f"{hour(t)}\t{int(bool(rx.search(c)))}\t{c[:300].replace(chr(10), ' ')}\n")

P(f"\n## Compactions since {since}: {len(compacts)}")
# re-discovery: share of status/watch/git/read calls in the 20 min after a compaction vs overall
REDIS = {"watch agents/jobs", "git status/log", "read/search", "tool:ListAgents", "tool:TaskOutput", "tool:ReadNotifications"}
def share(window):
    c = [cat for t, cat in calls_after if any(ct <= t < ct + window for ct, _ in compacts)]
    return len(c), sum(cat in REDIS for cat in c)
n_after, r_after = share(1200)
n_all = len(calls_after); r_all = sum(cat in REDIS for _, cat in calls_after)
P(f"tool calls in the 20 min after a compaction: {n_after}, re-discovery (watch/git/read/list) {r_after} "
  f"({100*r_after/max(1,n_after):.0f}% vs {100*r_all/max(1,n_all):.0f}% overall)")
for ct, pre in compacts:
    P(f"- {hour(ct)} pre {pre}")

with open(os.path.join(outdir, "orch-busy-hourly.tsv"), "w") as f:
    for h in sorted(busy):
        f.write(f"{h}\t{busy[h]:.0f}\n")
print("\n".join(out))
