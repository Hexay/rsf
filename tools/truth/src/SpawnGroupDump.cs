using System.Collections.Generic;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// spawngroups.json: every <c>SpawnGroup</c> (and subclass), <c>IndividualSpawner</c> and
    /// <c>PuzzleReset</c> of the loaded world, with fields, world pose, root (a monument's prefab
    /// path) and root-space pose, and each group's spawn points (<c>GetComponentsInChildren</c>
    /// order, as Awake collects them). Monument prefabs don't load through FindPrefab
    /// (RadiationDump): run it on the world the data is for (SEED/SIZE).
    /// </summary>
    internal static class SpawnGroupDump
    {
        public static void SpawnGroups(Out o)
        {
            var ser = new Ser(maxDepth: 2, maxList: 64);
            var groups = new List<object>();
            foreach (var g in Object.FindObjectsByType<SpawnGroup>(FindObjectsInactive.Include, FindObjectsSortMode.None))
            {
                var rec = Pose(ser, g, g.transform);
                var points = new List<object>();
                foreach (var p in g.GetComponentsInChildren<BaseSpawnPoint>()) points.Add(Pose(ser, p, p.transform));
                rec["$points"] = points;
                rec["$registered"] = HarmonyLib.AccessTools.Field(typeof(SpawnGroup), "spawnPoints").GetValue(g) != null;
                rec["$population"] = g.currentPopulation;
                groups.Add(rec);
            }
            var individuals = new List<object>();
            foreach (var s in Object.FindObjectsByType<IndividualSpawner>(FindObjectsInactive.Include, FindObjectsSortMode.None))
                individuals.Add(Pose(ser, s, s.transform));
            var puzzles = new List<object>();
            foreach (var r in Object.FindObjectsByType<PuzzleReset>(FindObjectsInactive.Include, FindObjectsSortMode.None))
                puzzles.Add(Pose(ser, r, r.transform));
            var tree = Out.Obj();
            tree["groups"] = groups;
            tree["individuals"] = individuals;
            tree["puzzles"] = puzzles;
            o.Write("spawngroups.json", tree, groups.Count);
        }

        private static SortedDictionary<string, object> Pose(Ser ser, Object c, Transform tf)
        {
            var d = ser.Expand(c);
            var root = tf.root;
            d["$type"] = c.GetType().Name;
            d["$path"] = VehicleDump.Path(tf, null);
            d["$active"] = tf.gameObject.activeInHierarchy;
            d["$root"] = root.name;
            d["$position"] = ser.Value(tf.position);
            d["$rotation"] = ser.Value(tf.rotation);
            d["$rootLocalPosition"] = ser.Value(root.InverseTransformPoint(tf.position));
            d["$rootLocalRotation"] = ser.Value(Quaternion.Inverse(root.rotation) * tf.rotation);
            return d;
        }
    }
}
