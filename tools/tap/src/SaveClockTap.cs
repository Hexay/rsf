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
    /// "dts":[bits],"rt","drts":[…]} per run of consecutive frames (tt, f, rt = the run's first;
    /// rt = realtimeSinceStartup bits then, drts = each later frame's rt bits minus the frame
    /// before's). A run is flushed before every save_rt record, so file order says which frames'
    /// Updates a save saw. subs: SubsClockTap.
    /// until: see LoadingLeft; save_loot: see LootSavePostfix; the relationship clocks: SeenClockTap.
    /// Consumed by tools/replay clock_ticks.rs.
    /// </summary>
    internal static class SaveClockTap
    {
        private static AccessTools.FieldRef<BaseNetworkable, MemoryStream> _cache;
        private static readonly List<uint> Dts = new List<uint>(), Drts = new List<uint>();
        private static uint _rt0, _rtLast;
        private static int _first, _last = -1;
        private static string _head;
        private static float _tt0;

        // Flushed runs (first frame's Time.time, line) for PreRoll; RingSeconds bounds them.
        private static readonly List<(float tt, string line)> Ring = new List<(float, string)>();
        private const float RingSeconds = 600f;

        /// frames_pre: at a window's start mark, the flushed runs back to `since` (the oldest live
        /// animal's last entry), as "frames" records: the window's slice starts at its save, after
        /// those entries, and the replay walks a restored state over them (clock_ticks.rs).
        public static void PreRoll(float since)
        {
            if (!RandTap.OnMain) return;
            for (var i = 0; i < Ring.Count; i++)
                if ((i + 1 < Ring.Count ? Ring[i + 1].tt : float.MaxValue) > since)
                    RandTap.Write(Ring[i].line.Replace(",\"clock\":\"frames\",", ",\"clock\":\"frames_pre\","));
        }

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
            RealReadTap.Arm(harmony);
            SentryAimTap.Arm(harmony);
            TurretTriggerTap.Arm(harmony);
            SubsClockTap.Arm(harmony);
            GatherClockTap.Arm(harmony);
        }

        /// The realtime the game reads: DetClock's when armed (its transpilers rewrite the game's reads).
        internal static float Realtime() => DetClock.StartFrame >= 0 ? DetClock.Realtime() : Time.realtimeSinceStartup;

        private static FieldInfo _untilTime, _loading;

        /// until: BasePlayer.Save's `loadingTimeout = timeUntilLoadingExpires`, the RealTimeUntil's
        /// target and the realtime it read, {"clock":"until","ent","until","rt"} (bits).
        public static float LoadingLeft(RealTimeUntil ts, BasePlayer p)
        {
            // this transpiler replaces the call DetClock would have rewritten
            var rt = Realtime();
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
            var rt = Bits(Realtime());
            if (Dts.Count == 0) (_first, _head, _rt0, _tt0) = (f, ClockTap.Head(), rt, Time.time);
            else Drts.Add(rt - _rtLast);
            Dts.Add(Bits(Time.deltaTime));
            (_last, _rtLast) = (f, rt);
        }

        private static void FlushFrames()
        {
            if (Dts.Count == 0) return;
            var line = new StringBuilder(64 + 11 * Dts.Count).Append(_head).Append(",\"clock\":\"frames\",\"f\":")
                .Append(_first.ToString(CultureInfo.InvariantCulture)).Append(",\"dts\":[")
                .Append(string.Join(",", Dts.Select(d => d.ToString(CultureInfo.InvariantCulture))))
                .Append("],\"rt\":").Append(_rt0.ToString(CultureInfo.InvariantCulture)).Append(",\"drts\":[")
                .Append(string.Join(",", Drts.Select(d => d.ToString(CultureInfo.InvariantCulture)))).Append("]}").ToString();
            RandTap.Write(line);
            Ring.Add((_tt0, line));
            var keep = Ring.FindIndex(r => r.tt >= _tt0 - RingSeconds);
            if (keep > 1) Ring.RemoveRange(0, keep - 1);
            Dts.Clear();
            Drts.Clear();
        }
    }
}
