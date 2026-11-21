using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// sam: each SamSite.TargetScan invoke run ({"clock":"sam","ent"}), into rand.jsonl like
    /// ClockTap's kinds. A window's save does not hold the InvokeHandler queue, so a restored SAM's
    /// first scan after the start save comes from here (rsf_server deployable::sam::schedule).
    /// </summary>
    internal static class SamClockTap
    {
        public static void Arm(Harmony harmony)
        {
            var m = AccessTools.Method(typeof(SamSite), "TargetScan");
            if (m == null) { Debug.LogWarning("[rsf-tap] clock site missing: SamSite.TargetScan"); return; }
            harmony.Patch(m, prefix: new HarmonyMethod(typeof(SamClockTap), nameof(ScanPrefix)));
        }

        private static void ScanPrefix(SamSite __instance)
        {
            if (!RandTap.OnMain || __instance?.net == null) return;
            ClockTap.End(ClockTap.Begin("sam", "ent", __instance.net.ID.Value));
        }
    }
}
