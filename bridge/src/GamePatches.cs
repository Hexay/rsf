using System;
using UnityEngine;

namespace Rsf.Bridge
{
    /// <summary>
    /// Harmony patch bodies, one per hook bit. Patched only while a mod subscribes
    /// (see <see cref="HookTable"/>). These run inside game code: an exception escaping one
    /// would break the game method, so every body is wrapped and reports once.
    /// </summary>
    internal static unsafe class GamePatches
    {
        private static bool _reported;

        /// <summary>Postfix on <c>BasePlayer.PlayerInit(Network.Connection)</c>.</summary>
        public static void PlayerInitPostfix(Network.Connection c)
        {
            var host = Bridge.Host;
            if (host == null || c == null) return;
            try { host.PlayerConnected(c.userid, c.username ?? string.Empty); }
            catch (Exception ex) { ReportOnce(ex); }
        }

        /// <summary>Postfix on <c>BaseNetworkable.Spawn()</c>; overrides chain to it.</summary>
        public static void SpawnPostfix(BaseNetworkable __instance)
        {
            var host = Bridge.Host;
            if (host == null || __instance == null || __instance.net == null) return;
            try
            {
                var pos = __instance.transform.position;
                host.EntitySpawned(__instance.net.ID.Value, __instance.PrefabName ?? string.Empty, pos.x, pos.y, pos.z);
            }
            catch (Exception ex) { ReportOnce(ex); }
        }

        /// <summary>
        /// Prefix on <c>BaseCombatEntity.Hurt(HitInfo)</c>. <c>BasePlayer.Hurt</c> chains to it after
        /// its own adjustments, so players are covered. Returning false cancels the damage.
        /// </summary>
        public static bool HurtPrefix(BaseCombatEntity __instance, HitInfo info)
        {
            var host = Bridge.Host;
            if (host == null || info == null || __instance == null || __instance.net == null) return true;
            try
            {
                // Unity's == handles destroyed objects; ?. would not.
                var initiator = info.Initiator;
                var hasAttacker = initiator != null && initiator.net != null;
                DamageOutcomeRepr outcome;
                host.OnEntityTakeDamage(__instance.net.ID.Value, hasAttacker ? initiator.net.ID.Value : 0, hasAttacker ? 1u : 0u,
                    info.damageTypes.Total(), &outcome);
                if (outcome.Cancelled != 0) return false;
                if (outcome.Scale != 1f) info.damageTypes.ScaleAll(outcome.Scale);
            }
            catch (Exception ex) { ReportOnce(ex); }
            return true;
        }

        /// <summary>Postfix on <c>ServerMgr.Update</c>: the bridge's per-frame tick, always patched.</summary>
        public static void ServerUpdatePostfix()
        {
            try { Bridge.Tick(); }
            catch (Exception ex) { ReportOnce(ex); }
        }

        private static void ReportOnce(Exception ex)
        {
            if (_reported) return;
            _reported = true;
            Debug.LogError("[rsf] hook failed (further hook errors suppressed): " + ex);
        }
    }
}
