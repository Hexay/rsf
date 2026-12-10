"""Keeps only <Type.Method>'s own steps in an RSF_STEP_OUT file (tools/stepdiff.sh, ours from vectors-traced).

A `RSF_TRACE_LOCALS='*'` build logs every traced callee too; stepdiff pairs steps by variable name, so those
would pair wrongly. A step is kept when its file is <file> and its line lies in the fn's body: from the item
after the `/// port: <Type.Method>` line to its closing brace.
usage: step-filter.py <ours.jsonl> <repo-relative file> <Type.Method>   (rewrites <ours.jsonl>; exit 1: fn not found)
"""
import json
import re
import sys
from pathlib import Path


def span(path, f):
    lines = Path(path).read_text().splitlines()
    port = re.compile(r"^\s*/// port: " + re.escape(f) + r"([( ,]|$)")
    start = next((i for i, l in enumerate(lines) if port.match(l)), None)
    if start is None:
        return None
    depth, opened = 0, False
    for i in range(start + 1, len(lines)):
        code = re.sub(r'"(\\.|[^"\\])*"' + r"|'(\\.|[^'\\])'", '""', lines[i].split("//", 1)[0])
        for ch in code:
            if ch == "{":
                depth, opened = depth + 1, True
            elif ch == "}":
                depth -= 1
        if opened and depth == 0:
            return start + 1, i + 1
    return None


def main():
    out, file, f = sys.argv[1:4]
    s = span(file, f)
    if s is None:
        print(f"step-filter: no body for '/// port: {f}' in {file}", file=sys.stderr)
        return 1
    rows = []
    for line in Path(out).read_text().splitlines():
        r = json.loads(line)
        r["steps"] = [st for st in r["steps"] if st["file"] == file and s[0] <= st["line"] <= s[1]]
        rows.append(json.dumps(r))
    Path(out).write_text("".join(x + "\n" for x in rows))
    return 0


if __name__ == "__main__":
    sys.exit(main())
