"""Float->int `as` casts in ported code, from clippy `cast_possible_truncation` warnings as cargo renders them
(rendered text, not JSON: a buildbox build sets its own --message-format). Prepush's main clippy run force-warns
the lint (tools/fixgate.sh), so this reads that run's log; tools/floatcast.sh runs a clippy of its own.

Rust's `as` saturates and maps NaN to 0; C# on x64 Mono does not (crates/rsf-cast, measured by
`mono-oracle convs`; rsf-unity re-exports it as `rsf_unity::cast`). In scope: library code in crates/*/src minus the
paths below. Test code ports no C# formulas, and the folded clippy run is --all-targets, so a crate's tests/, benches/
and examples/, `#[cfg(test)]` items and the `mod x;` files they declare (`#[path]` honoured) are out of scope. A site passes if its line or
the line above carries `as-ok: <why>` (e.g. the value is clamped or the code isn't a C# port).
usage: floatcast.py <repo> <clippy stderr> [--list]   exit 1 if any site is unmarked.
"""
import os
import re
import sys
from pathlib import Path

# Not C# ports: data decoders, our own tools and client, bins, the stopped bridge MVP.
EXEMPT = ("/src/bin/", "crates/rsf-server/src/truth/", "crates/rsf-client/","crates/rsf-cast/")
TEST_DIR = re.compile(r"^crates/[^/]+/(tests|benches|examples)/")
CAST = re.compile(r"^warning: casting `(f32|f64)` to `([iu]\w+)`")
AT = re.compile(r"^\s*--> (\S+?):(\d+):(\d+)")
ANSI = re.compile(r"\x1b\[[0-9;]*m")
CFG_TEST = re.compile(r"#\[cfg\((all\()?test\b")
MOD_DECL = re.compile(r"\s*(pub(\([^)]*\))?\s+)?mod\s+(\w+)\s*;")
PATH_ATTR = re.compile(r'#\[path\s*=\s*"([^"]+)"\s*\]')


def skip_code(s, i):
    """The index just past a comment, string or char literal starting at s[i], or i if none starts there."""
    if s.startswith("//", i):
        j = s.find("\n", i)
        return len(s) if j < 0 else j
    if s.startswith("/*", i):
        depth, j = 1, i + 2
        while j < len(s) and depth:
            if s.startswith("/*", j):
                depth, j = depth + 1, j + 2
            elif s.startswith("*/", j):
                depth, j = depth - 1, j + 2
            else:
                j += 1
        return j
    if m := re.match(r"b?r(#*)\"", s[i:i + 260]):
        end = s.find('"' + m.group(1), i + m.end())
        return len(s) if end < 0 else end + 1 + len(m.group(1))
    if s[i] == '"' or s.startswith('b"', i):
        j = i + (2 if s[i] == "b" else 1)
        while j < len(s) and s[j] != '"':
            j += 2 if s[j] == "\\" else 1
        return j + 1
    # a char literal ('x', '\n', '\u{7f}'); a lifetime ('a) has no closing quote right after
    if m := re.match(r"'(\\(u\{[0-9a-fA-F]+\}|x[0-9a-fA-F]{2}|.)|[^\\'])'", s[i:i + 12]):
        return i + m.end()
    return i


def test_spans(src):
    """(first, last) 1-based line spans of `#[cfg(test)]` items, and (name, #[path] or None) of the `mod x;` they declare."""
    spans, mods = [], []
    for m in CFG_TEST.finditer(src):
        # only an attribute opening its line (not one a comment or string mentions)
        if src[src.rfind("\n", 0, m.start()) + 1:m.start()].strip():
            continue
        i, nest = src.find("]", m.end()) + 1, 0
        while i < len(src):
            j = skip_code(src, i)
            if j != i:
                i = j
            elif src[i] in "([":
                nest, i = nest + 1, i + 1
            elif src[i] in ")]":
                nest, i = nest - 1, i + 1
            elif src[i] == ";" and nest == 0:
                if d := MOD_DECL.search(src[m.start():i + 1]):
                    a = PATH_ATTR.search(src[m.start():i + 1])
                    mods.append((d.group(3), a and a.group(1)))
                break
            elif src[i] == "{" and nest == 0:
                depth, k = 0, i
                while k < len(src):
                    j = skip_code(src, k)
                    if j != k:
                        k = j
                        continue
                    depth += {"{": 1, "}": -1}.get(src[k], 0)
                    k += 1
                    if depth == 0:
                        break
                spans.append((src.count("\n", 0, m.start()) + 1, src.count("\n", 0, k) + 1))
                break
            else:
                i += 1
    return spans, mods


class Scope:
    """Which crates/ sites are library code (cached per file)."""

    def __init__(self, repo):
        self.repo, self.spans, self.test_files = repo, {}, set()

    def lines(self, f):
        if f not in self.spans:
            src = (self.repo / f).read_text(errors="replace")
            spans, mods = test_spans(src)
            p = Path(f)
            base = p.parent if p.name in ("mod.rs", "lib.rs", "main.rs") else p.parent / p.stem
            for n, path in mods:
                # a #[path] is relative to the declaring file's directory (sphere_quick.rs's tests, 2026-12-11)
                if path:
                    self.test_files.add(os.path.normpath(str(p.parent / path)))
                else:
                    self.test_files.update({str(base / f"{n}.rs"), str(base / n / "mod.rs")})
            self.spans[f] = (spans, src.splitlines())
        return self.spans[f]

    def test_file(self, f, depth=0):
        """f is a test crate dir's, or a module file some `#[cfg(test)] mod x;` (or a test file) declares."""
        if TEST_DIR.match(f) or f in self.test_files:
            return True
        p = Path(f)
        # a #[path] declarer can be any file of the dir the path is relative to, not just the parent module
        for sib in sorted((self.repo / p.parent).glob("*.rs")):
            if str(p.parent / sib.name) != f:
                self.lines(str(p.parent / sib.name))
        if f in self.test_files:
            return True
        if depth > 8 or p.name in ("lib.rs", "main.rs") or p.parent.name == "src" and p.name == "mod.rs":
            return False
        d = p.parent.parent if p.name == "mod.rs" else p.parent
        for decl in (d.parent / f"{d.name}.rs", d / "mod.rs", d / "lib.rs", d / "main.rs"):
            if str(decl) != f and (self.repo / decl).is_file():
                self.lines(str(decl))
                if f in self.test_files or self.test_file(str(decl), depth + 1):
                    return True
        return False

    def is_test(self, f, ln):
        return self.test_file(f) or any(a <= ln <= b for a, b in self.lines(f)[0])


def sites(repo, clippy):
    seen = set()
    scope = Scope(repo)
    hits = []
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
        hits.append((f, ln, col, ty))
    for f, ln, col, ty in hits:
        if scope.is_test(f, ln):
            continue
        lines = scope.lines(f)[1]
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
