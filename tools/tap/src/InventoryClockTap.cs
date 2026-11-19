using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// inventory: each run of a player's `BasePlayer.InventoryUpdate` invoke (its repeat is
    /// `0.1 × Random.Range(0.99, 1.01)` per wake), dead or disconnected included, into rand.jsonl:
    /// {"t","tt","clock":"inventory","user"}. Consumed by tools/replay clock_ticks.rs
    /// (rsf_server::entity::inventory).
    /// </summary>
    internal static class InventoryClockTap
    {
        public static void Arm(Harmony harmony)
        {
            var m = AccessTools.Method(typeof(BasePlayer), "InventoryUpdate");
            if (m == null) { Debug.LogWarning("[rsf-tap] clock site missing: BasePlayer.InventoryUpdate"); return; }
            harmony.Patch(m, prefix: new HarmonyMethod(typeof(InventoryClockTap), nameof(Prefix)));
            Debug.Log("[rsf-tap] inventory clock: 1 method patched");
        }

        private static void Prefix(BasePlayer __instance)
        {
            if (!RandTap.OnMain || __instance == null) return;
            ClockTap.End(ClockTap.Begin("inventory", "user", (ulong)__instance.userID));
        }
    }
}
