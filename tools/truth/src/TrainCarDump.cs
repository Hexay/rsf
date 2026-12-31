using System.Collections.Generic;
using System.Linq;
using HarmonyLib;

namespace Rsf.Truth
{
    /// <summary>
    /// traincars.json, the same in every world: HittableByTrains' serialized fields per prefab that carries one (floats
    /// as bits) and TrainWagonLootData. The cars' and the coaling tower's own fields are in entities.json, an unloadable
    /// wagon's unloading areas in fieldposes.json.
    /// </summary>
    internal static class TrainCarDump
    {
        public static void TrainCars(Out o)
        {
            var hittable = new List<object>();
            foreach (var kv in Game.Entities())
            {
                var go = Game.Prefab(kv.Key);
                if (go == null) continue;
                foreach (var h in go.GetComponentsInChildren<HittableByTrains>(true))
                {
                    var t = Traverse.Create(h);
                    var rec = Out.Obj();
                    rec["prefab"] = kv.Key.ToLowerInvariant();
                    rec["prefabID"] = kv.Value;
                    foreach (var f in new[] { "trainDamagePerMPS", "barricadeDamageMultiplier", "minVelToDestroy", "velReduction" })
                        rec[f] = TrainDump.Bits(t.Field(f).GetValue<float>());
                    rec["barricadeDamageEffect"] = t.Field("barricadeDamageEffect").GetValue<GameObjectRef>()?.resourcePath?.ToLowerInvariant();
                    hittable.Add(rec);
                }
            }
            var loot = Traverse.Create(TrainWagonLootData.instance);
            var root = Out.Obj();
            root["hittable"] = hittable;
            root["oreOptions"] = loot.Field("oreOptions").GetValue<TrainWagonLootData.LootOption[]>().Select(Option).ToList();
            foreach (var f in new[] { "lootWagonContent", "fuelWagonContent" })
                root[f] = Option(loot.Field(f).GetValue<TrainWagonLootData.LootOption>());
            o.Write("traincars.json", root, hittable.Count);
        }

        private static object Option(TrainWagonLootData.LootOption l)
        {
            var rec = Out.Obj();
            rec["item"] = l.lootItem?.shortname;
            rec["itemid"] = l.lootItem?.itemid;
            rec["minLootAmount"] = l.minLootAmount;
            rec["maxLootAmount"] = l.maxLootAmount;
            rec["spawnWeighting"] = TrainDump.Bits(l.spawnWeighting);
            return rec;
        }
    }
}
