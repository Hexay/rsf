#!/usr/bin/env python3
"""Per-call timings of a coordinator session and all its subagents, classified by loop step.

    python3 research/iteration-speed-mine.py <session.jsonl> <out-dir>

Writes <out-dir>/calls.jsonl (one row per Bash/Agent call: agent, start, dur, bg, step, cmd, out tail)
and prints a per-step summary. Background calls are timed by their task-notification.
"""

import glob
import json
import os
import re
import statistics
import sys
from collections import defaultdict
from datetime import datetime

STEPS = [  # first match wins; order matters
    ("hunt", r"task botfarm\b|botfarm -- --run|botfarm(\.exe)? .*--run hunt"),
    ("triage", r"botfarm\S* (triage|report)\b"),
    ("vanilla-repro", r"botfarm\S* repro|repro:(up|run|down)|task repro"),
    ("regress", r"\bregress\b|task gate"),
    ("clippy", r"cargo clippy"),
    ("test", r"cargo (test|nextest)"),
    ("build", r"cargo (build|b|check|c)\b|task build"),
    ("replay", r"botfarm-replay\.sh|/replay(\.exe)?\b|task replay|\breplay \S*tap\.jsonl"),
    ("statediff", r"statediff"),
    ("merge", r"git\b.*\b(merge|rebase|cherry-pick)\b"),
    ("git", r"\bgit\b"),
    ("decomp-read", r"out/decomp|rsre|il2cpp"),
]


def ts(s):
    return datetime.fromisoformat(s.replace("Z", "+00:00")).timestamp() if s else None


def step_of(cmd):
    for name, rx in STEPS:
        if re.search(rx, cmd):
            return name
    return "other"


def text_of(content):
    if isinstance(content, str):
        return content
    if isinstance(content, list):
        return "\n".join(text_of(c.get("content", c.get("text", ""))) if isinstance(c, dict) else str(c) for c in content)
    return str(content)


def mine(path, agent, desc, out):
    uses, bg = {}, {}
    for line in open(path):
        try:
            o = json.loads(line)
        except json.JSONDecodeError:
            continue
        t = ts(o.get("timestamp"))
        msg = o.get("message") or {}
        content = msg.get("content")
        if o.get("type") == "assistant" and isinstance(content, list):
            for b in content:
                if isinstance(b, dict) and b.get("type") == "tool_use" and b.get("name") in ("Bash", "Agent"):
                    inp = b.get("input") or {}
                    is_bg = bool(inp.get("run_in_background")) or b["name"] == "Agent"
                    cmd = inp.get("command") or f"AGENT: {inp.get('description', '')}"
                    uses[b["id"]] = (t, cmd, is_bg, b["name"])
        elif o.get("type") == "user":
            raw = text_of(content)
            if "task-notification" in raw:
                m = re.search(r"<tool-use-id>([^<]+)</tool-use-id>", raw)
                if m and m.group(1) in uses:
                    t0, cmd, _, name = uses[m.group(1)]
                    st = re.search(r"<status>([^<]+)</status>", raw)
                    out.append(dict(agent=agent, desc=desc, start=t0, dur=t - t0, bg=True, tool=name,
                                    step="agent" if name == "Agent" else step_of(cmd), cmd=cmd[:600],
                                    status=st.group(1) if st else "", out=raw[-400:]))
            if isinstance(content, list):
                for b in content:
                    if isinstance(b, dict) and b.get("type") == "tool_result" and b.get("tool_use_id") in uses:
                        t0, cmd, is_bg, name = uses[b["tool_use_id"]]
                        if is_bg or t is None or t0 is None:
                            continue
                        out.append(dict(agent=agent, desc=desc, start=t0, dur=t - t0, bg=False, tool=name,
                                        step=step_of(cmd), cmd=cmd[:600], status="",
                                        out=text_of(b.get("content"))[-400:]))


def main():
    session, outdir = sys.argv[1], sys.argv[2]
    rows = []
    mine(session, "main", "coordinator", rows)
    subdir = session[:-6] + "/subagents"
    for p in sorted(glob.glob(f"{subdir}/agent-*.jsonl")):
        meta_p = p[:-6] + ".meta.json"
        desc = json.load(open(meta_p)).get("description", "") if os.path.exists(meta_p) else ""
        mine(p, os.path.basename(p)[6:-6], desc, rows)
    os.makedirs(outdir, exist_ok=True)
    with open(f"{outdir}/calls.jsonl", "w") as fh:
        for r in rows:
            fh.write(json.dumps(r) + "\n")
    agg = defaultdict(list)
    for r in rows:
        if r["tool"] == "Bash":
            agg[r["step"]].append(r["dur"])
    print(f"{len(rows)} calls, {len({r['agent'] for r in rows})} transcripts")
    print(f"{'step':14} {'n':>5} {'total h':>8} {'median s':>9} {'p90 s':>8} {'max s':>8}")
    for k, v in sorted(agg.items(), key=lambda kv: -sum(kv[1])):
        v.sort()
        print(f"{k:14} {len(v):5} {sum(v)/3600:8.2f} {statistics.median(v):9.1f} {v[int(.9*(len(v)-1))]:8.1f} {v[-1]:8.0f}")


if __name__ == "__main__":
    main()
