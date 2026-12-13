using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// The realtimes RelationshipManager reads after ClockTap's `relations` record and
    /// SaveClockTap's `save_rt` (a few ulps later), into rand.jsonl. seen: each
    /// UpdateAcquaintancesFor's `lastSeenTime` writes, {"clock":"seen","user","pairs":[[other,bits]]};
    /// set_seen: a SetSeen's write, {"clock":"set_seen","user","other","rt"}; save_seen: a disk
    /// save's realtime per `ToProto` in serialization order, {"clock":"save_seen","ent","rts":[bits]};
    /// send_seen: the same for a SendRelationshipsFor (CLIENT_RecieveLocalRelationships), {"clock":"send_seen","user","rts"}
    /// (not consumed yet: data/tracked/clocks5-hunt-s1-tt.toml).
    /// Consumed by tools/replay clock_ticks.rs (rsf_server::notify::contacts_clock).
    /// </summary>
    internal static class SeenClockTap
    {
        private static List<uint> _saveReads;

        public static void Arm(Harmony harmony)
        {
            var rm = typeof(RelationshipManager);
            harmony.Patch(AccessTools.Method(rm, "UpdateAcquaintancesFor"),
                prefix: new HarmonyMethod(typeof(SeenClockTap), nameof(UpdatePrefix)), postfix: new HarmonyMethod(typeof(SeenClockTap), nameof(UpdatePostfix)));
            harmony.Patch(AccessTools.Method(rm, "SetSeen"), postfix: new HarmonyMethod(typeof(SeenClockTap), nameof(SetSeenPostfix)));
            harmony.Patch(AccessTools.Method(rm, "Save"),
                prefix: new HarmonyMethod(typeof(SeenClockTap), nameof(SavePrefix)), postfix: new HarmonyMethod(typeof(SeenClockTap), nameof(SavePostfix)));
            harmony.Patch(AccessTools.Method(rm, "SendRelationshipsFor"),
                prefix: new HarmonyMethod(typeof(SeenClockTap), nameof(SendPrefix)), postfix: new HarmonyMethod(typeof(SeenClockTap), nameof(SendPostfix)));
            harmony.Patch(AccessTools.Method(typeof(RelationshipManager.PlayerRelationshipInfo), "ToProto"),
                transpiler: new HarmonyMethod(typeof(SeenClockTap), nameof(ToProtoTranspiler)));
            Debug.Log("[rsf-tap] seen clocks: 5 methods patched");
        }

        private static string Bits(float v) => ((uint)System.BitConverter.SingleToInt32Bits(v)).ToString(CultureInfo.InvariantCulture);

        private static string Id(ulong v) => v.ToString(CultureInfo.InvariantCulture);

        private static Dictionary<ulong, RelationshipManager.PlayerRelationshipInfo> Relations(RelationshipManager rm, ulong owner) =>
            rm != null && rm.relationships.TryGetValue(owner, out var r) ? r.relations : null;

        private static void UpdatePrefix(out float __state) => __state = Time.realtimeSinceStartup;

        /// Relations written by this run: realtime only grows, so lastSeenTime ≥ the run's start.
        private static void UpdatePostfix(RelationshipManager __instance, BasePlayer player, float __state)
        {
            if (!RandTap.OnMain || player == null) return;
            var rel = Relations(__instance, player.userID.Get());
            if (rel == null) return;
            var pairs = rel.Where(kv => kv.Value.lastSeenTime >= __state).Select(kv => "[" + Id(kv.Key) + "," + Bits(kv.Value.lastSeenTime) + "]");
            RandTap.Write(new StringBuilder(160).Append(ClockTap.Head()).Append(",\"clock\":\"seen\",\"user\":").Append(Id(player.userID.Get()))
                .Append(",\"pairs\":[").Append(string.Join(",", pairs)).Append("]}").ToString());
        }

        private static void SetSeenPostfix(RelationshipManager __instance, BasePlayer player, BasePlayer otherPlayer)
        {
            if (!RandTap.OnMain || player == null || otherPlayer == null) return;
            var rel = Relations(__instance, player.userID.Get());
            if (rel == null || !rel.TryGetValue(otherPlayer.userID.Get(), out var r) || r.type == 0) return;
            RandTap.Write(new StringBuilder(160).Append(ClockTap.Head()).Append(",\"clock\":\"set_seen\",\"user\":").Append(Id(player.userID.Get()))
                .Append(",\"other\":").Append(Id(otherPlayer.userID.Get())).Append(",\"rt\":").Append(Bits(r.lastSeenTime)).Append('}').ToString());
        }

        private static void SavePrefix(BaseNetworkable.SaveInfo info) => _saveReads = info.forDisk && RandTap.OnMain ? new List<uint>() : null;

        private static void SavePostfix(RelationshipManager __instance)
        {
            var reads = _saveReads;
            _saveReads = null;
            if (reads == null || __instance?.net == null) return;
            RandTap.Write(new StringBuilder(64 + 11 * reads.Count).Append(ClockTap.Head()).Append(",\"clock\":\"save_seen\",\"ent\":")
                .Append(Id(__instance.net.ID.Value)).Append(",\"rts\":[")
                .Append(string.Join(",", reads.Select(r => r.ToString(CultureInfo.InvariantCulture)))).Append("]}").ToString());
        }

        private static void SendPrefix() => _saveReads = RandTap.OnMain ? new List<uint>() : null;

        private static void SendPostfix(BasePlayer player)
        {
            var reads = _saveReads;
            _saveReads = null;
            if (reads == null || player == null) return;
            RandTap.Write(new StringBuilder(64 + 11 * reads.Count).Append(ClockTap.Head()).Append(",\"clock\":\"send_seen\",\"user\":")
                .Append(Id(player.userID.Get())).Append(",\"rts\":[")
                .Append(string.Join(",", reads.Select(r => r.ToString(CultureInfo.InvariantCulture)))).Append("]}").ToString());
        }

        /// `ToProto`'s `realtimeSinceStartup` read, recorded while a disk save or a SendRelationshipsFor runs.
        public static float SaveRead()
        {
            var rt = Time.realtimeSinceStartup;
            _saveReads?.Add((uint)System.BitConverter.SingleToInt32Bits(rt));
            return rt;
        }

        private static IEnumerable<CodeInstruction> ToProtoTranspiler(IEnumerable<CodeInstruction> code)
        {
            var read = AccessTools.PropertyGetter(typeof(Time), nameof(Time.realtimeSinceStartup));
            var ours = AccessTools.Method(typeof(SeenClockTap), nameof(SaveRead));
            foreach (var c in code)
            {
                if (c.Calls(read)) c.operand = ours;
                yield return c;
            }
        }
    }
}
