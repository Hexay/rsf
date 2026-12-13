#!/usr/bin/env python3
"""mutate.py for rsf-tmp: the same list format, but a mutant that never returns (a layout loop that
stops converging) is killed by a time limit, and each verdict is appended to a log as it lands, so an
interrupted run resumes.

usage: tmp_mutate.py <mutations.tsv> <log> [NAME=value ...]
"""
import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
LIMIT = 240


def verdict(env: dict) -> str:
    cmd = ["cargo", "test", "-q", "--manifest-path", str(ROOT / "Cargo.toml"), "-p", "rsf-tmp", "--test", "vectors"]
    build = subprocess.run(cmd + ["--no-run"], env=env, capture_output=True, text=True, errors="replace")
    if build.returncode != 0:
        return "no-build " + " | ".join(l[:90] for l in build.stderr.splitlines() if l.startswith(("error", "LINK")))[:200]
    try:
        return "killed" if subprocess.run(cmd, env=env, capture_output=True, timeout=LIMIT).returncode != 0 else "SURVIVED"
    except subprocess.TimeoutExpired:
        subprocess.run(["taskkill", "/F", "/T", "/IM", "vectors-*"], capture_output=True)
        return "killed (never returns)"


def main() -> int:
    tsv, log = Path(sys.argv[1]), Path(sys.argv[2])
    env = dict(os.environ, CARGO_BUILD_RUSTC_WRAPPER="sccache", CARGO_TARGET_DIR=str(ROOT / "target-tmp"))
    env.update(a.split("=", 1) for a in sys.argv[3:])
    done = {l.split("\t")[0] for l in log.read_text(encoding="utf-8").splitlines()} if log.exists() else set()
    for n, line in enumerate(tsv.read_text(encoding="utf-8").splitlines(), 1):
        if not line.strip() or line.startswith("#") or str(n) in done:
            continue
        _, file, old, new = line.split("\t")
        path = ROOT / file
        source = path.read_bytes()
        if source.count(old.encode()) != 1:
            print(f"line {n}: `{old}` occurs {source.count(old.encode())} times in {file}")
            return 2
        try:
            path.write_bytes(source.replace(old.encode(), new.encode()))
            result = verdict(env)
        finally:
            path.write_bytes(source)
        with log.open("a", encoding="utf-8") as o:
            o.write(f"{n}\t{result}\t{file}\t{old}\t{new}\n")
    results = [l.split("\t") for l in log.read_text(encoding="utf-8").splitlines()]
    survivors = [r for r in results if not r[1].startswith("killed")]
    print(f"mutations: {len(results)}, killed {len(results) - len(survivors)}, survived {len(survivors)}")
    for r in survivors:
        print(f"  {r[1]} {r[2]}: `{r[3]}` -> `{r[4]}`")
    return 1 if survivors else 0


if __name__ == "__main__":
    sys.exit(main())
