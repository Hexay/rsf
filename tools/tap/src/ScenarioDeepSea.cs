using System;
using System.Linq;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// `rsf.dumpev`'s deep sea lines, only while it is open or busy (older captures have none):
    /// `ev <netid> DeepSeaManager <flags> <TimeToWipe> <TimeToNextOpening> <entrance> <exit>
    /// <placedPoints>`, then per spawned content root (floating cities, islands, ghost ships, in list
    /// order) `ev <netid> <Type> <prefabID> <pos> <rot xyzw>` (bits). `rsf.deepsearefs` logs the
    /// manager's prefab ref arrays (`[rsf-tap] deepsea-refs <field> <path>…`) for truth.
    internal static class ScenarioDeepSea
    {
        private static uint Bits(float f) => BitConverter.ToUInt32(BitConverter.GetBytes(f), 0);

        private static string Hex(Vector3 v) => $"0x{Bits(v.x):x8} 0x{Bits(v.y):x8} 0x{Bits(v.z):x8}";

        private static string Root(BaseEntity e)
        {
            var r = e.transform.rotation;
            return $"[rsf-tap] ev {e.net.ID.Value} {e.GetType().Name} {e.prefabID} {Hex(e.transform.position)} 0x{Bits(r.x):x8} 0x{Bits(r.y):x8} 0x{Bits(r.z):x8} 0x{Bits(r.w):x8}";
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
                .Concat(DeepSeaManager.ServerGhostShips.Cast<BaseEntity>());
            foreach (var e in roots.Where(e => e != null && !e.IsDestroyed && e.net != null))
            {
                Debug.Log(Root(e));
                n++;
            }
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
