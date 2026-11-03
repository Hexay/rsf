using System;
using System.Globalization;
using System.Text;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// BallistaGun's wall-clock aim timing, into rand.jsonl: {"t","aim":"tick","ent","user","dt"} per
    /// RotateBallista (dt = ServerTick's RealTimeSinceEx delta, f32 bits) and {"t","aim":"input",
    /// "ent","user"} per UpdateManualAim; user = the rider (0: none). The replay pins each rider's
    /// ticks between the same inputs (tools/replay aim_ticks.rs).
    /// </summary>
    internal static class AimTickTap
    {
        public static void Arm(Harmony harmony)
        {
            var type = AccessTools.TypeByName("BallistaGun");
            var rotate = type == null ? null : AccessTools.Method(type, "RotateBallista");
            var input = type == null ? null : AccessTools.Method(type, "UpdateManualAim");
            if (rotate == null || input == null)
            {
                Debug.LogWarning("[rsf-tap] aim ticks: BallistaGun.RotateBallista/UpdateManualAim missing");
                return;
            }
            harmony.Patch(rotate, prefix: new HarmonyMethod(typeof(AimTickTap), nameof(RotatePrefix)));
            harmony.Patch(input, prefix: new HarmonyMethod(typeof(AimTickTap), nameof(InputPrefix)));
        }

        private static void RotatePrefix(BaseMountable __instance, float dt) => Record(__instance, "tick", dt);

        private static void InputPrefix(BaseMountable __instance) => Record(__instance, "input", null);

        private static void Record(BaseMountable gun, string kind, float? dt)
        {
            if (!RandTap.OnMain || gun?.net == null) return;
            var rider = gun.GetMounted();
            var sb = new StringBuilder(128).Append("{\"t\":").Append(RandTap.Now())
                .Append(",\"aim\":\"").Append(kind).Append("\",\"ent\":").Append(gun.net.ID.Value.ToString(CultureInfo.InvariantCulture))
                .Append(",\"user\":").Append(rider == null ? "0" : ((ulong)rider.userID).ToString(CultureInfo.InvariantCulture));
            if (dt is float d) sb.Append(",\"dt\":").Append(((uint)BitConverter.SingleToInt32Bits(d)).ToString(CultureInfo.InvariantCulture));
            RandTap.Write(sb.Append('}').ToString());
        }
    }
}
