using System;
using System.Globalization;
using System.Text;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// veh_sleep: a vehicle's `rigidBody.IsSleeping()` as BaseVehicle.VehicleFixedUpdate reads it
    /// ({"clock":"veh_sleep","ent","on"}): each `prevSleeping` flip, mounted or not (Reserved7
    /// hides it under a rider), each PlayerHelicopter.IsValidSAMTarget read, and every vehicle's
    /// state at a window marker. Ours' SAM targeting
    /// reads it on window replays (rsf_server vehicle::sleep_pins).
    /// </summary>
    internal static class VehicleSleepTap
    {
        private static AccessTools.FieldRef<BaseVehicle, bool> _prev;

        public static void Arm(Harmony harmony)
        {
            var m = AccessTools.Method(typeof(BaseVehicle), "VehicleFixedUpdate");
            try { _prev = AccessTools.FieldRefAccess<BaseVehicle, bool>("prevSleeping"); } catch { _prev = null; }
            if (m == null || _prev == null) { Debug.LogWarning("[rsf-tap] clock site missing: BaseVehicle.VehicleFixedUpdate/prevSleeping"); return; }
            harmony.Patch(m, prefix: new HarmonyMethod(typeof(VehicleSleepTap), nameof(Prefix)), postfix: new HarmonyMethod(typeof(VehicleSleepTap), nameof(Postfix)));
            var scan = AccessTools.Method(typeof(PlayerHelicopter), "IsValidSAMTarget");
            if (scan == null) { Debug.LogWarning("[rsf-tap] clock site missing: PlayerHelicopter.IsValidSAMTarget"); return; }
            harmony.Patch(scan, prefix: new HarmonyMethod(typeof(VehicleSleepTap), nameof(ScanPrefix)));
        }

        /// The state a SAM scan reads (`state:"scan"`, stamped Time.time): flips come one step
        /// apart, so a flip's stamp can't tell which side of a scan it fell on.
        private static void ScanPrefix(PlayerHelicopter __instance)
        {
            if (!RandTap.OnMain || __instance?.net == null || __instance.rigidBody == null) return;
            Write(__instance, __instance.rigidBody.IsSleeping(), "scan");
        }

        private static void Prefix(BaseVehicle __instance, out bool __state) => __state = __instance != null && _prev(__instance);

        private static void Postfix(BaseVehicle __instance, bool __state)
        {
            if (!RandTap.OnMain || __instance?.net == null || __instance.rigidBody == null) return;
            var now = _prev(__instance);
            if (now != __state) Write(__instance, now);
        }

        /// Every vehicle's state at a window marker (rsf.mark): a restored body's state at the start.
        public static void Mark()
        {
            if (!RandTap.OnMain || _prev == null) return;
            foreach (var e in BaseNetworkable.serverEntities)
                if (e is BaseVehicle v && v.net != null && v.rigidBody != null) Write(v, v.rigidBody.IsSleeping(), "mark");
        }

        /// A flip is stamped with the physics step that made it (the one after the previous
        /// FixedUpdate, `Time.time - fixedDeltaTime`); mark and scan rows with Time.time.
        private static void Write(BaseVehicle v, bool sleeping, string state = null)
        {
            var tt = state != null ? Time.time : Time.time - Time.fixedDeltaTime;
            RandTap.Write(new StringBuilder(160).Append("{\"t\":").Append(RandTap.Now())
                .Append(",\"tt\":").Append(((uint)BitConverter.SingleToInt32Bits(tt)).ToString(CultureInfo.InvariantCulture))
                .Append(",\"clock\":\"veh_sleep\",\"ent\":").Append(v.net.ID.Value.ToString(CultureInfo.InvariantCulture))
                .Append(",\"on\":").Append(sleeping ? "true" : "false").Append(state != null ? ",\"state\":\"" + state + "\"}" : "}").ToString());
        }
    }
}
