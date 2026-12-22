using System.Collections.Generic;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// destroyoutsidemonument.json: per entity prefab (path, <c>prefabID</c>) with a <c>DestroyOutsideMonument</c>, each
    /// one (GetComponentsInChildren(true) order): node path, <c>enabled</c>, <c>active</c> (as in prefabcomps.json),
    /// <c>checkEvery</c> as f32 bits and the path of its <c>baseCombatEntity</c>.
    /// </summary>
    internal static class DestroyOutsideDump
    {
        private static readonly System.Reflection.FieldInfo CheckEvery = AccessTools.Field(typeof(DestroyOutsideMonument), "checkEvery");
        private static readonly System.Reflection.FieldInfo Entity = AccessTools.Field(typeof(DestroyOutsideMonument), "baseCombatEntity");

        public static void Prefabs(Out o)
        {
            var prefabs = Out.Obj();
            foreach (var e in Game.Entities())
            {
                var go = Game.Prefab(e.Key);
                if (go == null) continue;
                var list = new List<object>();
                foreach (var c in go.GetComponentsInChildren<DestroyOutsideMonument>(true))
                {
                    var r = Out.Obj();
                    r["$path"] = VehicleDump.Path(c.transform, go.transform);
                    r["enabled"] = c.enabled;
                    r["active"] = PrefabCompDump.ActiveBelowRoot(c.transform, go.transform);
                    r["checkEvery"] = WorldBoundsDump.Bits((float)CheckEvery.GetValue(c));
                    var target = Entity.GetValue(c) as BaseCombatEntity;
                    r["baseCombatEntity"] = target != null ? VehicleDump.Path(target.transform, go.transform) : null;
                    list.Add(r);
                }
                if (list.Count == 0) continue;
                var entry = Out.Obj();
                entry["prefabID"] = e.Value;
                entry["components"] = list;
                prefabs[e.Key] = entry;
            }
            var tree = Out.Obj();
            tree["prefabs"] = prefabs;
            o.Write("destroyoutsidemonument.json", tree, prefabs.Count);
        }
    }
}
