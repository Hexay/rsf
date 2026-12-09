"""Rank engine-stub families by the ported fns they unlock for the Mono oracle.

Reads rsre system packets (out/packets/<build>/<system>.json). A ported method's needs = the
engine families among its own Externals and those of its packet-closure descendants (the Via tree:
a lower bound, shared globs and the frontier are not followed). Prints one table per system and
the totals.
"""
import json
import sys
from collections import Counter, defaultdict
from pathlib import Path

ROUTED_MATH = ("UnityEngine.Mathf.", "UnityEngine.Vector2", "UnityEngine.Vector3", "UnityEngine.Vector4",
               "UnityEngine.Quaternion", "UnityEngine.Color", "UnityEngine.Bounds", "UnityEngine.Plane",
               "UnityEngine.Ray", "UnityEngine.Matrix4x4", "UnityEngine.Rect", "UnityEngine.Animator.StringToHash",
               "UnityEngine.Debug.", "UnityEngine.Object.op_", "UnityEngine.Object.op_Implicit")


def family(ext):
    if not ext.startswith("UnityEngine."):
        return None
    if ext.startswith(ROUTED_MATH):
        return None
    if ext.startswith("UnityEngine.Time."):
        return "Time"
    if ext.startswith("UnityEngine.Random."):
        return "Random"
    if ext.startswith(("UnityEngine.Transform.", "UnityEngine.Component.get_transform", "UnityEngine.GameObject.get_transform")):
        return "Transform"
    if ext.startswith(("UnityEngine.Physics", "UnityEngine.Collider", "UnityEngine.Rigidbody", "UnityEngine.BoxCollider",
                       "UnityEngine.SphereCollider", "UnityEngine.CapsuleCollider", "UnityEngine.MeshCollider",
                       "UnityEngine.WheelCollider", "UnityEngine.CharacterController", "UnityEngine.Joint",
                       "UnityEngine.ContactPoint", "UnityEngine.RaycastHit", "UnityEngine.Collision")):
        return "Physics"
    if ext.startswith(("UnityEngine.Component.GetComponent", "UnityEngine.GameObject.GetComponent",
                       "UnityEngine.Component.TryGetComponent", "UnityEngine.GameObject.TryGetComponent")):
        return "GetComponent"
    if ext.startswith(("UnityEngine.AI.", "UnityEngine.NavMesh")):
        return "NavMesh"
    if ext.startswith(("UnityEngine.Terrain", "UnityEngine.TerrainData")):
        return "Terrain"
    if ext.startswith(("UnityEngine.Animator", "UnityEngine.Animation")):
        return "Animation"
    if ext.startswith(("UnityEngine.GameObject.", "UnityEngine.Object.", "UnityEngine.Component.", "UnityEngine.Behaviour.",
                       "UnityEngine.MonoBehaviour.")):
        return "GameObject/Object"
    return "other engine"


ALL_NEEDS = []
FAMS = ["Time", "Random", "Transform", "Physics", "GetComponent", "GameObject/Object", "NavMesh", "Terrain", "Animation", "other engine"]


def main(packets):
    totals = Counter()
    rows = []
    for p in sorted(Path(packets).glob("*.json")):
        if "." in p.stem:
            continue
        d = json.loads(p.read_text())
        ms = d["Methods"]
        kids = defaultdict(list)
        for m in ms:
            if m.get("Via"):
                kids[m["Via"]].append(m["Key"])
        by_key = {m["Key"]: m for m in ms}
        memo = {}

        def needs(k, seen=()):
            if k in memo:
                return memo[k]
            if k in seen:
                return set()
            m = by_key[k]
            fams = {f for f in (family(e) for e in m.get("Externals") or []) if f}
            for c in kids.get(k, []):
                fams |= needs(c, seen + (k,))
            memo[k] = fams
            return fams

        ported = [m for m in ms if m["Status"] == "ported"]
        if not ported:
            continue
        for m in ported:
            ALL_NEEDS.append(frozenset(needs(m["Key"])))
        need = Counter()
        only = Counter()
        free = 0
        for m in ported:
            f = needs(m["Key"])
            if not f:
                free += 1
            for x in f:
                need[x] += 1
            if len(f) == 1:
                only[next(iter(f))] += 1
        rows.append((d["System"], len(ported), free, need, only))
        totals["ported"] += len(ported)
        totals["free"] += free
        for x in FAMS:
            totals["need " + x] += need[x]
            totals["only " + x] += only[x]
    rows.sort(key=lambda r: -r[1])
    print("system | ported | engine-free | " + " | ".join(f"{f} need/only" for f in FAMS[:6]))
    for s, n, free, need, only in rows:
        print(f"{s} | {n} | {free} | " + " | ".join(f"{need[f]}/{only[f]}" for f in FAMS[:6]))
    print("TOTAL", dict(totals))
    have = set()
    ready = sum(1 for n in ALL_NEEDS if n <= have)
    print(f"greedy: engine-free {ready}")
    while True:
        best = max(FAMS, key=lambda f: sum(1 for n in ALL_NEEDS if n <= have | {f}) if f not in have else -1)
        if best in have:
            break
        gain = sum(1 for n in ALL_NEEDS if n <= have | {best}) - ready
        if gain <= 0:
            break
        have.add(best)
        ready += gain
        print(f"  + {best}: +{gain} → {ready}/{len(ALL_NEEDS)}")


if __name__ == "__main__":
    main(sys.argv[1])
