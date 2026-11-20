using System;
using System.Collections.Generic;
using System.Linq;

namespace Rsf.Truth
{
    /// <summary>
    /// stringpool.json (StringPool both ways — the prefab ids on the wire), prefabs.json
    /// (GameManifest prefabProperties / guidPaths / entities) and entities.json (each entity
    /// prefab's root BaseEntity type and its fields declared below BaseEntity; a gun's
    /// RecoilProperties inline, for <c>BaseProjectile.GetAimCone</c>'s aimcone curve).
    /// </summary>
    internal static class PrefabDump
    {
        public static void StringPoolTable(Out o)
        {
            var byId = Game.StringPoolById();
            var ids = byId.OrderBy(kv => kv.Key).Select(kv => (object)new List<object> { kv.Key, kv.Value }).ToList();
            var byName = new SortedDictionary<string, object>(StringComparer.Ordinal);
            foreach (var kv in byId) byName[kv.Value] = kv.Key;
            var tree = Out.Obj();
            tree["byId"] = ids;
            tree["byName"] = byName;
            tree["manifestCrc"] = GameManifest.CRC;
            o.Write("stringpool.json", tree, ids.Count);
        }

        public static void Manifest(Out o)
        {
            var m = GameManifest.Current;
            var tree = Out.Obj();
            tree["prefabProperties"] = m.prefabProperties
                .OrderBy(p => p.name, StringComparer.Ordinal)
                .Select(p => (object)new SortedDictionary<string, object> { ["name"] = p.name, ["guid"] = p.guid, ["hash"] = p.hash, ["pool"] = p.pool })
                .ToList();
            tree["guidPaths"] = m.guidPaths
                .OrderBy(p => p.name, StringComparer.Ordinal)
                .Select(p => (object)new SortedDictionary<string, object> { ["name"] = p.name, ["guid"] = p.guid })
                .ToList();
            tree["entities"] = m.entities.OrderBy(e => e, StringComparer.Ordinal).ToList();
            tree["effectCategories"] = m.effectCategories
                .OrderBy(c => c.folder, StringComparer.Ordinal)
                .Select(c => (object)new SortedDictionary<string, object> { ["folder"] = c.folder, ["prefabs"] = c.prefabs })
                .ToList();
            o.Write("prefabs.json", tree, m.prefabProperties.Length);
        }

        public static void Entities(Out o)
        {
            var ser = new Ser(maxDepth: 3, maxList: 64, typeof(RecoilProperties), typeof(WaterCatcherCollectRate));
            var list = new List<object>();
            foreach (var e in Game.Entities())
            {
                var d = Out.Obj();
                d["path"] = e.Key;
                d["prefabID"] = e.Value;
                var go = Game.Prefab(e.Key);
                var ent = go != null ? go.GetComponent<BaseEntity>() : null;
                if (ent == null)
                {
                    d["type"] = null;
                    list.Add(d);
                    continue;
                }
                // a path whose loaded object is another prefab's (2module_car_spawned spawns as car_chassis_2module)
                if (ent.prefabID != e.Value || go.name != System.IO.Path.GetFileNameWithoutExtension(e.Key))
                {
                    d["loadedPrefabID"] = ent.prefabID;
                    d["loadedName"] = go.name;
                }
                d["type"] = ent.GetType().Name;
                d["typeChain"] = Chain(ent.GetType());
                // BaseEntity's own fields stop the walk (Ser.Stops); the prefab's baked flags matter
                d["flags"] = (int)ent.flags;
                d["fields"] = ser.Fields(ent);
                list.Add(d);
            }
            o.Write("entities.json", list, list.Count);
        }

        private static List<object> Chain(Type t)
        {
            var chain = new List<object>();
            for (; t != null && t != typeof(BaseNetworkable); t = t.BaseType) chain.Add(t.Name);
            return chain;
        }
    }
}
