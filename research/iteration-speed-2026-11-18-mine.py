#!/usr/bin/env python3
"""Agent wall time by loop category, from subagent transcripts (streams; safe on GB-size files).

    [ROWS=rows.jsonl] python3 research/iteration-speed-2026-11-18-mine.py <session-dir> <since> [until]   (local ISO times)

<session-dir> = ~/.claude/projects/<proj>/<session-uuid> (its subagents/agent-*.jsonl are read).
Per category: foreground/background call durations (median, p95, total), and "idle" = time an agent
sat with its turn ended until a task-notification woke it (attributed to the notifying job's
category). Also counts "waiting for the build/gate/…" phrases and concurrent cargo builds.
"""
import glob
import json
import os
import re
import statistics as st
import sys
from collections import defaultdict
from datetime import datetime, timezone

CATS = [  # first match wins
    ("merge-wave", r"merge-wave\.sh|merge-verify\.sh"),
    ("poll", r"tail (-n \S+ )?-[fF]\b|tail --pid|\buntil\b|\bsleep\b"),
    ("plugins", r"plugins\d+\S*/(verify|bins|build|test)\.sh|plugins:build|modscan"),
    ("fixgate", r"fixgate\.sh|/gate\.sh"),
    ("regress", r"\bregress (run|pin|keep)|regress-keep|regress-bisect|replay-gate\.sh"),
    ("multi-commit", r"commits\.sh|runbin\.sh|bins\.sh"),
    ("vanilla", r"botfarm\S* repro|repro:(up|run|down)|truth-run\.sh|vanilla-lib|RustDedicated|botfarm-replay\.sh|tap-run\.sh|"
                r"ahtap|locked\.sh vanilla|capture\.sh|SERVER_DIR=|map-scan"),
    ("world-check", r"npc-world\.sh|world\.sh|[:\s-]world\b|rsf\.scenario|\bscenario\b|statediff|trace\.sh|heli\.sh|FRAMES=|run2?\.sh"),
    ("soak", r"\bsoak\b"),
    ("clippy", r"cargo clippy"),
    ("test", r"cargo (test|nextest)"),
    ("build", r"cargo (build|b|check|c|run)\b|task build"),
    ("replay", r"/replay\b|task replay|\breplay \S+tap\.jsonl|botfarm"),
    ("wait", r"\bwait\b|flock"),
    ("git", r"\bgit\b"),
]
WAIT_RX = re.compile(r"\b(wait(ing)?|blocked|queued?)\b[^.\n]{0,40}\b(build|cargo|gate|lock|regress|merge|compile)", re.I)


def cat(cmd):
    for name, rx in CATS:
        if re.search(rx, cmd):
            return name
    return "other"


def ts(s):
    return datetime.fromisoformat(s.replace("Z", "+00:00")).timestamp() if s else None


def text_of(c):
    if isinstance(c, str):
        return c
    if isinstance(c, list):
        return "\n".join(text_of(x.get("content", x.get("text", ""))) if isinstance(x, dict) else str(x) for x in c)
    return ""


def mine(path, since, rows, waits, agent):
    uses = {}
    last_asst = None  # (t, ended_turn)
    for line in open(path, errors="replace"):
        if '"timestamp"' not in line:
            continue
        try:
            o = json.loads(line)
        except json.JSONDecodeError:
            continue
        t = ts(o.get("timestamp"))
        if t is None or t < since:
            continue
        msg = o.get("message") or {}
        content = msg.get("content")
        if o.get("type") == "assistant" and isinstance(content, list):
            tool = False
            for b in content:
                if not isinstance(b, dict):
                    continue
                if b.get("type") == "tool_use":
                    tool = True
                    inp = b.get("input") or {}
                    name = b.get("name")
                    cmd = inp.get("command") or (f"AGENT {inp.get('description','')}" if name == "Agent" else name or "")
                    bg = bool(inp.get("run_in_background")) or name == "Agent"
                    uses[b["id"]] = (t, cmd, bg, name)
                elif b.get("type") == "text" and WAIT_RX.search(b.get("text", "")):
                    waits[agent] += 1
            last_asst = (t, not tool)
        elif o.get("type") == "user":
            raw = text_of(content) if not isinstance(content, str) else content
            if "<task-notification>" in raw:
                m = re.search(r"<tool-use-id>([^<]+)</tool-use-id>", raw)
                u = uses.get(m.group(1)) if m else None
                c = ("agent" if u and u[3] == "Agent" else cat(u[1])) if u else "unknown-bg"
                if u:
                    rows.append(dict(agent=agent, start=u[0], dur=t - u[0], bg=True, tool=u[3], cat=c, cmd=u[1][:300]))
                if last_asst and last_asst[1]:
                    rows.append(dict(agent=agent, start=last_asst[0], dur=t - last_asst[0], bg=False, tool="idle", cat=c, cmd=""))
            if isinstance(content, list):
                for b in content:
                    if isinstance(b, dict) and b.get("type") == "tool_result" and b.get("tool_use_id") in uses:
                        t0, cmd, bg, name = uses[b["tool_use_id"]]
                        if not bg:
                            rows.append(dict(agent=agent, start=t0, dur=t - t0, bg=False, tool=name,
                                             cat=cat(cmd) if name == "Bash" else name, cmd=cmd[:300]))


def pct(v, p):
    v = sorted(v)
    return v[min(len(v) - 1, int(p * (len(v) - 1) + 0.5))]


def overlap_max(iv):
    ev = sorted([(a, 1) for a, b in iv] + [(b, -1) for a, b in iv])
    cur = best = 0
    hist = defaultdict(float)
    prev = None
    for t, d in ev:
        if prev is not None:
            hist[cur] += t - prev
        cur += d
        best = max(best, cur)
        prev = t
    return best, hist


def main():
    sdir, since_s = sys.argv[1], sys.argv[2]
    loc = lambda s: datetime.fromisoformat(s).astimezone(timezone.utc).timestamp()
    since = loc(since_s)
    until = loc(sys.argv[3]) if len(sys.argv) > 3 else 1e20
    rows, waits = [], defaultdict(int)
    for p in sorted(glob.glob(f"{sdir}/subagents/agent-*.jsonl")):
        if os.path.getmtime(p) < since:
            continue
        mine(p, since, rows, waits, os.path.basename(p)[6:-6])
    rows = [r for r in rows if r["start"] < until and r["dur"] < 4 * 3600]  # drop interrupted calls
    if os.environ.get("ROWS"):
        with open(os.environ["ROWS"], "w") as fh:
            for r in rows:
                fh.write(json.dumps(r) + "\n")
    agents = {r["agent"] for r in rows}
    span = defaultdict(lambda: [1e20, 0])
    for r in rows:
        s = span[r["agent"]]
        s[0], s[1] = min(s[0], r["start"]), max(s[1], r["start"] + r["dur"])
    total = sum(b - a for a, b in span.values())
    print(f"{len(agents)} agents, {total/3600:.1f} agent-hours since {since_s}")
    agg = defaultdict(list)
    for r in rows:
        kind = "idle" if r["tool"] == "idle" else ("bg" if r["bg"] else "fg")
        agg[(kind, r["cat"])].append(r["dur"])
    print(f"{'kind':4} {'category':12} {'n':>5} {'total h':>8} {'%agent':>7} {'med s':>7} {'p95 s':>7} {'max s':>7}")
    for (kind, c), v in sorted(agg.items(), key=lambda kv: -sum(kv[1])):
        if sum(v) < 600:
            continue
        print(f"{kind:4} {c:12} {len(v):5} {sum(v)/3600:8.2f} {100*sum(v)/total:6.1f}% {st.median(v):7.0f} {pct(v,.95):7.0f} {max(v):7.0f}")
    builds = [(r["start"], r["start"] + r["dur"]) for r in rows if r["cat"] in ("build", "test", "clippy", "fixgate") and r["tool"] == "Bash" and r["dur"] > 20]
    best, hist = overlap_max(builds)
    busy = sum(v for k, v in hist.items() if k > 0)
    print(f"cargo-ish calls >20 s: {len(builds)}; max concurrent {best}; time with >=2 running: "
          f"{sum(v for k, v in hist.items() if k >= 2)/max(busy,1)*100:.0f}% of {busy/3600:.1f} h busy")
    print(f"'waiting for build/gate/lock/…' phrases: {sum(waits.values())} in {len(waits)} agents")


if __name__ == "__main__":
    main()
