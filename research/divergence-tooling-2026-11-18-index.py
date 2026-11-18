#!/usr/bin/env python3
"""Index subagent transcripts: start, end, KiB, tool calls, agent name (from brief), file, brief head.
usage: divergence-tooling-2026-11-18-index.py <tasks_dir> [min_date YYYY-MM-DD]"""
import json, os, re, sys, glob

NAME = re.compile(r"\b((?:npc|vehicles|events|gatherfarm|plugins|diag|tooling|fix)[-\w]*?\d+[a-z]?)\b")


def scan(t):
    first = None; ts0 = ts1 = None; tools = 0
    with open(t) as f:
        for line in f:
            try:
                o = json.loads(line)
            except Exception:
                continue
            ts = o.get("timestamp")
            if ts:
                ts0 = ts0 or ts; ts1 = ts
            m = o.get("message") or {}
            if o.get("type") == "user" and first is None:
                c = m.get("content")
                first = c if isinstance(c, str) else " ".join(x.get("text", "") for x in c if isinstance(x, dict))
            if o.get("type") == "assistant":
                tools += sum(1 for x in m.get("content") or [] if isinstance(x, dict) and x.get("type") == "tool_use")
    return first or "", ts0, ts1, tools


def main():
    d = sys.argv[1]; mind = sys.argv[2] if len(sys.argv) > 2 else ""
    rows = []
    for p in glob.glob(os.path.join(d, "*.output")):
        t = os.path.realpath(p)
        if not os.path.islink(p) or not os.path.exists(t):
            continue
        first, ts0, ts1, tools = scan(t)
        if not ts0 or ts0[:10] < mind:
            continue
        m = NAME.search(first)
        rows.append((ts0[5:16], ts1[11:16], os.path.getsize(t) // 1024, tools, m.group(1) if m else "-",
                     os.path.basename(p)[:17], first[:80].replace("\n", " ")))
    for r in sorted(rows):
        print("%s-%s %6dK %4d %-14s %s | %s" % r)


main()
