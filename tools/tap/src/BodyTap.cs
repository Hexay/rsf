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
    /// launch: each dropped item, bag and player corpse as its spawn returns (velocities set, a corpse's
    /// OnKilled push still to come), {"clock":"launch","ent","item":itemid or 0,"pos","q","v","w","max":mass}: its uid
    /// and spawn time even when no client saw it spawn. Both carry `"rid"`, the PhysX RigidSim ID
    /// (a dynamic pair's body order: docs/archive/physx/physx-stage11.md).
    /// Consumed by tools/replay clock_ticks.rs; see docs/server/PHYSX.md § Recorded inputs.
    /// </summary>
    internal static class BodyTap
    {
        public static void Arm(Harmony harmony)
        {
            var n = 0;
            void Patch(System.Type t, string name, string prefix, System.Type[] args = null, string postfix = null)
            {
                var m = AccessTools.Method(t, name, args);
                if (m == null) { Debug.LogWarning($"[rsf-tap] body: {t.Name}.{name} missing"); return; }
                harmony.Patch(m, prefix: prefix == null ? null : new HarmonyMethod(typeof(BodyTap), prefix),
                    postfix: postfix == null ? null : new HarmonyMethod(typeof(BodyTap), postfix));
                n++;
            }
            Patch(typeof(PlayerInventory), "GetDropVelocity", nameof(InventoryDropPrefix));
            Patch(typeof(BasePlayer), "GetDropVelocity", nameof(PlayerDropPrefix));
            Patch(typeof(BasePlayer), "CreateCorpse", nameof(CorpsePrefix), postfix: nameof(LaunchPostfix));
            Patch(typeof(SaveRestore), "Save", nameof(SavePrefix), new[] { typeof(bool) });
            Patch(typeof(Item), "Drop", null, new[] { typeof(Vector3), typeof(Vector3), typeof(Quaternion) }, nameof(LaunchPostfix));
            Patch(typeof(ItemContainer), "Drop", null, new[] { typeof(string), typeof(Vector3), typeof(Quaternion), typeof(float) }, nameof(LaunchPostfix));
            Patch(typeof(ItemContainer), "Drop", null, new[] { typeof(string), typeof(Vector3), typeof(Quaternion), typeof(ItemContainer[]) }, nameof(LaunchPostfix));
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

        private static void LaunchPostfix(object __result)
        {
            if (!RandTap.OnMain || !(__result is BaseEntity n) || n.net == null) return;
            var rb = n.GetComponent<Rigidbody>();
            if (rb == null) return;
            var item = (n as WorldItem)?.item?.info?.itemid ?? 0;
            var tf = n.transform;
            RandTap.Write(new StringBuilder(260).Append(ClockTap.Head()).Append(",\"clock\":\"launch\",\"ent\":")
                .Append(n.net.ID.Value.ToString(CultureInfo.InvariantCulture))
                .Append(",\"item\":").Append(item.ToString(CultureInfo.InvariantCulture))
                .Append(",\"pos\":").Append(V(tf.position)).Append(",\"q\":").Append(Q(tf.rotation))
                .Append(",\"v\":").Append(V(rb.linearVelocity)).Append(",\"w\":").Append(V(rb.angularVelocity))
                .Append(",\"max\":").Append(B(rb.mass)).Append(Rid(rb)).Append('}').ToString());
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
                    .Append(",\"on\":").Append(rb.IsSleeping() ? "true" : "false").Append(Rid(rb)).Append('}').ToString());
            }
        }

        /// `,"rid":n`: the body's PhysX RigidSim ID (tools/truth/src/PxIds.cs), or nothing if unread.
        private static string Rid(Rigidbody rb)
        {
            var r = Rsf.Truth.PxIds.Rid(rb);
            return r < 0 ? "" : ",\"rid\":" + r.ToString(CultureInfo.InvariantCulture);
        }

        private static string B(float f) => ((uint)System.BitConverter.SingleToInt32Bits(f)).ToString(CultureInfo.InvariantCulture);

        private static string V(Vector3 v) => $"[{B(v.x)},{B(v.y)},{B(v.z)}]";

        private static string Q(Quaternion q) => $"[{B(q.x)},{B(q.y)},{B(q.z)},{B(q.w)}]";
    }
}
