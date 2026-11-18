#!/usr/bin/env python3
"""Read subagent transcripts (thinking is redacted, so the narrative is tool calls + results + final text).
usage: divergence-tooling-2026-11-18-texts.py final <chars> <name>=<path> ...        last long assistant text
       divergence-tooling-2026-11-18-texts.py cmds <regex> <chars> <name>=<path> ...  Bash commands matching
       divergence-tooling-2026-11-18-texts.py where <regex> <name>=<path> ...         hit count + first/last time
                                                                                     per agent (calls + results)
       divergence-tooling-2026-11-18-texts.py descs <from> <to> <name>=<path>        one line per call: time,
                                                                                     description or short input"""
import json, re, sys


def records(path):
    """yield (time, kind, text): kind = text | call | result"""
    for line in open(path):
        try:
            o = json.loads(line)
        except Exception:
            continue
        t = o.get("timestamp", "")[11:19]
        for x in (o.get("message") or {}).get("content") or []:
            if not isinstance(x, dict):
                continue
            if o.get("type") == "assistant" and x.get("type") == "text":
                yield t, "text", x["text"]
            elif o.get("type") == "assistant" and x.get("type") == "tool_use":
                inp = x.get("input") or {}
                d = inp.get("description") or inp.get("command") or inp.get("file_path") or inp.get("pattern") \
                    or json.dumps(inp)[:200]
                yield t, "call", "%s%s: %s" % (x["name"], "&" if inp.get("run_in_background") else "", d)
                if inp.get("command"):
                    yield t, "cmd", inp["command"]
            elif o.get("type") == "user" and x.get("type") == "tool_result":
                c = x.get("content")
                yield t, "result", c if isinstance(c, str) else " ".join(
                    y.get("text", "") for y in c or [] if isinstance(y, dict))


def pairs(args):
    for a in args:
        yield a.split("=", 1)


def main():
    mode = sys.argv[1]
    if mode == "final":
        n = int(sys.argv[2])
        for name, path in pairs(sys.argv[3:]):
            last = [s for _, k, s in records(path) if k == "text" and len(s) > 200]
            print("=== %s\n%s\n" % (name, (last[-1] if last else "")[:n]))
    elif mode == "cmds":
        rx = re.compile(sys.argv[2], re.I); n = int(sys.argv[3])
        for name, path in pairs(sys.argv[4:]):
            for t, k, s in records(path):
                m = k == "cmd" and rx.search(s)
                if m:
                    a = max(0, m.start() - n // 3)
                    print("%s %s| %s" % (name, t, s[a:a + n].replace("\n", " ")))
    elif mode == "where":
        rx = re.compile(sys.argv[2], re.I)
        for name, path in pairs(sys.argv[3:]):
            hits = [(t, k) for t, k, s in records(path) if k != "cmd" and rx.search(s)]
            if hits:
                print("%-16s %3d hits %s..%s" % (name, len(hits), hits[0][0], hits[-1][0]))
    elif mode == "descs":
        lo, hi = sys.argv[2], sys.argv[3]
        for name, path in pairs(sys.argv[4:]):
            for t, k, s in records(path):
                if lo <= t <= hi and k in ("call", "text"):
                    print("%s %s %s" % (t[:5], "T" if k == "text" else " ", s[:130].replace("\n", " ")))


main()
