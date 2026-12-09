using System;
using System.Collections.Generic;
using System.Linq;

namespace Rsf.Truth
{
    /// <summary>
    /// mapentities.json: the map's own entities a save load keeps (SaveRestore.ClearMapEntities
    /// spares `!enableSaving` ones with a DisableSave) and SpawnAsMapEntity spawns before the save's
    /// records: root ones only, each {key, prefabID, prefab, pos, rot} sorted by `key` = prefab path
    /// @ position bits, the order tools/tap's SpawnOrder gives SaveRestore.FindMapEntities.
    /// </summary>
    internal static class MapEntityDump
    {
        public static void MapEntities(Out o)
        {
            var list = new List<SortedDictionary<string, object>>();
            foreach (var e in UnityEngine.Object.FindObjectsByType<BaseEntity>(UnityEngine.FindObjectsSortMode.None))
            {
                if (e == null || e.net == null || e.enableSaving || e.GetComponent<DisableSave>() == null) continue;
                if (e.GetParentEntity() != null) continue;
                var p = e.transform.position;
                var r = e.transform.rotation;
                var rec = Out.Obj();
                rec["key"] = e.PrefabName + "@" + Hex(p.x) + "," + Hex(p.y) + "," + Hex(p.z);
                rec["prefabID"] = e.prefabID;
                rec["prefab"] = e.PrefabName;
                rec["type"] = e.GetType().Name;
                rec["pos"] = new[] { p.x, p.y, p.z };
                rec["rot"] = new[] { r.x, r.y, r.z, r.w };
                list.Add(rec);
            }
            var sorted = list.OrderBy(r => (string)r["key"], StringComparer.Ordinal).ToList();
            var tree = Out.Obj();
            tree["seed"] = World.Seed;
            tree["size"] = World.Size;
            tree["entities"] = sorted;
            o.Write($"mapentities.{World.Size}.{World.Seed}.json", tree, sorted.Count);
        }

        private static string Hex(float v) => BitConverter.SingleToInt32Bits(v).ToString("x8");
    }
}
