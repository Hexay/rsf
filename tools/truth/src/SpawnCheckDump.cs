using System;
using System.Collections.Generic;

namespace Rsf.Truth
{
    /// <summary>
    /// spawnchecks.json: the placement PrefabAttributes SpawnHandler.Validate reads per entity
    /// prefab (TerrainFilter, WaterCheck, TerrainAnchor, TerrainCheck, EnvironmentVolumeCheck,
    /// BoundsCheck), with their prefab-space position/rotation; only prefabs carrying any.
    /// </summary>
    internal static class SpawnCheckDump
    {
        public static void SpawnChecks(Out o)
        {
            var ser = new Ser(maxDepth: 4, maxList: 64);
            var list = new List<object>();
            foreach (var e in Game.Entities())
            {
                var attrs = new List<object>();
                Add<TerrainFilter>(ser, e.Value, attrs);
                Add<WaterCheck>(ser, e.Value, attrs);
                Add<TerrainAnchor>(ser, e.Value, attrs);
                Add<TerrainCheck>(ser, e.Value, attrs);
                Add<EnvironmentVolumeCheck>(ser, e.Value, attrs);
                Add<BoundsCheck>(ser, e.Value, attrs);
                if (attrs.Count == 0) continue;
                var rec = Out.Obj();
                rec["path"] = e.Key;
                rec["prefabID"] = e.Value;
                rec["attributes"] = attrs;
                list.Add(rec);
            }
            o.Write("spawnchecks.json", list, list.Count);
        }

        private static void Add<T>(Ser ser, uint prefabID, List<object> into) where T : PrefabAttribute
        {
            foreach (var a in PrefabAttribute.server.FindAll<T>(prefabID) ?? new T[0]) into.Add(ser.Expand(a));
        }
    }
}
