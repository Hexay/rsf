using System.Collections.Generic;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// spawnpoints.&lt;size&gt;.&lt;seed&gt;.json: <c>BaseSpawnPoint.spawnPoints</c> (typed points only;
    /// OnEnable appends, OnDisable removes, so a retired point re-enters at the end), per type in list
    /// order: each point's serialized fields, world pose (bits) and path. `boot` is the registry at
    /// <c>SaveRestore.SpawnMapEntities</c>' prefix (before SpawnHandler.InitialSpawn takes points),
    /// `now` at dump time.
    /// </summary>
    internal static class SpawnPointDump
    {
        private static List<object> _boot;

        public static void Snapshot() => _boot = Registry();

        public static void SpawnPoints(Out o)
        {
            var tree = Out.Obj();
            tree["boot"] = _boot;
            var now = Registry();
            tree["now"] = now;
            o.Write($"spawnpoints.{World.Size}.{World.Seed}.json", tree, now.Count);
        }

        private static List<object> Registry()
        {
            var ser = new Ser(maxDepth: 2, maxList: 64);
            var types = new List<object>();
            foreach (var kv in BaseSpawnPoint.spawnPoints)
            {
                var points = new List<object>();
                foreach (var p in kv.Value) points.Add(Point(ser, p));
                var t = Out.Obj();
                t["type"] = kv.Key.ToString();
                t["points"] = points;
                types.Add(t);
            }
            return types;
        }

        private static object Point(Ser ser, BaseSpawnPoint p)
        {
            if (p == null) return null;
            var d = ser.Expand(p);
            d["$path"] = VehicleDump.Path(p.transform, null);
            d["$root"] = p.transform.root.name;
            d["$active"] = p.gameObject.activeInHierarchy;
            d["position"] = WorldBoundsDump.V(p.transform.position);
            d["rotation"] = WorldBoundsDump.Q(p.transform.rotation);
            return d;
        }
    }
}
