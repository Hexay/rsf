using System;
using System.Collections;
using System.Collections.Generic;
using System.Linq;
using HarmonyLib;
using Network;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// RSF_TAP_OCCL=1: for a player whose Ready was handled this frame (and the next two), logs
    /// what its server occlusion sees: (a) OcclusionSubscribedTo's additions to its OcclusionGroup,
    /// (b) its group and each member's lastSeen status as GatherPairs starts, (c) the found pairs
    /// OcclusionGatherFoundPairsToSend queues for it. Ours sends a joiner occlusion snapshots in its
    /// join frame that vanilla never does (out/clocks/ready-frame-check.txt); this names the step.
    /// </summary>
    internal static class OcclusionTap
    {
        private const int Frames = 3;
        private static Dictionary<BasePlayer, int> _watch;

        public static void Arm(Harmony h)
        {
            if (Environment.GetEnvironmentVariable("RSF_TAP_OCCL") != "1") return;
            _watch = new Dictionary<BasePlayer, int>();
            h.Patch(AccessTools.Method(typeof(ServerMgr), "ClientReady"), postfix: new HarmonyMethod(typeof(OcclusionTap), nameof(Ready)));
            h.Patch(AccessTools.Method(typeof(BaseNetworkable), nameof(BaseNetworkable.OcclusionSubscribedTo)),
                prefix: new HarmonyMethod(typeof(OcclusionTap), nameof(PreSubscribed)), postfix: new HarmonyMethod(typeof(OcclusionTap), nameof(Subscribed)));
            h.Patch(AccessTools.Method(typeof(BasePlayer), "GatherPairs"), prefix: new HarmonyMethod(typeof(OcclusionTap), nameof(Gather)));
            h.Patch(AccessTools.Method(typeof(BasePlayer), "OcclusionGatherFoundPairsToSend"), postfix: new HarmonyMethod(typeof(OcclusionTap), nameof(Found)));
        }

        private static void Log(string what) => Debug.Log($"[rsf-tap] occl f{Time.frameCount} t={Time.time:R} {what}");

        private static bool Watched(BaseNetworkable p)
        {
            if (!(p is BasePlayer bp) || !_watch.TryGetValue(bp, out var until)) return false;
            if (Time.frameCount <= until) return true;
            _watch.Remove(bp);
            return false;
        }

        private static string Id(BaseNetworkable e) => e == null || e.net == null ? "-" : e.net.ID.Value.ToString();

        private static string Group(BaseNetworkable p) =>
            p.OcclusionGroup == null ? "null" : $"{p.OcclusionGroup.Count}[{string.Join(",", p.OcclusionGroup.Select(Id))}]";

        private static void Ready(Message packet)
        {
            if (!(packet?.connection?.player is BasePlayer p)) return;
            _watch[p] = Time.frameCount + Frames - 1;
            Log($"ready player={Id(p)} connected={p.IsConnected} receiving={p.IsReceivingSnapshot} sleeping={p.IsSleeping()} group={Group(p)}");
        }

        private static void PreSubscribed(BaseNetworkable __instance, ref int __state) =>
            __state = __instance.OcclusionGroup?.Count ?? -1;

        /// (a)
        private static void Subscribed(BaseNetworkable __instance, Network.Visibility.Group group, int __state)
        {
            if (!Watched(__instance)) return;
            Log($"a subscribed player={Id(__instance)} netgroup={group?.ID} before={__state} after={Group(__instance)}");
        }

        /// (b) Gotcha: no span parameters (Harmony cannot box `ReadOnlySpan`); the watched joiners are read directly.
        private static void Gather()
        {
            foreach (var p in _watch.Keys.ToList())
            {
                if (!Watched(p)) continue;
                var seen = p.OcclusionGroup == null ? "" : string.Join(",", p.OcclusionGroup.OfType<BasePlayer>().Where(o => o != p)
                    .Select(o => $"{Id(o)}:{Seen(p, o)}"));
                Log($"b gather player={Id(p)} spectating={p.IsSpectating()} subgrid={p.SubGrid.Equals(default(ServerOcclusion.SubGrid))} group={Group(p)} seen=[{seen}]");
            }
        }

        /// `OcclusionGetRecentlySeen`'s status with the pass's `networkTime` (`Time.time`).
        private static string Seen(BasePlayer to, BasePlayer from)
        {
            if (!to.lastPlayerVisibility.TryGetValue(from.net.ID.Value, out var at)) return "none";
            return Time.time - at < ServerOcclusion.OcclusionPollRate ? "valid" : "expired";
        }

        /// (c) `toSendPairs`: `BufferList<(BaseEntity, BasePlayer)>`.
        private static void Found(IEnumerable toSendPairs)
        {
            if (_watch.Count == 0) return;
            foreach (var o in toSendPairs)
            {
                var (from, to) = ((BaseEntity, BasePlayer))o;
                if (Watched(to)) Log($"c send from={Id(from)} to={Id(to)}");
            }
        }
    }
}
