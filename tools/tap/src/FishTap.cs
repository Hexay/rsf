using System.Globalization;
using System.Linq;
using HarmonyLib;

namespace Rsf.Tap
{
    /// <summary>
    /// fish_order at a mark: `FishLookup.AvailableFish` (static, unsaved: every LoadFish shuffles it in place) as itemids
    /// in array order, `last` the Time.time `lastShuffle` holds (f32 bits). Nothing before the first LoadFish.
    /// Consumed by tools/replay clock_ticks/fish.rs.
    /// </summary>
    internal static class FishTap
    {
        private static readonly AccessTools.FieldRef<ItemModFishable[]> Available =
            AccessTools.StaticFieldRefAccess<ItemModFishable[]>(AccessTools.Field(typeof(FishLookup), "AvailableFish"));
        private static readonly AccessTools.FieldRef<TimeSince> LastShuffle =
            AccessTools.StaticFieldRefAccess<TimeSince>(AccessTools.Field(typeof(FishLookup), "lastShuffle"));
        private static readonly AccessTools.StructFieldRef<TimeSince, float> SinceTime = AccessTools.StructFieldRefAccess<TimeSince, float>("time");

        public static void Mark(string label)
        {
            if (!RandTap.OnMain || Available() == null) return;
            var ids = Available().Select(f => f.GetComponent<ItemDefinition>().itemid.ToString(CultureInfo.InvariantCulture));
            var sb = new System.Text.StringBuilder(512).Append(ClockTap.Head()).Append(",\"clock\":\"fish_order\",\"label\":");
            ProbeValue.Str(sb, label);
            sb.Append(",\"fish\":[").Append(string.Join(",", ids)).Append(']').Bits("last", SinceTime(ref LastShuffle())).Append('}');
            RandTap.Write(sb.ToString());
        }
    }
}
