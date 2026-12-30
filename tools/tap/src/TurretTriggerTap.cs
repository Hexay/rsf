using System;
using System.Collections.Generic;
using System.Linq;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// Who is in each AutoTurret's (sentries included) targetTrigger, as RealReadTap records ("user" = the turret):
    /// "TriggerBase.OnEntityEnter" / "TriggerBase.OnEntityLeave" `rts` = [the entity's net id], `tt` = the physics step's time;
    /// at each mark "AutoTurret.targetTrigger" `rts` = [lastScanTime's high and low half (double bits), authDirty,
    /// the target's net id (0 = none), the net ids in entityContents in its order]. Consumed by rsf_server::clocks::sentry::trigger.
    /// "AutoTurret.TargetTick", each look at the target: `rts` = [nextVisCheck's high and low half, targetVisible]. No consumer yet.
    /// </summary>
    internal static class TurretTriggerTap
    {
        private static readonly AccessTools.FieldRef<AutoTurret, double> LastScan = AccessTools.FieldRefAccess<AutoTurret, double>("lastScanTime");
        private static readonly AccessTools.FieldRef<AutoTurret, bool> AuthDirty = AccessTools.FieldRefAccess<AutoTurret, bool>("authDirty");
        private static readonly AccessTools.FieldRef<AutoTurret, double> NextVis = AccessTools.FieldRefAccess<AutoTurret, double>("nextVisCheck");
        private static readonly AccessTools.FieldRef<AutoTurret, bool> Visible = AccessTools.FieldRefAccess<AutoTurret, bool>("targetVisible");
        /// By instance id: a destroyed entity has lost its `net` when it leaves.
        private static readonly Dictionary<int, uint> Ids = new Dictionary<int, uint>();

        public static void Arm(Harmony harmony)
        {
            var self = typeof(TurretTriggerTap);
            harmony.Patch(AccessTools.DeclaredMethod(typeof(TriggerBase), "OnEntityEnter"), postfix: new HarmonyMethod(self, nameof(Entered)));
            harmony.Patch(AccessTools.DeclaredMethod(typeof(TriggerBase), "OnEntityLeave"), postfix: new HarmonyMethod(self, nameof(Left)));
            harmony.Patch(AccessTools.DeclaredMethod(typeof(AutoTurret), "TargetTick"),
                prefix: new HarmonyMethod(self, nameof(BeforeLook)), postfix: new HarmonyMethod(self, nameof(AfterLook)));
            Debug.Log("[rsf-tap] turret triggers and looks armed");
        }

        private static void BeforeLook(AutoTurret __instance, out double __state) => __state = NextVis(__instance);

        // Its draw is Random.Range(0.2, 0.3) on a 0.2 s tick: which tick looks next hangs on it
        private static void AfterLook(AutoTurret __instance, double __state)
        {
            var next = NextVis(__instance);
            if (next == __state || !RandTap.OnMain || __instance.net == null) return;
            var bits = (ulong)BitConverter.DoubleToInt64Bits(next);
            RealReadTap.Record("AutoTurret.TargetTick", __instance.net.ID.Value, new[] { (uint)(bits >> 32), (uint)bits, Visible(__instance) ? 1u : 0u });
        }

        public static void Mark()
        {
            if (!RandTap.OnMain) return;
            foreach (var turret in BaseNetworkable.serverEntities.OfType<AutoTurret>())
            {
                if (turret.net == null || turret.targetTrigger == null) continue;
                var scan = (ulong)BitConverter.DoubleToInt64Bits(LastScan(turret));
                var rts = new List<uint> { (uint)(scan >> 32), (uint)scan, AuthDirty(turret) ? 1u : 0u, Id(turret.target) };
                if (turret.targetTrigger.entityContents != null) rts.AddRange(turret.targetTrigger.entityContents.Select(Id));
                RealReadTap.Record("AutoTurret.targetTrigger", turret.net.ID.Value, rts);
            }
        }

        private static void Entered(TriggerBase __instance, BaseEntity ent) => Write("TriggerBase.OnEntityEnter", __instance, ent);

        private static void Left(TriggerBase __instance, BaseEntity ent) => Write("TriggerBase.OnEntityLeave", __instance, ent);

        private static void Write(string site, TriggerBase trigger, BaseEntity ent)
        {
            if (!(trigger is TargetTrigger) || !RandTap.OnMain || ReferenceEquals(ent, null)) return;
            var turret = trigger.GetComponentInParent<AutoTurret>(true);
            if (turret == null || turret.net == null || turret.targetTrigger != trigger) return;
            RealReadTap.Record(site, turret.net.ID.Value, new[] { Id(ent) });
        }

        private static uint Id(BaseEntity ent)
        {
            if (ReferenceEquals(ent, null)) return 0;
            if (ent.net != null) return Ids[ent.GetInstanceID()] = (uint)ent.net.ID.Value;
            return Ids.TryGetValue(ent.GetInstanceID(), out var id) ? id : 0;
        }
    }
}
