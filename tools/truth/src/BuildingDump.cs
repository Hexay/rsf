using System.Collections.Generic;
using System.Linq;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// building.json (BuildingGrade assets + every prefab's Construction attribute, with per-grade
    /// cost/health/protection and sockets) and decay.json (Decay/Upkeep attributes per prefab).
    /// </summary>
    internal static class BuildingDump
    {
        public static void Building(Out o)
        {
            var ser = new Ser(maxDepth: 4);
            var grades = Resources.FindObjectsOfTypeAll<BuildingGrade>()
                .OrderBy(g => (int)g.type).ThenBy(g => g.skin).ThenBy(g => g.name, System.StringComparer.Ordinal)
                .Select(g => (object)ser.Expand(g))
                .ToList();

            var constructions = new List<object>();
            foreach (var e in Game.Entities())
            {
                var c = PrefabAttribute.server.Find<Construction>(e.Value);
                if (c == null) continue;
                var d = ser.Expand(c);
                d["$prefab"] = e.Key;
                d["$prefabID"] = e.Value;
                var prefab = Game.Prefab(e.Key);
                d["isBuildingBlock"] = prefab != null && prefab.GetComponent<BuildingBlock>() != null;
                d["grades"] = (c.grades ?? new ConstructionGrade[0]).Where(g => g != null).Select(g => Grade(g)).ToList();
                d["sockets"] = (c.allSockets ?? new Socket_Base[0]).Where(s => s != null).Select(s => (object)ser.Expand(s)).ToList();
                constructions.Add(d);
            }

            var tree = Out.Obj();
            tree["grades"] = grades;
            tree["constructions"] = constructions;
            o.Write("building.json", tree, constructions.Count);
        }

        public static void Decay(Out o)
        {
            var ser = new Ser(maxDepth: 3);
            var list = new List<object>();
            foreach (var e in Game.Entities())
            {
                var decays = PrefabAttribute.server.FindAll<global::Decay>(e.Value);
                var upkeep = PrefabAttribute.server.Find<Upkeep>(e.Value);
                if ((decays == null || decays.Length == 0) && upkeep == null) continue;
                var d = Out.Obj();
                d["prefab"] = e.Key;
                d["decay"] = (decays ?? new global::Decay[0]).Select(x => (object)ser.Expand(x)).ToList();
                d["upkeep"] = upkeep != null ? ser.Expand(upkeep) : null;
                list.Add(d);
            }
            o.Write("decay.json", list, list.Count);
        }

        private static object Grade(ConstructionGrade g)
        {
            var d = Out.Obj();
            var b = g.gradeBase;
            d["grade"] = b != null ? b.type.ToString() : null;
            d["gradeAsset"] = b != null ? b.name : null;
            d["skin"] = b != null ? b.skin : 0;
            d["maxHealth"] = Game.Try(() => g.maxHealth);
            d["protection"] = b != null ? Ser.Ref(b.damageProtecton) : null;
            d["costToBuild"] = Game.Try(() => Amounts(g.CostToBuild()));
            d["skinObject"] = new Ser().Value(g.skinObject);
            return d;
        }

        public static List<object> Amounts(IEnumerable<ItemAmount> amounts) =>
            amounts.Select(a => (object)new SortedDictionary<string, object>
            {
                ["item"] = a.itemDef != null ? a.itemDef.shortname : null,
                ["amount"] = a.amount,
            }).ToList();
    }
}
