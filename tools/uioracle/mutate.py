#!/usr/bin/env python3
"""Mutation check of a UI port: applies each textual mutation alone, replays vectors, restores the file.

usage: mutate.py <mutations.tsv> [--test <name filter>] [--show] [NAME=value ...]
  A TSV line: crate, source file (repo-relative), old text, new text. `old` must occur exactly once;
  `\n` in either is a line break, a missing new text deletes.
  NAME=value pairs go to the test's environment (RSF_UI_VECTORS=<soak file> and the like).
  --show prints the scenarios each mutation fails (a soak's killers are what a ratchet should gain).
A mutation is killed when the vector test fails or hangs. Survivors are printed; exit 1 if any.
"""
import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
HANG_SECONDS = 240


def killed(crate: str, test: str, env: dict, show: bool) -> bool:
    cmd = ["cargo", "test", "-q", "--manifest-path", str(ROOT / "Cargo.toml"), "-p", crate, "--test", "vectors", "--", "--nocapture"]
    if test:
        cmd.append(test)
    run = subprocess.Popen(cmd, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, errors="replace")
    try:
        _, stderr = run.communicate(timeout=HANG_SECONDS)
    except subprocess.TimeoutExpired:
        # A mutation that never terminates is killed; the test binary is cargo's child, so the whole tree goes.
        if os.name == "nt":
            subprocess.run(["taskkill", "/T", "/F", "/PID", str(run.pid)], capture_output=True)
        else:
            run.kill()
        run.communicate()
        return True
    if show:
        print("\n".join(l[:120] for l in stderr.splitlines() if l.startswith("  gen")))
    return run.returncode != 0


def main() -> int:
    args = sys.argv[1:]
    test = args.pop(args.index("--test") + 1) if "--test" in args else ""
    show = "--show" in args
    args = [a for a in args if a not in ("--test", "--show")]
    env = dict(os.environ, CARGO_BUILD_RUSTC_WRAPPER="sccache")
    env.update(a.split("=", 1) for a in args[1:])
    survivors, total = [], 0
    for n, line in enumerate(Path(args[0]).read_text(encoding="utf-8").splitlines(), 1):
        if not line.strip() or line.startswith("#"):
            continue
        crate, file, old, new = [f.replace("\\n", "\n") for f in (line.split("\t") + [""])[:4]]
        path = ROOT / file
        source = path.read_bytes()
        # An autocrlf checkout has CRLF sources; the lists are written with `\n`.
        if b"\r\n" in source:
            old, new = old.replace("\n", "\r\n"), new.replace("\n", "\r\n")
        if source.count(old.encode()) != 1:
            print(f"line {n}: `{old}` occurs {source.count(old.encode())} times in {file}")
            return 2
        total += 1
        try:
            path.write_bytes(source.replace(old.encode(), new.encode()))
            if show:
                print(f"# line {n}: `{old}` -> `{new}`", flush=True)
            if not killed(crate, test, env, show):
                survivors.append(f"  {file}: `{old}` -> `{new}`".replace("\n", "\\n"))
        finally:
            path.write_bytes(source)
    print(f"mutations: {total}, killed {total - len(survivors)}, survived {len(survivors)}")
    print("\n".join(survivors))
    return 1 if survivors else 0


if __name__ == "__main__":
    sys.exit(main())
