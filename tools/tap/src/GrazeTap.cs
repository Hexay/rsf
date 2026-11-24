using System.Globalization;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// overgraze_cell at a mark: every `OvergrazedArea.GrazedCells` entry (static, never saved), in
    /// enumeration order: `cell` [x, z], `count`, `last` = the Time.time its LastGrazed TimeSince holds
    /// (f32 bits). Consumed by tools/replay clock_ticks/graze.rs.
    /// </summary>
    internal static class GrazeTap
    {
        private static readonly AccessTools.StructFieldRef<TimeSince, float> SinceTime = AccessTools.StructFieldRefAccess<TimeSince, float>("time");

        public static void Mark(string label)
        {
            if (!RandTap.OnMain) return;
            foreach (var kv in OvergrazedArea.GrazedCells)
            {
                var since = kv.Value.LastGrazed;
                var sb = new System.Text.StringBuilder(160).Append(ClockTap.Head()).Append(",\"clock\":\"overgraze_cell\",\"label\":");
                ProbeValue.Str(sb, label);
                sb.Append(",\"cell\":[").Append(kv.Key.x.ToString(CultureInfo.InvariantCulture)).Append(',')
                    .Append(kv.Key.y.ToString(CultureInfo.InvariantCulture)).Append("],\"count\":")
                    .Append(kv.Value.Count.ToString(CultureInfo.InvariantCulture)).Bits("last", SinceTime(ref since)).Append('}');
                RandTap.Write(sb.ToString());
            }
        }
    }
}
