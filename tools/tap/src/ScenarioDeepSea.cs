using System;
using System.Collections.Generic;
using System.Linq;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// `rsf.dumpev`'s deep sea lines, only while it is open or busy (older captures have none):
    /// `ev <netid> DeepSeaManager <flags> <TimeToWipe> <TimeToNextOpening> <entrance> <exit>
    /// <placedPoints>`, then per spawned content root (floating cities, islands, ghost ships, in list
    /// order) `ev <netid> <Type> <prefabID> <pos> <rot xyzw>` (bits), then each spawner's (islands,
    /// ghost ships) group spawns `ev <netid> <Type> <prefabID> <group> <point>` (`<group>.<inner>`
    /// for a spawned dwelling's groups; an ExcavatorSignalComputer adds `<flags> <chargePower>`). A spawner's `_spawnGroups` are logged once
    /// (`[rsf-tap] deepsea-groups <netid> <prefab> <n> <path|…>`). `rsf.deepsearefs` logs the
    /// manager's prefab ref arrays (`[rsf-tap] deepsea-refs <field> <path>…`) for truth.
    internal static class ScenarioDeepSea
    {
        private static readonly HashSet<ulong> Logged = new HashSet<ulong>();
        private static readonly System.Reflection.FieldInfo EntityField = AccessTools.Field(typeof(SpawnPointInstance), "Entity");
        private static readonly System.Reflection.FieldInfo PointField = AccessTools.Field(typeof(SpawnPointInstance), "parentSpawnPoint");

        private static uint Bits(float f) => BitConverter.ToUInt32(BitConverter.GetBytes(f), 0);

        private static string Hex(Vector3 v) => $"0x{Bits(v.x):x8} 0x{Bits(v.y):x8} 0x{Bits(v.z):x8}";

        private static string Root(BaseEntity e)
        {
            var r = e.transform.rotation;
            return $"[rsf-tap] ev {e.net.ID.Value} {e.GetType().Name} {e.prefabID} {Hex(e.transform.position)} 0x{Bits(r.x):x8} 0x{Bits(r.y):x8} 0x{Bits(r.z):x8} 0x{Bits(r.w):x8}";
        }

        private static string Path(Transform t, Transform root)
        {
            var parts = new List<string>();
            for (; t != null && t != root; t = t.parent) parts.Add(t.name);
            parts.Reverse();
            return string.Join("/", parts);
        }

        private static int Spawns(SpawnGroup g, string label)
        {
            var points = (BaseSpawnPoint[])AccessTools.Field(typeof(SpawnGroup), "spawnPoints").GetValue(g);
            var n = 0;
            foreach (var s in g.SpawnInstances)
            {
                var e = (BaseEntity)EntityField.GetValue(s);
                if (e == null || e.net == null || e.IsDestroyed) continue;
                var p = points == null ? -1 : Array.IndexOf(points, (BaseSpawnPoint)PointField.GetValue(s));
                var extra = e is ExcavatorSignalComputer c ? $" {(int)c.flags} 0x{Bits(c.chargePower):x8}" : "";
                Debug.Log($"[rsf-tap] ev {e.net.ID.Value} {e.GetType().Name} {e.prefabID} {label} {p}{extra}");
                n++;
                if (!(e is NPCDwelling dw) || dw.spawnGroups == null) continue;
                for (var i = 0; i < dw.spawnGroups.Length; i++)
                    if (dw.spawnGroups[i] != null) n += Spawns(dw.spawnGroups[i], $"{label}.{i}");
            }
            return n;
        }

        private static int Spawner(BaseEntity e)
        {
            var groups = (SpawnGroup[])AccessTools.Field(e.GetType(), "_spawnGroups").GetValue(e) ?? new SpawnGroup[0];
            if (Logged.Add(e.net.ID.Value))
                Debug.Log($"[rsf-tap] deepsea-groups {e.net.ID.Value} {e.PrefabName} {groups.Length} {string.Join("|", groups.Select(g => Path(g.transform, e.transform)))}");
            var n = 0;
            for (var i = 0; i < groups.Length; i++) n += Spawns(groups[i], i.ToString());
            return n;
        }

        public static int Dump()
        {
            var m = PointEntity<DeepSeaManager>.ServerInstance;
            if (m == null || m.net == null || !(m.IsOpen() || m.IsBusy())) return 0;
            var placed = (System.Collections.IList)AccessTools.Field(typeof(DeepSeaManager), "placedPoints").GetValue(null);
            Debug.Log($"[rsf-tap] ev {m.net.ID.Value} DeepSeaManager {(int)m.flags} 0x{Bits(m.TimeToWipe):x8} 0x{Bits(m.TimeToNextOpening):x8} {m.CurrentEntrancePortalDirection} {(int)m.ExitPortalDirection} {placed.Count}");
            var n = 1;
            var roots = DeepSeaManager.ServerFloatingCities.Cast<BaseEntity>()
                .Concat(DeepSeaManager.ServerIslands.Cast<BaseEntity>())
                .Concat(DeepSeaManager.ServerGhostShips.Cast<BaseEntity>())
                .Where(e => e != null && !e.IsDestroyed && e.net != null).ToList();
            foreach (var e in roots)
            {
                Debug.Log(Root(e));
                n++;
            }
            foreach (var e in roots.Where(e => e is IDeepSeaSpawner)) n += Spawner(e);
            return n;
        }

        public static void Refs(ConsoleSystem.Arg arg)
        {
            var m = PointEntity<DeepSeaManager>.ServerInstance;
            if (m == null) { arg.ReplyWith("rsf.deepsearefs: no manager"); return; }
            foreach (var f in new[] { "floatingCityRefs", "islandRefs", "ghostShipRefs" })
            {
                var refs = (GameObjectRef[])AccessTools.Field(typeof(DeepSeaManager), f).GetValue(m);
                Debug.Log($"[rsf-tap] deepsea-refs {f} {string.Join(" ", refs.Select(r => r.resourcePath))}");
            }
            arg.ReplyWith("rsf.deepsearefs 3");
        }
    }
}
