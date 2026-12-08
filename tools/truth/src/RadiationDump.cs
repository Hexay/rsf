using System;
using System.Collections.Generic;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// radiation.json: every <c>TriggerRadiation</c> on a placeable world prefab (autospawn
    /// monuments, tunnels, labs; not clutter/decor/resources/collectables) and on entity prefabs,
    /// in prefab space with its collider (TriggerRadiation.GetRadiationForPosition); plus the loaded
    /// world's instances with their root (a monument's is its prefab path) and root-space pose.
    /// Monument prefabs do not load through FindPrefab after world generation (<c>failed</c>), so
    /// their triggers come from the scene: run it on a world that has the monuments (SEED/SIZE).
    /// </summary>
    internal static class RadiationDump
    {
        private static readonly string[] Skip = { "/clutter/", "/collectable/", "/resource/", "/decor/" };
        private const string Autospawn = "assets/bundled/prefabs/autospawn/";

        public static void Radiation(Out o)
        {
            var ser = new Ser(maxDepth: 2, maxList: 16);
            var paths = new SortedSet<string>(StringComparer.Ordinal);
            foreach (var p in GameManifest.Current.prefabProperties)
                if (p.name.StartsWith(Autospawn, StringComparison.Ordinal) && Array.TrueForAll(Skip, s => !p.name.Contains(s)))
                    paths.Add(p.name);
            foreach (var e in Game.Entities()) paths.Add(e.Key);
            // PuzzleReset's pre-reset zones (CreatePrefab, not entities)
            paths.Add("assets/prefabs/io/electric/generators/twotierradiationsphere.prefab");
            paths.Add("assets/prefabs/io/electric/generators/twotierradiationbox.prefab");
            var prefabs = new List<object>();
            var failed = new List<object>();
            foreach (var path in paths)
            {
                var go = Game.Prefab(path);
                if (go == null)
                {
                    failed.Add(path);
                    continue;
                }
                var triggers = new List<object>();
                foreach (var t in go.GetComponentsInChildren<TriggerRadiation>(true)) triggers.Add(Trigger(ser, go.transform, t));
                if (triggers.Count == 0) continue;
                var rec = Out.Obj();
                rec["path"] = path;
                rec["prefabID"] = StringPool.Get(path);
                rec["triggers"] = triggers;
                prefabs.Add(rec);
            }
            var scene = new List<object>();
            foreach (var t in UnityEngine.Object.FindObjectsByType<TriggerRadiation>(FindObjectsInactive.Include, FindObjectsSortMode.None))
            {
                var root = t.transform.root;
                var rec = Trigger(ser, null, t);
                rec["$root"] = root.name;
                rec["$rootPosition"] = ser.Value(root.position);
                rec["$rootRotation"] = ser.Value(root.rotation);
                rec["$rootScale"] = ser.Value(root.lossyScale);
                rec["$fullPath"] = VehicleDump.Path(t.transform, null);
                rec["$rootLocalPosition"] = ser.Value(root.InverseTransformPoint(t.transform.position));
                rec["$rootLocalRotation"] = ser.Value(Quaternion.Inverse(root.rotation) * t.transform.rotation);
                scene.Add(rec);
            }
            var tree = Out.Obj();
            tree["prefabs"] = prefabs;
            tree["scene"] = scene;
            tree["scanned"] = paths.Count;
            tree["failed"] = failed;
            o.Write($"radiation.{World.Size}.{World.Seed}.json", tree, prefabs.Count);
        }

        /// <summary>Its fields, pose (root space; world when <paramref name="root"/> is null) and colliders.</summary>
        private static SortedDictionary<string, object> Trigger(Ser ser, Transform root, TriggerRadiation t)
        {
            var d = ser.Expand(t);
            var tf = t.transform;
            d["$path"] = VehicleDump.Path(tf, root);
            d["$active"] = t.gameObject.activeInHierarchy;
            d["$enabled"] = t.enabled;
            d["$interestLayers"] = t.InterestLayers.value;
            d["$layer"] = t.gameObject.layer;
            d["$position"] = ser.Value(root != null ? root.InverseTransformPoint(tf.position) : tf.position);
            d["$rotation"] = ser.Value(root != null ? Quaternion.Inverse(root.rotation) * tf.rotation : tf.rotation);
            d["$lossyScale"] = ser.Value(tf.lossyScale);
            d["$localScale"] = ser.Value(tf.localScale);
            var cols = new List<object>();
            foreach (var c in t.GetComponents<Collider>())
            {
                var k = Out.Obj();
                k["$type"] = c.GetType().Name;
                k["enabled"] = c.enabled;
                k["isTrigger"] = c.isTrigger;
                if (c is SphereCollider s)
                {
                    k["center"] = ser.Value(s.center);
                    k["radius"] = s.radius;
                }
                else if (c is BoxCollider b)
                {
                    k["center"] = ser.Value(b.center);
                    k["size"] = ser.Value(b.size);
                }
                cols.Add(k);
            }
            d["$colliders"] = cols;
            return d;
        }
    }
}
