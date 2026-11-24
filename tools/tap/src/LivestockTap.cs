using System.Globalization;
using System.Linq;
using HarmonyLib;
using Rust.Ai.Gen2;

namespace Rsf.Tap
{
    /// <summary>
    /// livestock_cond at a mark: every LivestockAnimal (dead too), in net id order, with
    /// `conditionUnsentHealth` (unsaved: the condition tick's unsent health step) as f32 bits and
    /// `DecayStarted` (saved: a cross-check). Consumed by tools/replay clock_ticks/livestock.rs.
    /// </summary>
    internal static class LivestockTap
    {
        private static readonly AccessTools.FieldRef<LivestockAnimal, float> Unsent =
            AccessTools.FieldRefAccess<LivestockAnimal, float>("conditionUnsentHealth");

        public static void Mark(string label)
        {
            if (!RandTap.OnMain) return;
            var animals = BaseNetworkable.serverEntities.OfType<LivestockAnimal>().Where(a => a.net != null).OrderBy(a => a.net.ID.Value);
            foreach (var a in animals)
            {
                var sb = new System.Text.StringBuilder(160).Append(ClockTap.Head());
                sb.Append(",\"clock\":\"livestock_cond\",\"label\":");
                ProbeValue.Str(sb, label);
                sb.Append(",\"ent\":").Append(a.net.ID.Value.ToString(CultureInfo.InvariantCulture)).Bits("unsent", Unsent(a))
                    .Append(",\"decay\":").Append(a.DecayStarted ? "true" : "false").Append('}');
                RandTap.Write(sb.ToString());
            }
        }
    }
}
