using System;
using System.Globalization;
using System.Text;

namespace Rsf.Tap
{
    /// <summary>
    /// Server occlusion state the save does not hold, into rand.jsonl at each rsf.mark: per player,
    /// {"t","tt","clock":"occl_seen","user","pairs":[[other's userID, lastPlayerVisibility time as f32 bits]...]}.
    /// The record's tt is the mark's Time.time, so tt − time is the age OcclusionGetRecentlySeen reads.
    /// A window replay otherwise starts every player with nothing seen, and sends each joiner the
    /// occlusion snapshots vanilla skips (out/clocks/ready-frame-check.txt, occlusion join duplicate).
    /// </summary>
    internal static class OcclusionSeenTap
    {
        private static readonly bool On = Environment.GetEnvironmentVariable("RSF_TAP_OCCLSEEN") == "1";

        /// RSF_TAP_OCCLSEEN=1 only, until a det A/B clears it for the default capture.
        public static void Mark()
        {
            if (!On || !RandTap.OnMain) return;
            foreach (var p in BasePlayer.activePlayerList) Write(p);
            foreach (var p in BasePlayer.sleepingPlayerList) Write(p);
        }

        private static void Write(BasePlayer p)
        {
            if (p == null || p.IsNpc || p.lastPlayerVisibility == null) return;
            var sb = new StringBuilder(160).Append(ClockTap.Head()).Append(",\"clock\":\"occl_seen\",\"user\":")
                .Append(((ulong)p.userID).ToString(CultureInfo.InvariantCulture)).Append(",\"pairs\":[");
            var first = true;
            foreach (var kv in p.lastPlayerVisibility)
            {
                // keyed by net id; the replay remaps net ids, so name the other player by userID
                if (!(BaseNetworkable.serverEntities.Find(new NetworkableId(kv.Key)) is BasePlayer o)) continue;
                if (!first) sb.Append(',');
                first = false;
                sb.Append('[').Append(((ulong)o.userID).ToString(CultureInfo.InvariantCulture)).Append(',')
                    .Append(((uint)BitConverter.SingleToInt32Bits(kv.Value)).ToString(CultureInfo.InvariantCulture)).Append(']');
            }
            RandTap.Write(sb.Append("]}").ToString());
        }
    }
}
