using System;
using System.Reflection;
using HarmonyLib;

namespace Rsf.Tap
{
    /// <summary>
    /// The loaded save's post-load work botfarm waits out before its first window
    /// (docs/net/BOTFARM-RUN.md § What one run does): ElectricGenerator.PostServerLoad's
    /// `ForcePuzzleReset` (4 s; DoReset kills/respawns puzzle entities and oilrig RHIBs in place),
    /// the `PuzzleReset.RespawnGroups` it queues 1 s later, the respawned RHIBs' `LootFill.DelayFill`
    /// (5 s after their spawn), and restored ground vehicles (cars, bikes) still rolling to rest.
    /// </summary>
    internal static class PostLoad
    {
        private static readonly MethodInfo ForceReset = AccessTools.Method(typeof(ElectricGenerator), "ForcePuzzleReset");
        private static readonly MethodInfo Respawn = AccessTools.Method(typeof(PuzzleReset), "RespawnGroups");
        private static readonly MethodInfo Fill = AccessTools.Method(typeof(LootFill), "DelayFill");

        /// `pending <total> (resets r, respawns s, fills f, vehicles v)`.
        public static string Pending()
        {
            int resets = 0, respawns = 0, fills = 0, cars = 0;
            foreach (var e in BaseNetworkable.serverEntities)
            {
                if (e is ElectricGenerator g && Queued(g, ForceReset)) resets++;
                else if (e is RHIB r && r.GetComponent<LootFill>() is LootFill f && Queued(f, Fill)) fills++;
                else if (e is GroundVehicle c && c.rigidBody != null && !c.rigidBody.isKinematic && !c.rigidBody.IsSleeping()) cars++;
            }
            foreach (var p in PuzzleReset.AllResets)
                if (p != null && Queued(p, Respawn)) respawns++;
            return $"pending {resets + respawns + fills + cars} (resets {resets}, respawns {respawns}, fills {fills}, vehicles {cars})";
        }

        // InvokeAction equality is delegate equality: a fresh delegate over (target, method) matches.
        private static bool Queued(FacepunchBehaviour b, MethodInfo m) =>
            b.IsInvoking((Action)Delegate.CreateDelegate(typeof(Action), b, m));
    }
}
