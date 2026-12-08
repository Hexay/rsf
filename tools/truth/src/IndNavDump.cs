using System;
using System.Collections.Generic;
using System.Linq;
using Rust.Ai.Gen2.Nav;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// indnav.json (docs/server/AI.md § Independent navmeshes): every <c>IndependantNavmesh</c> in
    /// the scene (oil rigs, labs, mission dungeons) with its transform, <c>size</c>, flags, owning
    /// entity and, once built, its navmesh's bounds, tile grid and which tiles hold data (the
    /// AddTile/FailTile split a port's builds are checked against). Per entity prefab holding one:
    /// its root-local transform and fields. Bounds are [center, extents].
    /// </summary>
    internal static class IndNavDump
    {
        public static void IndNav(Out o)
        {
            var live = new List<object>();
            var all = UnityEngine.Object.FindObjectsOfType<IndependantNavmesh>(true)
                .OrderBy(n => Path(null, n.transform), StringComparer.Ordinal).ToList();
            foreach (var n in all)
            {
                var r = Fields(n, n.transform.position, n.transform.rotation);
                r["path"] = Path(null, n.transform);
                r["root"] = n.transform.root.name;
                r["active"] = n.isActiveAndEnabled;
                r["localToWorld"] = M(n.transform.localToWorldMatrix);
                var ent = n.GetComponentInParent<BaseEntity>(true);
                r["entity"] = ent == null ? null : (object)new Dictionary<string, object>
                {
                    ["prefabID"] = ent.prefabID,
                    ["id"] = ent.net?.ID.Value ?? 0,
                };
                r["navmesh"] = Navmesh(n.Navmesh);
                live.Add(r);
            }
            var prefabs = new List<object>();
            foreach (var e in Game.Entities())
            {
                var go = Game.Prefab(e.Key);
                if (go == null) continue;
                foreach (var n in go.GetComponentsInChildren<IndependantNavmesh>(true))
                {
                    var local = go.transform.worldToLocalMatrix * n.transform.localToWorldMatrix;
                    var r = Fields(n, local.GetColumn(3), local.rotation);
                    r["path"] = e.Key;
                    r["prefabID"] = e.Value;
                    r["child"] = Path(go.transform, n.transform);
                    prefabs.Add(r);
                }
            }
            var tree = Out.Obj();
            tree["anyRegistered"] = IndependantNavmesh.AnyRegistered;
            tree["live"] = live;
            tree["prefabs"] = prefabs;
            o.Write($"indnav.{World.Size}.{World.Seed}.json", tree, live.Count + prefabs.Count);
        }

        private static SortedDictionary<string, object> Fields(IndependantNavmesh n, Vector3 pos, Quaternion rot)
        {
            var r = Out.Obj();
            r["position"] = V(pos);
            r["rotation"] = new[] { rot.x, rot.y, rot.z, rot.w };
            r["size"] = V(n.size);
            r["canMove"] = n.canMove;
            r["buildOnEnable"] = n.buildOnEnable;
            r["forceHiRes"] = n.forceHiRes;
            return r;
        }

        private static object Navmesh(RustNavmesh nav)
        {
            if (nav == null || nav.tiles == null) return null;
            var r = Out.Obj();
            r["debugName"] = nav.debugName;
            r["bounds"] = B(nav.CurrentNavmeshBounds);
            r["forceHiRes"] = nav.ForceHiRes;
            r["built"] = nav.NumBuiltTiles;
            r["total"] = nav.TotalTiles;
            // tiles holding data, [tx, ty] in the tile array's order
            r["withData"] = nav.tiles.Where(t => t != null && t.hasData).Select(t => new[] { t.tx, t.ty }).ToList();
            return r;
        }

        private static string Path(Transform root, Transform t)
        {
            var parts = new List<string>();
            for (var x = t; x != null && x != root; x = x.parent) parts.Add(x.name);
            parts.Reverse();
            return string.Join("/", parts);
        }

        private static float[] V(Vector3 v) => new[] { v.x, v.y, v.z };

        private static float[][] B(Bounds b) => new[] { V(b.center), V(b.extents) };

        private static float[] M(Matrix4x4 m)
        {
            var r = new float[16];
            for (var i = 0; i < 16; i++) r[i] = m[i / 4, i % 4];
            return r;
        }
    }
}
