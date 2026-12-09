#!/usr/bin/env python3
"""Flags `.clamp(` in ported crates: Rust's clamp panics on min > max or a NaN bound, vanilla's
Mathf.Clamp never throws (rsf_cast::MonoClamp). Literal bounds are exempt (provably min <= max);
any other site needs `.mono_clamp(` or `clamp-ok: <why>` on the line or the line above.
usage: tools/clampcheck.py [--list]   (from the repo root; exit 1 on unmarked sites)"""
import pathlib
import re
import sys

EXEMPT = ("/src/bin/", "crates/rsf-server/src/truth/", "crates/rsf-client/", "crates/rsf-host/", "crates/rsf-cast/", "crates/rsf-game/")
NUM = r"\s*-?[0-9][0-9_.]*(?:e-?[0-9]+)?(?:f32|f64|u8|u16|u32|u64|usize|i8|i16|i32|i64|isize)?\s*"
LITERAL = re.compile(r"\.clamp\(" + NUM + "," + NUM + r"\)")
CALL = re.compile(r"\.clamp\(")


def two_arg_calls(code):
    """`.clamp(` calls with two top-level args (a one-arg `clamp` is a crate's own method)."""
    n = 0
    for m in CALL.finditer(code):
        depth, commas = 1, 0
        for ch in code[m.end():]:
            if ch in "([{":
                depth += 1
            elif ch in ")]}":
                depth -= 1
                if depth == 0:
                    break
            elif ch == "," and depth == 1:
                commas += 1
        n += commas == 1
    return n


def sites():
    for p in sorted(pathlib.Path("crates").glob("*/src/**/*.rs")):
        s = str(p)
        if any(e in s for e in EXEMPT):
            continue
        lines = p.read_text().splitlines()
        for i, line in enumerate(lines):
            code = line.split("//", 1)[0]
            n = two_arg_calls(code) - len(LITERAL.findall(code))
            if n <= 0:
                continue
            if "clamp-ok:" in line or (i > 0 and "clamp-ok:" in lines[i - 1]):
                continue
            yield f"{s}:{i + 1}: {line.strip()}"


def main():
    found = list(sites())
    if "--list" in sys.argv:
        print("\n".join(found))
    print(f"clampcheck: {len(found)} unmarked .clamp( with non-literal bounds")
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
