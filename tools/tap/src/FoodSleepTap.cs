using System;
using System.Collections.Generic;
using System.Globalization;
using System.Text;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// food_immobile: `NpcFoodManager.IsFoodImmobile(entity)` as SenseComponent.TickFoodDetection
    /// reads it ({"clock":"food_immobile","ent","on"}, stamped Time.time): each entity's first read and
    /// each flip (a fresh corpse's rigidbody going to sleep), and every read entity's last value at a
    /// window marker. Ours' food detection reads it on window replays (rsf_server animal brain detect).
    /// </summary>
    internal static class FoodSleepTap
    {
        private static readonly Dictionary<ulong, bool> Last = new Dictionary<ulong, bool>();

        public static void Arm(Harmony harmony)
        {
            var m = AccessTools.Method(typeof(NpcFoodManager), "IsFoodImmobile");
            if (m == null) { Debug.LogWarning("[rsf-tap] clock site missing: NpcFoodManager.IsFoodImmobile"); return; }
            harmony.Patch(m, postfix: new HarmonyMethod(typeof(FoodSleepTap), nameof(Postfix)));
        }

        private static void Postfix(BaseEntity entity, bool __result)
        {
            if (!RandTap.OnMain || entity?.net == null) return;
            var id = entity.net.ID.Value;
            if (Last.TryGetValue(id, out var was) && was == __result) return;
            Last[id] = __result;
            Write(id, __result);
        }

        /// Every read entity's last value at a window marker (rsf.mark); destroyed ones are dropped.
        public static void Mark()
        {
            if (!RandTap.OnMain) return;
            var gone = new List<ulong>();
            foreach (var kv in Last)
            {
                if (BaseNetworkable.serverEntities.Find(new NetworkableId(kv.Key)) == null) gone.Add(kv.Key);
                else Write(kv.Key, kv.Value, "mark");
            }
            foreach (var id in gone) Last.Remove(id);
        }

        private static void Write(ulong id, bool on, string state = null)
        {
            RandTap.Write(new StringBuilder(160).Append("{\"t\":").Append(RandTap.Now())
                .Append(",\"tt\":").Append(((uint)BitConverter.SingleToInt32Bits(Time.time)).ToString(CultureInfo.InvariantCulture))
                .Append(",\"clock\":\"food_immobile\",\"ent\":").Append(id.ToString(CultureInfo.InvariantCulture))
                .Append(",\"on\":").Append(on ? "true" : "false").Append(state != null ? ",\"state\":\"" + state + "\"}" : "}").ToString());
        }
    }
}
