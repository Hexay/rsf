using System;
using System.Collections.Generic;
using System.Linq;
using Rust.Ai.Gen2;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// modvol.json (docs/server/AI.md § Tile builds): which colliders a tile build marks area 62
    /// (<c>BackgroundTileBuilder</c>: <c>GetComponentInParent&lt;RustNavmeshModifierVolume&gt;</c>).
    /// Per live volume in the scene: its path, owning entity (or none: a map static) and every
    /// collider under it with type, layer, trigger, enabled, localToWorld, shape bounds and world
    /// bounds. Per entity prefab holding volumes: the covered colliders' root-local bounds.
    /// Bounds are [center, extents].
    /// </summary>
    internal static class ModVolDump
    {
        public static void ModVol(Out o)
        {
            var volumes = new List<object>();
            var all = UnityEngine.Object.FindObjectsOfType<RustNavmeshModifierVolume>(true)
                .OrderBy(v => Path(null, v.transform), StringComparer.Ordinal).ToList();
            foreach (var v in all)
            {
                var r = Out.Obj();
                r["path"] = Path(null, v.transform);
                r["position"] = V(v.transform.position);
                r["active"] = v.isActiveAndEnabled;
                var ent = v.GetComponentInParent<BaseEntity>(true);
                r["entity"] = ent == null ? null : (object)new Dictionary<string, object>
                {
                    ["prefabID"] = ent.prefabID,
                    ["id"] = ent.net?.ID.Value ?? 0,
                    ["position"] = V(ent.transform.position),
                };
                r["colliders"] = Colliders(v.transform, ent != null ? ent.transform : null);
                volumes.Add(r);
            }
            var prefabs = new List<object>();
            foreach (var e in Game.Entities())
            {
                var go = Game.Prefab(e.Key);
                if (go == null) continue;
                var vols = go.GetComponentsInChildren<RustNavmeshModifierVolume>(true);
                if (vols.Length == 0) continue;
                var r = Out.Obj();
                r["path"] = e.Key;
                r["prefabID"] = e.Value;
                r["volumes"] = vols.Select(v => Path(go.transform, v.transform)).ToList();
                r["colliders"] = vols.SelectMany(v => Colliders(v.transform, go.transform)).ToList();
                prefabs.Add(r);
            }
            var tree = Out.Obj();
            tree["hasAny"] = RustNavmeshModifierVolume.HasAny;
            tree["volumes"] = volumes;
            tree["prefabs"] = prefabs;
            o.Write($"modvol.{World.Size}.{World.Seed}.json", tree, volumes.Count + prefabs.Count);
        }

        private static List<object> Colliders(Transform under, Transform root)
        {
            var list = new List<object>();
            foreach (var c in under.GetComponentsInChildren<Collider>(true))
            {
                var r = Out.Obj();
                r["path"] = Path(root, c.transform);
                r["type"] = c.GetType().Name;
                r["trigger"] = c.isTrigger;
                r["enabled"] = c.enabled && c.gameObject.activeInHierarchy;
                r["layer"] = c.gameObject.layer;
                r["localToWorld"] = M(c.transform.localToWorldMatrix);
                var shape = Shape(c);
                r["shape"] = shape.HasValue ? B(shape.Value) : null;
                if (root != null && shape.HasValue)
                    r["rootLocal"] = B(shape.Value.Transform(root.worldToLocalMatrix * c.transform.localToWorldMatrix));
                r["bounds"] = c.enabled && c.gameObject.activeInHierarchy ? B(c.bounds) : null;
                list.Add(r);
            }
            return list;
        }

        // the collider's own-space box, as Door.TryGetColliderLocalBounds builds it
        private static Bounds? Shape(Collider c)
        {
            switch (c)
            {
                case BoxCollider b: return new Bounds(b.center, b.size);
                case MeshCollider m: return m.sharedMesh == null ? (Bounds?)null : m.sharedMesh.bounds;
                case SphereCollider s: return new Bounds(s.center, Vector3.one * s.radius * 2f);
                case CapsuleCollider k:
                    var e = Vector3.one * k.radius;
                    var h = k.height * 0.5f;
                    if (k.direction == 0) e.x = Mathf.Max(e.x, h);
                    else if (k.direction == 2) e.z = Mathf.Max(e.z, h);
                    else e.y = Mathf.Max(e.y, h);
                    return new Bounds(k.center, e * 2f);
                default: return null;
            }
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
