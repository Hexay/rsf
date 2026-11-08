using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// Clocks read while serializing, into rand.jsonl beside ClockTap's records. save_rt: each
    /// entity whose Save reads realtime (BasePlayer, ResearchTable, MixingTable, DudTimedExplosive,
    /// RelationshipManager)
    /// as BaseNetworkable.GetSaveCache serializes it, {"t","tt","clock":"save_rt","ent","rt"}
    /// (rt = realtimeSinceStartup bits; a blocking save spans ~50 ms of one frame). frames: each
    /// frame's Time.deltaTime as HalloweenDungeon.Update adds it, {"t","tt","clock":"frames","f",
    /// "dts":[bits]} per run of consecutive frames (tt, f = the run's first). A run is flushed
    /// before every save_rt record, so file order says which frames' Updates a save saw.
    /// Consumed by tools/replay clock_ticks.rs.
    /// </summary>
    internal static class SaveClockTap
    {
        private static AccessTools.FieldRef<BaseNetworkable, MemoryStream> _cache;
        private static readonly List<uint> Dts = new List<uint>();
        private static int _first, _last = -1;
        private static string _head;

        public static void Arm(Harmony harmony)
        {
            _cache = AccessTools.FieldRefAccess<BaseNetworkable, MemoryStream>("_SaveCache");
            harmony.Patch(AccessTools.Method(typeof(BaseNetworkable), "GetSaveCache"), prefix: new HarmonyMethod(typeof(SaveClockTap), nameof(SavePrefix)));
            harmony.Patch(AccessTools.Method(typeof(HalloweenDungeon), "Update"), prefix: new HarmonyMethod(typeof(SaveClockTap), nameof(DungeonPrefix)));
            Debug.Log("[rsf-tap] save clocks: 2 methods patched");
        }

        private static uint Bits(float v) => (uint)System.BitConverter.SingleToInt32Bits(v);

        private static void SavePrefix(BaseNetworkable __instance)
        {
            if (!RandTap.OnMain || __instance?.net == null || _cache(__instance) != null) return;
            if (!(__instance is BasePlayer || __instance is ResearchTable || __instance is MixingTable || __instance is DudTimedExplosive || __instance is RelationshipManager)) return;
            FlushFrames();
            RandTap.Write(new StringBuilder(120).Append(ClockTap.Head()).Append(",\"clock\":\"save_rt\",\"ent\":")
                .Append(__instance.net.ID.Value.ToString(CultureInfo.InvariantCulture))
                .Append(",\"rt\":").Append(Bits(Time.realtimeSinceStartup).ToString(CultureInfo.InvariantCulture)).Append('}').ToString());
        }

        private static void DungeonPrefix(HalloweenDungeon __instance)
        {
            var f = Time.frameCount;
            if (!RandTap.OnMain || __instance == null || __instance.isClient || f == _last) return;
            if (f != _last + 1 || Dts.Count >= 1024) FlushFrames();
            if (Dts.Count == 0) (_first, _head) = (f, ClockTap.Head());
            Dts.Add(Bits(Time.deltaTime));
            _last = f;
        }

        private static void FlushFrames()
        {
            if (Dts.Count == 0) return;
            RandTap.Write(new StringBuilder(64 + 11 * Dts.Count).Append(_head).Append(",\"clock\":\"frames\",\"f\":")
                .Append(_first.ToString(CultureInfo.InvariantCulture)).Append(",\"dts\":[")
                .Append(string.Join(",", Dts.Select(d => d.ToString(CultureInfo.InvariantCulture)))).Append("]}").ToString());
            Dts.Clear();
        }
    }
}
