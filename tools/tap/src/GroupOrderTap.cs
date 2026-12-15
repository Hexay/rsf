using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text;
using HarmonyLib;
using Network;
using Network.Visibility;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// Network groups' member order (Group.networkables, a ListHashSet: its slot order is join/swap-remove history no
    /// .sav keeps). As `SaveRestore.Save` starts and at an `rsf.mark start…` (before its mark line), per group with members:
    /// {"t","tt","clock":"group_order","group":ID,"ids":[networkables' net ids in slot order],
    /// "members":[[prefabID, world position x/y/z f32 bits] per id]} (rsf_server entity::group_pins::seed_order).
    /// No connection is subscribed at a capture's start, so no per-connection SnapshotQueue state exists then.
    /// </summary>
    internal static class GroupOrderTap
    {
        public static void Arm(Harmony harmony)
        {
            var save = AccessTools.Method(typeof(SaveRestore), "Save", new[] { typeof(bool) });
            if (save == null) { Debug.LogWarning("[rsf-tap] group order: SaveRestore.Save missing"); return; }
            harmony.Patch(save, prefix: new HarmonyMethod(typeof(GroupOrderTap), nameof(SavePrefix)));
        }

        private static void SavePrefix() => Dump();

        public static void Mark(string label)
        {
            if (label.StartsWith("start", System.StringComparison.Ordinal)) Dump();
        }

        private static void Dump()
        {
            if (!RandTap.OnMain) return;
            var groups = new HashSet<Group>();
            foreach (var e in BaseNetworkable.serverEntities)
                if (e?.net?.group != null) groups.Add(e.net.group);
            var n = 0;
            foreach (var g in groups.OrderBy(g => g.ID))
            {
                if (g.networkables == null || g.networkables.Count == 0) continue;
                var sb = new StringBuilder(64 + 8 * g.networkables.Count).Append(ClockTap.Head()).Append(",\"clock\":\"group_order\",\"group\":")
                    .Append(g.ID.ToString(CultureInfo.InvariantCulture)).Append(",\"ids\":[");
                for (var i = 0; i < g.networkables.Count; i++)
                {
                    if (i > 0) sb.Append(',');
                    sb.Append((g.networkables[i]?.ID.Value ?? 0UL).ToString(CultureInfo.InvariantCulture));
                }
                sb.Append("],\"members\":[");
                for (var i = 0; i < g.networkables.Count; i++)
                {
                    var id = g.networkables[i]?.ID ?? default;
                    var e = BaseNetworkable.serverEntities.Find(id);
                    var p = e != null ? e.transform.position : Vector3.zero;
                    sb.Append(i > 0 ? ",[" : "[").Append((e?.prefabID ?? 0u).ToString(CultureInfo.InvariantCulture))
                        .Append(',').Append(B(p.x)).Append(',').Append(B(p.y)).Append(',').Append(B(p.z)).Append(']');
                }
                ClockTap.End(sb.Append(']'));
                n++;
            }
            Debug.Log($"[rsf-tap] group order: {n} groups");
        }

        private static string B(float f) => ((uint)System.BitConverter.SingleToInt32Bits(f)).ToString(CultureInfo.InvariantCulture);
    }
}
