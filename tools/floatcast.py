"""Float->int `as` casts in ported code, from clippy `cast_possible_truncation` warnings as cargo renders them
(tools/floatcast.sh; rendered text, not JSON: a buildbox build sets its own --message-format).

Rust's `as` saturates and maps NaN to 0; C# on x64 Mono does not (crates/rsf-cast, measured by
`mono-oracle convs`; rsf-unity re-exports it as `rsf_unity::cast`). In scope: crates/*/src minus the paths below. A site passes if its line or the
line above carries `as-ok: <why>` (e.g. the value is clamped or the code isn't a C# port).
usage: floatcast.py <repo> <clippy stderr> [--list]   exit 1 if any site is unmarked.
"""
import re
import sys
from pathlib import Path

# Not C# ports: data decoders, our own tools and client, bins, the stopped bridge MVP.
EXEMPT = ("/src/bin/", "crates/rsf-server/src/truth/", "crates/rsf-client/", "crates/rsf-host/", "crates/rsf-cast/")
CAST = re.compile(r"^warning: casting `(f32|f64)` to `([iu]\w+)`")
AT = re.compile(r"^\s*--> (\S+?):(\d+):(\d+)")
ANSI = re.compile(r"\x1b\[[0-9;]*m")


def sites(repo, clippy):
    seen = set()
    g = None
    for line in open(clippy, errors="replace"):
        line = ANSI.sub("", line)
        if m := CAST.match(line):
            g = m
            continue
        at = AT.match(line) if g else None
        if not at:
            continue
        ty, g = g, None
        f, ln, col = at.group(1), int(at.group(2)), at.group(3)
        if not f.startswith("crates/") or any(e in f for e in EXEMPT) or (f, ln, col) in seen:
            continue
        seen.add((f, ln, col))
        lines = (repo / f).read_text().splitlines()
        i = ln - 1
        if "as-ok:" in lines[i] or (i > 0 and "as-ok:" in lines[i - 1]):
            continue
        yield f"{f}:{ln}:{col}: {ty.group(1)} as {ty.group(2)}: {lines[i].strip()}"


def main():
    repo, clippy = Path(sys.argv[1]), sys.argv[2]
    bad = sorted(sites(repo, clippy))
    if "--list" in sys.argv:
        print("\n".join(bad))
    print(f"floatcast: {len(bad)} unmarked float->int `as` (use rsf_cast, or mark `as-ok: <why>`)")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
