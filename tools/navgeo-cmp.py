"""Compare two tile-build geometry dumps (BackgroundTileBuilder.DumpTileGeometry v3): vanilla's
(tap RSF_TAP_NAVGEO) vs ours (RSF_NAVGEO_DUMP). Prints header differences, then the triangles only
one side has, grouped into connected runs (one run ~ one source collider), each with its count and
world AABB. docs/server/AI.md § Tile builds.

usage: navgeo-cmp.py vanilla.geo ours.geo [--ulp N]"""
import struct
import sys
from collections import Counter


def read(path):
    b = open(path, "rb").read()
    o = 0

    def i32():
        nonlocal o
        o += 4
        return struct.unpack_from("<i", b, o - 4)[0]

    assert i32() == 1380402511 and i32() == 3, path
    n = i32()
    params = b[o:o + n]
    o += n
    tx, ty = i32(), i32()
    bounds = struct.unpack_from("<6f", b, o)
    o += 24
    nv = i32()
    verts = struct.unpack_from("<%df" % (nv * 3), b, o)
    o += nv * 12
    nt = i32()
    tris = struct.unpack_from("<%di" % nt, b, o)
    o += nt * 4
    i32()
    na = i32()
    areas = b[o:o + na]
    return dict(params=params, tile=(tx, ty), bounds=bounds, verts=verts, tris=tris, areas=areas)


def tri_keys(g, q):
    v, t = g["verts"], g["tris"]
    out = []
    for k in range(0, len(t), 3):
        pts = tuple(sorted(tuple(round(v[t[k + j] * 3 + c] / q) for c in range(3)) for j in range(3)))
        out.append((pts, k // 3))
    return out


def runs(idx, g):
    """Consecutive triangle indices as runs (sources append contiguously)."""
    idx = sorted(idx)
    res, start = [], None
    for a, b in zip([None] + idx, idx):
        if a is None or b != a + 1:
            if start is not None:
                res.append((start, a))
            start = b
    if start is not None:
        res.append((start, idx[-1]))
    v, t = g["verts"], g["tris"]
    for s, e in res:
        ps = [[v[t[k * 3 + j] * 3 + c] for c in range(3)] for k in range(s, e + 1) for j in range(3)]
        lo = [round(min(p[c] for p in ps), 2) for c in range(3)]
        hi = [round(max(p[c] for p in ps), 2) for c in range(3)]
        yield s, e, lo, hi


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    q = 1e-4 * (float(sys.argv[sys.argv.index("--ulp") + 1]) if "--ulp" in sys.argv else 1)
    a, b = read(args[0]), read(args[1])
    for k in ("tile", "bounds"):
        if a[k] != b[k]:
            print("%s: vanilla %s ours %s" % (k, a[k], b[k]))
    if a["params"] != b["params"]:
        print("params differ (%d / %d bytes)" % (len(a["params"]), len(b["params"])))
    print("verts %d / %d, tris %d / %d, areas %d / %d" % (len(a["verts"]) // 3, len(b["verts"]) // 3, len(a["tris"]) // 3,
                                                          len(b["tris"]) // 3, len(a["areas"]), len(b["areas"])))
    ka, kb = tri_keys(a, q), tri_keys(b, q)
    ca, cb = Counter(k for k, _ in ka), Counter(k for k, _ in kb)
    only_a = ca - cb
    only_b = cb - ca
    for name, g, keys, only in (("vanilla-only", a, ka, only_a), ("ours-only", b, kb, only_b)):
        left = Counter(only)
        idx = []
        for k, i in keys:
            if left[k] > 0:
                left[k] -= 1
                idx.append(i)
        print("%s: %d triangles" % (name, len(idx)))
        for s, e, lo, hi in list(runs(idx, g))[:40]:
            print("  tris %d-%d (%d) aabb %s .. %s" % (s, e, e - s + 1, lo, hi))


main()
