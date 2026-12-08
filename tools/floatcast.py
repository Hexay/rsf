"""Float->int `as` casts in ported code, from clippy `cast_possible_truncation` JSON (tools/floatcast.sh).

Rust's `as` saturates and maps NaN to 0; C# on x64 Mono does not (crates/rsf-cast, measured by
`mono-oracle convs`; rsf-unity re-exports it as `rsf_unity::cast`). In scope: crates/*/src minus the paths below. A site passes if its line or the
line above carries `as-ok: <why>` (e.g. the value is clamped or the code isn't a C# port).
usage: floatcast.py <repo> <clippy.json> [--list]   exit 1 if any site is unmarked.
"""
import json
import re
import sys
from pathlib import Path

# Not C# ports: data decoders, our own tools and client, bins, the stopped bridge MVP.
EXEMPT = ("/src/bin/", "crates/rsf-server/src/truth/", "crates/rsf-client/", "crates/rsf-host/", "crates/rsf-cast/")
CAST = re.compile(r"casting `(f32|f64)` to `([iu]\w+)`")


def sites(repo, clippy):
    seen = set()
    for line in open(clippy):
        d = json.loads(line)
        m = d.get("message") if d.get("reason") == "compiler-message" else None
        if not m or (m.get("code") or {}).get("code") != "clippy::cast_possible_truncation":
            continue
        g = CAST.match(m["message"])
        sp = next((s for s in m["spans"] if s["is_primary"]), None)
        if not g or not sp or not sp["file_name"].startswith("crates/") or any(e in sp["file_name"] for e in EXEMPT):
            continue
        key = (sp["file_name"], sp["line_start"], sp["column_start"])
        if key in seen:
            continue
        seen.add(key)
        lines = (repo / sp["file_name"]).read_text().splitlines()
        i = sp["line_start"] - 1
        if "as-ok:" in lines[i] or (i > 0 and "as-ok:" in lines[i - 1]):
            continue
        yield f"{sp['file_name']}:{sp['line_start']}:{sp['column_start']}: {g.group(1)} as {g.group(2)}: {lines[i].strip()}"


def main():
    repo, clippy = Path(sys.argv[1]), sys.argv[2]
    bad = sorted(sites(repo, clippy))
    if "--list" in sys.argv:
        print("\n".join(bad))
    print(f"floatcast: {len(bad)} unmarked float->int `as` (use rsf_cast, or mark `as-ok: <why>`)")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
