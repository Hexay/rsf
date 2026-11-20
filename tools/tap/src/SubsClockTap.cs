using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// subs: each BasePlayer.UpdateSubscriptions call where a player passed its timed gate
    /// (`currTime > lastSubscriptionTick + server.entitybatchtime`), into rand.jsonl:
    /// {"t","tt","clock":"subs","f","rt","prev","pass":[SteamID…]} with rt = the call's currTime
    /// (FinalizeTickParallel's realtimeSinceStartup, f32 bits), prev = the previous call's, f =
    /// frameCount. Passes that send nothing are recorded too. Snapshot passes are not. Consumed by
    /// tools/replay clock_ticks/realtime.rs.
    /// </summary>
    internal static class SubsClockTap
    {
        private static AccessTools.FieldRef<BasePlayer, float> _last;
        private static uint _prev;

        public static void Arm(Harmony harmony)
        {
            var m = AccessTools.GetDeclaredMethods(typeof(BasePlayer)).FirstOrDefault(x => x.IsStatic && x.Name == "UpdateSubscriptions");
            if (m == null) { Debug.LogWarning("[rsf-tap] subs site missing: BasePlayer.UpdateSubscriptions"); return; }
            _last = AccessTools.FieldRefAccess<BasePlayer, float>("lastSubscriptionTick");
            harmony.Patch(m, postfix: new HarmonyMethod(typeof(SubsClockTap), nameof(SubsPostfix)));
            Debug.Log("[rsf-tap] subs clock: 1 method patched");
        }

        // A pass sets lastSubscriptionTick = currTime, which strictly grows per call: equality marks this call's passes.
        private static void SubsPostfix(float currTime)
        {
            var bits = (uint)System.BitConverter.SingleToInt32Bits(currTime);
            if (!RandTap.OnMain) return;
            List<ulong> pass = null;
            foreach (var p in BasePlayer.activePlayerList)
                if (p != null && _last(p) == currTime) (pass ??= new List<ulong>()).Add((ulong)p.userID);
            if (pass != null)
                RandTap.Write(new StringBuilder(160).Append(ClockTap.Head()).Append(",\"clock\":\"subs\",\"f\":")
                    .Append(Time.frameCount.ToString(CultureInfo.InvariantCulture))
                    .Append(",\"rt\":").Append(bits.ToString(CultureInfo.InvariantCulture))
                    .Append(",\"prev\":").Append(_prev.ToString(CultureInfo.InvariantCulture))
                    .Append(",\"pass\":[").Append(string.Join(",", pass.Select(u => u.ToString(CultureInfo.InvariantCulture)))).Append("]}").ToString());
            _prev = bits;
        }
    }
}
