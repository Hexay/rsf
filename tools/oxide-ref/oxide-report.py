#!/usr/bin/env python3
"""Groups an Oxide log's plugin errors the way our soak does (kind, plugin, site, error, first frame).

Port of oxide_entries() in crates/rsf-plugins/src/bin/plugin-load/soak/report.rs (the canonical rules);
keep the two in step. Extra for the reference: non-slow [Warning] lines (kind "warning", listed, not
counted as errors) and Unity-side plugin exceptions from the server log (kind "unity").
usage: oxide-report.py <oxide/logs dir> <server.log> <out dir> [plugins.txt]  -> <out>/report.md + report.json
"""
import json
import re
import sys
from collections import Counter
from pathlib import Path

HEADER = re.compile(r"^(\d\d):(\d\d) \[([^\]]+)\] (.*)$")


def normalize(s):
    return re.sub(r"\d+", "N", s)[:200]


def frame(stack):
    for line in stack:
        f = line.strip()
        if not f.startswith("at "):
            continue
        m = f[3:].split("(", 1)[0]
        if not m.startswith(("System.", "Oxide.Core.", "Rsf.Standin.NotImpl")):
            return m.strip()
    return ""


def key(kind, plugin, site, error, fr):
    if " v" in plugin:
        plugin = plugin.rsplit(" v", 1)[0]
    return (kind, plugin, site, normalize(error.rstrip(")")), fr)


def error_key(msg, stack):
    fr = frame(stack)
    if msg.startswith("Failed to call hook '"):
        rest = msg[len("Failed to call hook '"):]
        if "' on plugin '" in rest:
            hook, rest = rest.split("' on plugin '", 1)
            if "' (" in rest:
                plugin, ex = rest.split("' (", 1)
                return key("hook", plugin, hook, ex, fr)
        return None
    if msg.startswith("Failed to run a "):
        rest = msg[len("Failed to run a "):]
        if " timer" in rest:
            delay, rest = rest.split(" timer", 1)
            plugin, ex = ("?", rest)
            if rest.startswith(" in '") and "' (" in rest:
                plugin, ex = rest[len(" in '"):].split("' (", 1)
            return key("timer", plugin, delay, ex, fr)
        return None
    if msg.startswith("Failed to run command '"):
        rest = msg[len("Failed to run command '"):]
        if "' on plugin '" in rest:
            cmd, rest = rest.split("' on plugin '", 1)
            if "'. (" in rest:
                plugin, ex = rest.split("'. (", 1)
                return key("command", plugin, cmd, ex, fr)
        return None
    if msg.startswith("[") and "] " in msg:
        plugin, text = msg[1:].split("] ", 1)
        return key("error", plugin, "", text, fr)
    return key("error", "", "", msg, fr)


def warning_key(msg):
    if msg.startswith("Calling '"):
        if "took average" in msg or "' on '" not in msg:
            return None
        hook, rest = msg[len("Calling '"):].split("' on '", 1)
        plugin = rest.split("' took", 1)[0]
        return key("slow", plugin, hook, "", "")
    if msg.startswith("[") and "] " in msg:
        plugin, text = msg[1:].split("] ", 1)
        return key("warning", plugin, "", text, "")
    return key("warning", "", "", msg, "")


def oxide_entries(text):
    lines = text.splitlines()
    out, i = [], 0
    while i < len(lines):
        m = HEADER.match(lines[i])
        i += 1
        if not m:
            continue
        stack = []
        while i < len(lines) and not HEADER.match(lines[i]):
            stack.append(lines[i])
            i += 1
        level, msg = m.group(3), m.group(4)
        k = error_key(msg, stack) if level == "Error" else warning_key(msg) if level == "Warning" else None
        if k:
            out.append(k)
    return out


def unity_entries(text, plugins, oxide_msgs):
    """Unity-log lines outside Oxide's own log: exceptions with a plugin frame below them, and
    `[Plugin] text` lines (Debug.Log* from plugins, e.g. PlayerDLCAPI/ImageLibrary notices) that
    Oxide's log does not also hold (Oxide echoes its own lines into the Unity log)."""
    lines = text.splitlines()
    out = []
    for i, line in enumerate(lines):
        m = re.match(r"^\[([^\]]+)\] (.*)$", line)
        if m and m.group(1) in plugins and line not in oxide_msgs:
            out.append(key("unity", m.group(1), "", m.group(2).strip(), ""))
            continue
        if "Failed to call hook" in line or "Failed to run " in line:
            continue  # Oxide's own error, echoed; counted from its log
        if not re.search(r"(Exception|Error)\b.*:", line) or line.startswith(("(Filename", "  at ")):
            continue
        stack = lines[i + 1:i + 12]
        fr = next((s.strip()[3:].split("(", 1)[0].strip() for s in stack
                   if s.strip().startswith("at Oxide.Plugins.")), "")
        if fr:
            out.append(key("unity", fr.split(".")[2] if fr.count(".") >= 2 else "", "", line.strip(), fr))
    return out


def main():
    logs, server_log, out = Path(sys.argv[1]), Path(sys.argv[2]), Path(sys.argv[3])
    plugins = set(Path(sys.argv[4]).read_text().split()) if len(sys.argv) > 4 else set()
    keys, oxide_msgs = [], set()
    for f in sorted(logs.glob("oxide_*")):
        text = f.read_text(errors="replace")
        keys += oxide_entries(text)
        oxide_msgs |= {m.group(4) for m in map(HEADER.match, text.splitlines()) if m}
    if server_log.is_file():
        keys += unity_entries(server_log.read_text(errors="replace"), plugins, oxide_msgs)
    counts = Counter(keys)
    groups = sorted(counts.items(), key=lambda kv: (-kv[1], kv[0]))
    totals = Counter()
    for (kind, *_), n in groups:
        totals[kind] += n
    errors = sum(n for k, n in totals.items() if k not in ("slow", "warning"))
    fields = ("kind", "plugin", "site", "error", "frame")
    out.mkdir(parents=True, exist_ok=True)
    (out / "report.json").write_text(json.dumps(
        {"totals": totals, "groups": [dict(zip(fields, k), count=n) for k, n in groups]}, indent=1))
    md = [f"# Oxide reference: plugin errors\n\n{errors} errors in "
          f"{sum(1 for k, _ in groups if k[0] not in ('slow', 'warning'))} groups; totals: "
          + ", ".join(f"{k} {n}" for k, n in sorted(totals.items())) + "\n",
          "| n | kind | plugin | site | error | frame |", "|---|---|---|---|---|---|"]
    for (kind, plugin, site, error, fr), n in groups:
        cell = lambda s: s.replace("|", "\\|")
        md.append(f"| {n} | {kind} | {cell(plugin)} | {cell(site)} | {cell(error)} | {cell(fr)} |")
    (out / "report.md").write_text("\n".join(md) + "\n")
    print(f"{errors} errors; " + ", ".join(f"{k} {n}" for k, n in sorted(totals.items())))


if __name__ == "__main__":
    main()
