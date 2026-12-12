#!/usr/bin/env python3
"""Shrinks a differing tmporacle scenario: drops text tokens and properties one at a time while the
port still differs from the DLL, then prints the smallest scenario and its difference.

usage: tmp_reduce.py <scenarios.jsonl> <src>
"""
import json
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
WORK = ROOT / "out/uioracle/tmp"
TOKEN = re.compile(r"<[^<>]*>|\\.|\s|[^\s<\\]{1,3}")


def candidates(scenario: dict) -> list[dict]:
    pre = scenario["pre"]
    out = []

    def add(change):
        c = json.loads(json.dumps(scenario))
        change(c["pre"])
        c["src"] = f"red:{len(out)}"
        c.pop("post", None)
        out.append(c)

    tokens = TOKEN.findall(pre["text"])
    for size in (8, 3, 1):
        for i in range(0, len(tokens), size):
            add(lambda p, i=i, size=size: p.__setitem__("text", "".join(tokens[:i] + tokens[i + size:])))
    for key in list(pre["f"]):
        if key != "m_fontSize":
            add(lambda p, key=key: p["f"].pop(key))
    for key in ("settings", "pivot", "pref"):
        if key in pre:
            add(lambda p, key=key: p.pop(key))
    return out


def differing(scenarios: list[dict]) -> dict[str, str]:
    s, v = WORK / "reduce-s.jsonl", WORK / "reduce-v.jsonl"
    s.write_text("\n".join(json.dumps(c) for c in scenarios) + "\n", encoding="utf-8")
    subprocess.run(["dotnet", str(ROOT / "tools/uioracle/tmp/bin/Release/net9.0/tmporacle.dll"), "run", str(s), "--out", str(v)], capture_output=True, check=True)
    env = dict(os.environ, RSF_TMP_VECTORS=str(v), CARGO_BUILD_RUSTC_WRAPPER="sccache", CARGO_TARGET_DIR=str(ROOT / "target-tmp"), RSF_TMP_SHOW="100000")
    cmd = ["cargo", "test", "-q", "--manifest-path", str(ROOT / "Cargo.toml"), "-p", "rsf-tmp", "--test", "vectors", "--", "--nocapture"]
    run = subprocess.run(cmd, env=env, capture_output=True, text=True, errors="replace")
    return dict(l.strip().split(": ", 1) for l in run.stderr.splitlines() if l.startswith("  red:"))


def main() -> int:
    file, src = sys.argv[1:3]
    scenario = next(s for s in map(json.loads, Path(file).read_text(encoding="utf-8").splitlines()) if s["src"] == src)
    message = "?"
    while True:
        tries = candidates(scenario)
        fails = differing(tries)
        if not fails:
            break
        best = min((t for t in tries if t["src"] in fails), key=lambda t: (len(t["pre"]["text"]), len(t["pre"]["f"])))
        message = fails[best["src"]]
        scenario = best
        print(f"  {len(scenario['pre']['text'])} chars, {len(scenario['pre']['f'])} properties: {message[:110]}", file=sys.stderr)
    scenario["src"] = "reduced:" + src
    print(json.dumps(scenario["pre"], ensure_ascii=True))
    print(message)
    return 0


if __name__ == "__main__":
    sys.exit(main())
