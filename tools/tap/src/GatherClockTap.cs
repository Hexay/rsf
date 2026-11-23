using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// gather: each BasePlayer.GatherPlayersToUpdate call that admitted a player (its realtime gate
    /// `realtimeSinceStartupAsDouble >= lastPlayerTick + serverTickInterval` passed, so lastPlayerTick
    /// moved), into rand.jsonl: {"t","tt","clock":"gather","f","users":[[SteamID, lastPlayerTick
    /// f64 bits]…]}, f = frameCount, lastPlayerTick the value the call left. ConnectedPlayersUpdate
    /// runs these players' updates in the same frame. Consumed by tools/replay clock_ticks/realtime.rs.
    /// </summary>
    internal static class GatherClockTap
    {
        private static AccessTools.FieldRef<BasePlayer, double> _tick;
        private static readonly Dictionary<BasePlayer, double> _before = new Dictionary<BasePlayer, double>();

        public static void Arm(Harmony harmony)
        {
            var m = AccessTools.GetDeclaredMethods(typeof(BasePlayer)).FirstOrDefault(x => x.IsStatic && x.Name == "GatherPlayersToUpdate");
            if (m == null) { Debug.LogWarning("[rsf-tap] gather site missing: BasePlayer.GatherPlayersToUpdate"); return; }
            _tick = AccessTools.FieldRefAccess<BasePlayer, double>("lastPlayerTick");
            harmony.Patch(m, prefix: new HarmonyMethod(typeof(GatherClockTap), nameof(Prefix)), postfix: new HarmonyMethod(typeof(GatherClockTap), nameof(Postfix)));
            Debug.Log("[rsf-tap] gather clock: 1 method patched");
        }

        private static void Prefix()
        {
            if (!RandTap.OnMain) return;
            _before.Clear();
            foreach (var p in BasePlayer.activePlayerList)
                if (p != null) _before[p] = _tick(p);
        }

        private static void Postfix()
        {
            if (!RandTap.OnMain) return;
            StringBuilder users = null;
            foreach (var p in BasePlayer.activePlayerList)
            {
                if (p == null || !_before.TryGetValue(p, out var was)) continue;
                var now = _tick(p);
                if (System.BitConverter.DoubleToInt64Bits(now) == System.BitConverter.DoubleToInt64Bits(was)) continue;
                users = users == null ? new StringBuilder(64) : users.Append(',');
                users.Append('[').Append(((ulong)p.userID).ToString(CultureInfo.InvariantCulture)).Append(',')
                    .Append(((ulong)System.BitConverter.DoubleToInt64Bits(now)).ToString(CultureInfo.InvariantCulture)).Append(']');
            }
            if (users != null)
                RandTap.Write(new StringBuilder(160).Append(ClockTap.Head()).Append(",\"clock\":\"gather\",\"f\":")
                    .Append(Time.frameCount.ToString(CultureInfo.InvariantCulture))
                    .Append(",\"users\":[").Append(users).Append("]}").ToString());
        }
    }
}
