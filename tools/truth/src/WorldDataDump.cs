using System;
using System.Collections.Generic;
using System.Linq;
using Rust;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>protection.json, damagetypes.json, loot.json, spawns.json and terrain.json.</summary>
    internal static class WorldDataDump
    {
        /// <summary>terrain.json: the splats' PhysicMaterial names (TerrainPhysics.GetMaterial →
        /// <c>materials[GetSplatMaxIndex]</c>, as VehicleTerrainHandler reads them: GetNameLower).</summary>
        public static void Terrain(Out o)
        {
            var mats = TerrainMeta.Config != null ? TerrainMeta.Config.GetPhysicMaterials() : new PhysicsMaterial[0];
            var names = mats.Select(m => (object)(m == null ? null : m.GetNameLower())).ToList();
            var root = Out.Obj();
            root["splatMaterials"] = names;
            root["waterMaterial"] = TerrainMeta.Config != null && TerrainMeta.Config.WaterMaterial != null ? TerrainMeta.Config.WaterMaterial.GetNameLower() : null;
            o.Write("terrain.json", root, names.Count);
        }

        public static void DamageTypes(Out o)
        {
            var list = Enum.GetValues(typeof(DamageType)).Cast<DamageType>()
                .Select(t => (object)new SortedDictionary<string, object> { ["name"] = t.ToString(), ["value"] = (int)t })
                .ToList();
            o.Write("damagetypes.json", list, list.Count);
        }

        /// <summary>Every loaded ProtectionProperties; amounts are indexed by DamageType.</summary>
        public static void Protection(Out o)
        {
            var list = new List<object>();
            foreach (var p in Resources.FindObjectsOfTypeAll<ProtectionProperties>()
                         .OrderBy(p => p.name, StringComparer.Ordinal).ThenBy(p => p.density).ThenBy(p => string.Join(",", p.amounts ?? new float[0])))
            {
                var amounts = new SortedDictionary<string, object>(StringComparer.Ordinal);
                for (var i = 0; p.amounts != null && i < p.amounts.Length; i++)
                    amounts[Enum.IsDefined(typeof(DamageType), i) ? ((DamageType)i).ToString() : "#" + i] = p.amounts[i];
                list.Add(new SortedDictionary<string, object> { ["name"] = p.name, ["density"] = p.density, ["amounts"] = amounts, ["comments"] = p.comments });
            }
            o.Write("protection.json", list, list.Count);
        }

        /// <summary>
        /// Loot per entity prefab: any field of type LootSpawn or LootSpawnSlot[] (LootContainer, NPC
        /// corpses), with LootSpawn trees inlined — asset names alone are ambiguous.
        /// </summary>
        public static void Loot(Out o)
        {
            var ser = new Ser(maxDepth: 40, maxList: 1024, typeof(LootSpawn));
            var list = new List<object>();
            foreach (var e in Game.Entities())
            {
                var go = Game.Prefab(e.Key);
                var ent = go != null ? go.GetComponent<BaseEntity>() : null;
                if (ent == null) continue;
                var loot = Out.Obj();
                for (var t = ent.GetType(); t != null && t != typeof(MonoBehaviour); t = t.BaseType)
                foreach (var f in t.GetFields(System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.Public | System.Reflection.BindingFlags.DeclaredOnly))
                    if (f.FieldType == typeof(LootSpawn) || f.FieldType == typeof(LootContainer.LootSpawnSlot[]))
                    {
                        var v = f.GetValue(ent);
                        if (v != null && !(v is LootSpawn ls && ls == null) && !(v is Array a && a.Length == 0)) loot[f.Name] = ser.Value(v);
                    }
                if (loot.Count == 0) continue;
                var d = Out.Obj();
                d["prefab"] = e.Key;
                d["type"] = ent.GetType().Name;
                d["loot"] = loot;
                if (ent is LootContainer lc)
                {
                    d["maxDefinitionsToSpawn"] = lc.maxDefinitionsToSpawn;
                    d["minSecondsBetweenRefresh"] = lc.minSecondsBetweenRefresh;
                    d["maxSecondsBetweenRefresh"] = lc.maxSecondsBetweenRefresh;
                    d["initialLootSpawn"] = lc.initialLootSpawn;
                    d["destroyOnEmpty"] = lc.destroyOnEmpty;
                    d["scrapAmount"] = lc.scrapAmount;
                    d["spawnType"] = lc.SpawnType.ToString();
                }
                list.Add(d);
            }
            o.Write("loot.json", list, list.Count);
        }

        /// <summary>
        /// lootfill.json: each entity prefab's LootFill component (deep-sea RHIBs), loot.json's row
        /// shape plus <c>storage</c>, the prefab of the StorageContainer its DelayFill fills.
        /// </summary>
        public static void LootFills(Out o)
        {
            var ser = new Ser(maxDepth: 40, maxList: 1024, typeof(LootSpawn));
            var list = new List<object>();
            foreach (var e in Game.Entities())
            {
                var go = Game.Prefab(e.Key);
                var fill = go != null ? go.GetComponent<LootFill>() : null;
                if (fill == null) continue;
                var loot = Out.Obj();
                if (fill.LootDefinition != null) loot["lootDefinition"] = ser.Value(fill.LootDefinition);
                if (fill.LootSpawnSlots != null && fill.LootSpawnSlots.Length > 0) loot["LootSpawnSlots"] = ser.Value(fill.LootSpawnSlots);
                var d = Out.Obj();
                d["prefab"] = e.Key;
                d["storage"] = fill.StorageContainer != null ? fill.StorageContainer.PrefabName : null;
                d["loot"] = loot;
                d["maxDefinitionsToSpawn"] = fill.MaxDefinitionsToSpawn;
                list.Add(d);
            }
            o.Write("lootfill.json", list, list.Count);
        }

        /// <summary>SpawnHandler's world populations (SpawnPopulations + ConvarSpawnPopulations).</summary>
        public static void Spawns(Out o)
        {
            var handler = SingletonComponent<SpawnHandler>.Instance;
            var ser = new Ser(maxDepth: 4);
            var tree = Out.Obj();
            tree["populations"] = Populations(ser, handler != null ? handler.SpawnPopulations : null);
            tree["convarPopulations"] = Populations(ser, handler != null ? handler.ConvarSpawnPopulations : null);
            tree["handler"] = handler != null ? ser.Expand(handler) : null;
            var count = ((List<object>)tree["populations"]).Count + ((List<object>)tree["convarPopulations"]).Count;
            o.Write("spawns.json", tree, count);
        }

        private static List<object> Populations(Ser ser, SpawnPopulationBase[] pops) =>
            (pops ?? new SpawnPopulationBase[0]).Where(p => p != null)
                .Select(p => Population(ser, p))
                .ToList();

        /// <summary>The population plus <c>prefabWeights</c>: per loaded prefab (protected
        /// <c>Prefabs</c>, Initialize's order) PrefabParameters.Count (null = none: weight 1) and
        /// PrefabWeight.Scale when active in this era (DensitySpawnPopulation.UpdateWeights).</summary>
        private static object Population(Ser ser, SpawnPopulationBase p)
        {
            var o = ser.Expand(p);
            var prefabs = (Prefab<Spawnable>[])HarmonyLib.AccessTools.Field(typeof(SpawnPopulationBase), "Prefabs").GetValue(p);
            o["prefabWeights"] = prefabs?.Select(pr =>
            {
                var w = Out.Obj();
                w["name"] = pr.Name;
                w["count"] = pr.Parameters != null ? (object)pr.Parameters.Count : null;
                w["scale"] = pr.Weight != null && pr.Weight.IsActiveInEra() ? (object)pr.Weight.Scale : null;
                return (object)w;
            }).ToList();
            // this world's GetBaseMapValues row sums (SpawnHandler's populationRes): diffs ours' filter
            if (Environment.GetEnvironmentVariable("RSF_TRUTH_BASEMAPS") != null)
            {
                var res = Mathf.NextPowerOfTwo((int)(World.Size * 0.25f));
                var v = p.GetBaseMapValues(res);
                if (v != null && v.Length == res * res)
                {
                    o["baseMapRows"] = Enumerable.Range(0, res).Select(z => (object)Enumerable.Range(0, res).Sum(x => (int)v[z * res + x])).ToList();
                    o["baseMapCols"] = Enumerable.Range(0, res).Select(x => (object)Enumerable.Range(0, res).Sum(z => (int)v[z * res + x])).ToList();
                }
            }
            return o;
        }
    }
}
