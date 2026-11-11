using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Reflection.Emit;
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
    /// until: see LoadingLeft; save_loot: see LootSavePostfix; the relationship clocks: SeenClockTap.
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
            _untilTime = AccessTools.Field(typeof(RealTimeUntil), "time");
            _loading = AccessTools.Field(typeof(BasePlayer), "timeUntilLoadingExpires");
            harmony.Patch(AccessTools.Method(typeof(BasePlayer), "Save"), transpiler: new HarmonyMethod(typeof(SaveClockTap), nameof(SaveTranspiler)));
            _lootStarted = AccessTools.Field(typeof(LootContainer), "timeAtLootCountdownStarted");
            _lootLength = AccessTools.Field(typeof(LootContainer), "currentLootCountdownLength");
            harmony.Patch(AccessTools.Method(typeof(LootContainer), "Save"), postfix: new HarmonyMethod(typeof(SaveClockTap), nameof(LootSavePostfix)));
            Debug.Log("[rsf-tap] save clocks: 4 methods patched");
            SeenClockTap.Arm(harmony);
        }

        private static FieldInfo _untilTime, _loading;

        /// until: BasePlayer.Save's `loadingTimeout = timeUntilLoadingExpires`, the RealTimeUntil's
        /// target and the realtime it read, {"clock":"until","ent","until","rt"} (bits).
        public static float LoadingLeft(RealTimeUntil ts, BasePlayer p)
        {
            // this transpiler replaces the call DetClock would have rewritten: read its clock when armed
            var rt = DetClock.StartFrame >= 0 ? DetClock.Realtime() : Time.realtimeSinceStartup;
            var target = (float)_untilTime.GetValue(ts);
            if (RandTap.OnMain && p?.net != null)
                RandTap.Write(new StringBuilder(120).Append(ClockTap.Head()).Append(",\"clock\":\"until\",\"ent\":")
                    .Append(p.net.ID.Value.ToString(CultureInfo.InvariantCulture)).Append(",\"until\":").Append(Bits(target).ToString(CultureInfo.InvariantCulture))
                    .Append(",\"rt\":").Append(Bits(rt).ToString(CultureInfo.InvariantCulture)).Append('}').ToString());
            return target - rt;
        }

        private static IEnumerable<CodeInstruction> SaveTranspiler(IEnumerable<CodeInstruction> code)
        {
            var conv = AccessTools.Method(typeof(RealTimeUntil), "op_Implicit", new[] { typeof(RealTimeUntil) });
            var ours = AccessTools.Method(typeof(SaveClockTap), nameof(LoadingLeft));
            CodeInstruction prev = null;
            foreach (var c in code)
            {
                if (c.Calls(conv) && prev != null && prev.LoadsField(_loading))
                {
                    yield return new CodeInstruction(OpCodes.Ldarg_0);
                    yield return new CodeInstruction(OpCodes.Call, ours);
                }
                else yield return c;
                prev = c;
            }
        }

        private static uint Bits(float v) => (uint)System.BitConverter.SingleToInt32Bits(v);

        private static FieldInfo _lootStarted, _lootLength;

        /// save_loot: a LootContainer's disk save with a running countdown, its unsaved
        /// (timeAtLootCountdownStarted, currentLootCountdownLength) and the saved remainder ("unsaved").
        private static void LootSavePostfix(LootContainer __instance, BaseNetworkable.SaveInfo info)
        {
            var saved = info.msg?.lootContainer;
            if (!RandTap.OnMain || !info.forDisk || saved == null || __instance?.net == null || _lootStarted == null || _lootLength == null) return;
            RandTap.Write(new StringBuilder(160).Append(ClockTap.Head()).Append(",\"clock\":\"save_loot\",\"ent\":")
                .Append(__instance.net.ID.Value.ToString(CultureInfo.InvariantCulture)).Append(",\"unsaved\":[")
                .Append(Bits((float)_lootStarted.GetValue(__instance)).ToString(CultureInfo.InvariantCulture)).Append(',')
                .Append(Bits((float)_lootLength.GetValue(__instance)).ToString(CultureInfo.InvariantCulture)).Append(',')
                .Append(Bits(saved.countdownTimeRemaining).ToString(CultureInfo.InvariantCulture)).Append("]}").ToString());
        }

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
