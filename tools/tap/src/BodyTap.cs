using System.Globalization;
using System.Text;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// PhysX inputs neither the save nor the packets hold, into rand.jsonl as clock records (f32 bits):
    /// body: a player's `eyes.bodyRotation` where vanilla reads it for a launch or a corpse, and for
    /// every player at each rsf.mark, {"t","tt","clock":"body","user","state":site,"q":[x,y,z,w]}.
    /// save_body: each dropped item, bag and corpse Rigidbody as `SaveRestore.Save` starts,
    /// {"clock":"save_body","ent","pos","q","v","w","on":sleeping} (the save keeps Euler angles only).
    /// Consumed by tools/replay clock_ticks.rs; see docs/server/PHYSX.md § Recorded inputs.
    /// </summary>
    internal static class BodyTap
    {
        public static void Arm(Harmony harmony)
        {
            var n = 0;
            void Patch(System.Type t, string name, string prefix, System.Type[] args = null)
            {
                var m = AccessTools.Method(t, name, args);
                if (m == null) { Debug.LogWarning($"[rsf-tap] body: {t.Name}.{name} missing"); return; }
                harmony.Patch(m, prefix: new HarmonyMethod(typeof(BodyTap), prefix));
                n++;
            }
            Patch(typeof(PlayerInventory), "GetDropVelocity", nameof(InventoryDropPrefix));
            Patch(typeof(BasePlayer), "GetDropVelocity", nameof(PlayerDropPrefix));
            Patch(typeof(BasePlayer), "CreateCorpse", nameof(CorpsePrefix));
            Patch(typeof(SaveRestore), "Save", nameof(SavePrefix), new[] { typeof(bool) });
            Debug.Log($"[rsf-tap] body: {n} methods patched");
        }

        private static void InventoryDropPrefix(PlayerInventory __instance) => Body(__instance?.GetBaseEntity() as BasePlayer, "PlayerInventory.GetDropVelocity");

        private static void PlayerDropPrefix(BasePlayer __instance) => Body(__instance, "BasePlayer.GetDropVelocity");

        private static void CorpsePrefix(BasePlayer __instance) => Body(__instance, "BasePlayer.CreateCorpse");

        /// Every player's body facing, at a window marker (rsf.mark).
        public static void Mark()
        {
            if (!RandTap.OnMain) return;
            foreach (var p in BasePlayer.activePlayerList) Body(p, "mark");
            foreach (var p in BasePlayer.sleepingPlayerList) Body(p, "mark");
        }

        private static void Body(BasePlayer p, string site)
        {
            if (!RandTap.OnMain || p == null || p.eyes == null || p.IsNpc) return;
            RandTap.Write(new StringBuilder(160).Append(ClockTap.Head()).Append(",\"clock\":\"body\",\"user\":")
                .Append(((ulong)p.userID).ToString(CultureInfo.InvariantCulture)).Append(",\"state\":\"").Append(site)
                .Append("\",\"q\":").Append(Q(p.eyes.bodyRotation)).Append('}').ToString());
        }

        private static void SavePrefix()
        {
            if (!RandTap.OnMain) return;
            foreach (var n in BaseNetworkable.serverEntities)
            {
                if (!(n is BaseCorpse || n is DroppedItemContainer || n is WorldItem) || n.net == null) continue;
                var rb = n.GetComponent<Rigidbody>();
                if (rb == null || rb.isKinematic) continue;
                var tf = n.transform;
                RandTap.Write(new StringBuilder(260).Append(ClockTap.Head()).Append(",\"clock\":\"save_body\",\"ent\":")
                    .Append(n.net.ID.Value.ToString(CultureInfo.InvariantCulture))
                    .Append(",\"pos\":").Append(V(tf.localPosition)).Append(",\"q\":").Append(Q(tf.localRotation))
                    .Append(",\"v\":").Append(V(rb.linearVelocity)).Append(",\"w\":").Append(V(rb.angularVelocity))
                    .Append(",\"on\":").Append(rb.IsSleeping() ? "true" : "false").Append('}').ToString());
            }
        }

        private static string B(float f) => ((uint)System.BitConverter.SingleToInt32Bits(f)).ToString(CultureInfo.InvariantCulture);

        private static string V(Vector3 v) => $"[{B(v.x)},{B(v.y)},{B(v.z)}]";

        private static string Q(Quaternion q) => $"[{B(q.x)},{B(q.y)},{B(q.z)},{B(q.w)}]";
    }
}
