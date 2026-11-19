using System.Globalization;
using System.Reflection;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// tod_frac: `TOD_Time.timeFraction` (not saved) as each disk save's `EnvSync.Save` writes the
    /// dateTime, into rand.jsonl: {"t","tt","clock":"tod_frac","frac","date"} (frac = f32 bits, date
    /// = the saved `dateTime`). Consumed by tools/replay clock_ticks.rs (rsf_server::metabolism::tod_phase).
    /// TOD_* live in Assembly-CSharp-firstpass (not referenced): reflection.
    /// </summary>
    internal static class TodClockTap
    {
        private static MethodInfo _sky;
        private static FieldInfo _fraction;
        private static System.Type _time;

        public static void Arm(Harmony harmony)
        {
            var sky = AccessTools.TypeByName("TOD_Sky");
            _time = AccessTools.TypeByName("TOD_Time");
            _sky = sky == null ? null : AccessTools.PropertyGetter(sky, "Instance");
            _fraction = _time == null ? null : AccessTools.Field(_time, "timeFraction");
            var m = AccessTools.Method(typeof(EnvSync), "Save");
            if (m == null || _sky == null || _fraction == null) { Debug.LogWarning("[rsf-tap] clock site missing: EnvSync.Save / TOD_Time.timeFraction"); return; }
            harmony.Patch(m, postfix: new HarmonyMethod(typeof(TodClockTap), nameof(Postfix)));
            Debug.Log("[rsf-tap] tod clock: 1 method patched");
        }

        private static void Postfix(BaseNetworkable.SaveInfo info)
        {
            var env = info.msg?.environment;
            if (!RandTap.OnMain || !info.forDisk || env == null) return;
            var sky = _sky.Invoke(null, null) as Component;
            var time = sky == null ? null : sky.GetComponent(_time);
            if (time == null) return;
            RandTap.Write(ClockTap.Head() + ",\"clock\":\"tod_frac\""
                + ",\"frac\":" + ((uint)System.BitConverter.SingleToInt32Bits((float)_fraction.GetValue(time))).ToString(CultureInfo.InvariantCulture)
                + ",\"date\":" + env.dateTime.ToString(CultureInfo.InvariantCulture) + "}");
        }
    }
}
