using System;
using System.Collections.Generic;
using System.Linq;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// With InvokeOrder, at the start frame: SpawnHandler.SpawnGroups (registered in boot's load
    /// order; SpawnGroupTick spawns one per frame in list order) sorted by type, path and position,
    /// and each SpawnGroup's spawnClock event time (drawn at boot in load order) set to now + delta +
    /// a per-group hash in [-variance, variance]; PuzzleReset's spawn groups sorted the same way.
    /// See research/determinism-spike.md § Stage 2.
    /// </summary>
    internal static class SpawnOrder
    {
        private static readonly AccessTools.FieldRef<SpawnHandler, ListHashSet<ISpawnGroup>> Groups =
            AccessTools.FieldRefAccess<SpawnHandler, ListHashSet<ISpawnGroup>>("SpawnGroups");
        private static readonly AccessTools.FieldRef<SpawnGroup, LocalClock> Clock =
            AccessTools.FieldRefAccess<SpawnGroup, LocalClock>("spawnClock");

        private static readonly HashSet<List<SpawnGroup>> Sorted = new HashSet<List<SpawnGroup>>();

        public static void Arm(Harmony harmony)
        {
            if (!InvokeOrder.Enabled) return;
            harmony.Patch(AccessTools.Method(typeof(PuzzleReset), nameof(PuzzleReset.GetSpawnGroups)),
                postfix: new HarmonyMethod(typeof(SpawnOrder), nameof(GetSpawnGroupsPostfix)));
            harmony.Patch(AccessTools.Method(typeof(SaveRestore), nameof(SaveRestore.FindMapEntities)),
                postfix: new HarmonyMethod(typeof(SpawnOrder), nameof(FindMapEntitiesPostfix)));
        }

        /// FindObjectsByType(None) order changes per boot, and SpawnAsMapEntity takes net ids in it:
        /// sorted by prefab path and position (truth mapentities.json's `key`; ours spawns in it).
        private static void FindMapEntitiesPostfix(List<BaseEntity> __result)
        {
            __result?.Sort((a, b) => string.CompareOrdinal(MapKey(a), MapKey(b)));
        }

        internal static string MapKey(BaseEntity e)
        {
            if (e == null) return "";
            var p = e.transform.position;
            return e.PrefabName + "@" + Hex(p.x) + "," + Hex(p.y) + "," + Hex(p.z);
        }

        private static string Hex(float v) => BitConverter.SingleToInt32Bits(v).ToString("x8");

        /// The groups come from a physics overlap (Vis.Components): broadphase order, which follows
        /// boot's collider load order. Sorted once per cached list.
        private static void GetSpawnGroupsPostfix(List<SpawnGroup> __result)
        {
            if (__result == null || !Sorted.Add(__result)) return;
            __result.Sort((a, b) => string.CompareOrdinal(InvokeOrder.Where(a), InvokeOrder.Where(b)));
        }

        public static void Apply()
        {
            if (!InvokeOrder.Enabled) return;
            var handler = SingletonComponent<SpawnHandler>.Instance;
            if (handler == null) return;
            var groups = Groups(handler);
            var sorted = groups.Select(g => (g, key: g.GetType().Name + InvokeOrder.Where(g as Component)))
                .OrderBy(x => x.key, StringComparer.Ordinal).ToList();
            groups.Clear();
            int clocks = 0;
            foreach (var (g, key) in sorted)
            {
                groups.Add(g);
                if (!(g is SpawnGroup sg)) continue;
                var events = Clock(sg).events;
                for (var i = 0; i < events.Count; i++)
                {
                    var e = events[i];
                    e.time = Time.time + e.delta + (2f * InvokeOrder.Phase(key + "#" + i) - 1f) * e.variance;
                    events[i] = e;
                    clocks++;
                }
            }
            Debug.Log($"[rsf-det] spawn groups sorted: {sorted.Count}, {clocks} spawn clocks reset");
        }
    }
}
