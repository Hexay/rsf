#!/usr/bin/env python3
"""Per-agent tool-call breakdown: category counts, foreground wall time per category, background launches,
RSF_* env switches, and inline python snippets (dumped for clustering).
usage: divergence-tooling-2026-11-18-calls.py <out_dir> <name>=<transcript.jsonl> ..."""
import json, os, re, sys
from collections import Counter, defaultdict
from datetime import datetime

CATS = [
    ("gate/merge", r"task gate|merge-wave|locked\.sh"),
    ("regress", r"\bregress\b|task regress"),
    ("replay", r"\breplay\b|ah-replay|capdiff"),
    ("vanilla", r"repro|botfarm|truth-run|vectors-run|probe-run|task truth|scenario|RustDedicated|world-check|worldcheck"),
    ("vectors", r"task vectors|rsf-vectors"),
    ("build", r"cargo (build|check|clippy|test|nextest)|task (test|lint)"),
    ("decomp", r"rsre|il2cpp|out/decomp|ilspy"),
    ("py-oneoff", r"python3? (-c|-I -c|- <<|<<)|python3? \S*(scratch|/tmp/)"),
    ("py-tool", r"python3? \S+\.py"),
    ("git", r"^\s*git\b"),
    ("inspect", r"\b(grep|rg|sed|awk|cat|head|tail|jq|wc|ls|find|diff|zstd|xxd)\b"),
]


def cat_of(cmd):
    for name, rx in CATS:
        if re.search(rx, cmd):
            return name
    return "other"


def ts(s):
    return datetime.fromisoformat(s.replace("Z", "+00:00"))


def analyse(name, path, pydump):
    uses = {}
    counts = Counter(); secs = defaultdict(float); bg = Counter(); envs = Counter(); tooln = Counter()
    for line in open(path):
        try:
            o = json.loads(line)
        except Exception:
            continue
        m = o.get("message") or {}
        if o.get("type") == "assistant":
            for x in m.get("content") or []:
                if not isinstance(x, dict) or x.get("type") != "tool_use":
                    continue
                inp = x.get("input") or {}
                tooln[x["name"]] += 1
                if x["name"] == "Bash":
                    cmd = inp.get("command", "")
                    c = cat_of(cmd)
                    counts[c] += 1
                    if inp.get("run_in_background"):
                        bg[c] += 1
                    for e in set(re.findall(r"\b(RSF_[A-Z0-9_]+)=", cmd)):
                        envs[e] += 1
                    if c == "py-oneoff":
                        pydump.write("### %s %s\n%s\n" % (name, o.get("timestamp", ""), cmd[:1500]))
                    uses[x["id"]] = (c, o.get("timestamp"))
                else:
                    uses[x["id"]] = (x["name"], o.get("timestamp"))
        elif o.get("type") == "user" and isinstance(m.get("content"), list):
            for x in m["content"]:
                if isinstance(x, dict) and x.get("type") == "tool_result" and x.get("tool_use_id") in uses:
                    c, t0 = uses[x["tool_use_id"]]
                    if t0 and o.get("timestamp"):
                        secs[c] += (ts(o["timestamp"]) - ts(t0)).total_seconds()
    return counts, secs, bg, envs, tooln


def main():
    out = sys.argv[1]
    os.makedirs(out, exist_ok=True)
    with open(os.path.join(out, "py-oneoffs.txt"), "w") as pydump:
        tot = Counter(); tots = defaultdict(float); totenv = Counter()
        for arg in sys.argv[2:]:
            name, path = arg.split("=", 1)
            counts, secs, bg, envs, tooln = analyse(name, path, pydump)
            tot.update(counts); totenv.update(envs)
            for k, v in secs.items():
                tots[k] += v
            top = " ".join("%s=%d/%dm%s" % (k, v, secs[k] / 60, "(bg%d)" % bg[k] if bg[k] else "")
                           for k, v in counts.most_common(8))
            print("%-16s %s | Read=%d Edit=%d Grep=%d" % (name, top, tooln["Read"], tooln["Edit"], tooln["Grep"]))
        print("TOTAL", " ".join("%s=%d/%dm" % (k, v, tots[k] / 60) for k, v in tot.most_common()))
        print("ENV", " ".join("%s=%d" % kv for kv in totenv.most_common(25)))


main()
