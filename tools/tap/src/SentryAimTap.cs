using System;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// Every AutoTurret.UpdateAiming of an NPCAutoTurret that turned its gun, as a RealReadTap record ("user" = the
    /// sentry): `rts` = [dt, gunAimTotalRotWS before (x, y, z, w), gunAimPitchOrTotalRotLS before (x, y, z, w), aimDir (x, y, z)].
    /// The gun rests short of aimDir by what every earlier dt left, and FireGun shoots along the gun.
    /// Consumed by rsf_server::clocks::reads.
    /// </summary>
    internal static class SentryAimTap
    {
        private const string Site = "AutoTurret.UpdateAiming";
        private static AccessTools.FieldRef<AutoTurret, Quaternion> _world, _local;

        public static void Arm(Harmony harmony)
        {
            var aim = AccessTools.Method(typeof(AutoTurret), "UpdateAiming", new[] { typeof(float) });
            if (aim == null)
            {
                Debug.LogWarning("[rsf-tap] sentry aim: AutoTurret.UpdateAiming missing");
                return;
            }
            _world = AccessTools.FieldRefAccess<AutoTurret, Quaternion>("gunAimTotalRotWS");
            _local = AccessTools.FieldRefAccess<AutoTurret, Quaternion>("gunAimPitchOrTotalRotLS");
            harmony.Patch(aim, prefix: new HarmonyMethod(typeof(SentryAimTap), nameof(Prefix)), postfix: new HarmonyMethod(typeof(SentryAimTap), nameof(Postfix)));
        }

        private static void Prefix(AutoTurret __instance, out (Quaternion World, Quaternion Local) __state) =>
            __state = (_world(__instance), _local(__instance));

        private static void Postfix(AutoTurret __instance, float dt, (Quaternion World, Quaternion Local) __state)
        {
            if (!RandTap.OnMain || !(__instance is NPCAutoTurret) || __instance.net == null) return;
            var (w, l) = __state;
            // Equals is bitwise per component; `!=` is Unity's tolerant one
            if (w.Equals(_world(__instance)) && l.Equals(_local(__instance))) return;
            var a = __instance.aimDir;
            RealReadTap.Record(Site, __instance.net.ID.Value, Array.ConvertAll(
                new[] { dt, w.x, w.y, w.z, w.w, l.x, l.y, l.z, l.w, a.x, a.y, a.z }, RealReadTap.Bits));
        }
    }
}
