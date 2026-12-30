using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Reflection;
using System.Reflection.Emit;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// The realtimeSinceStartup reads of calls whose result a client or a save sees, in read order, into
    /// rand.jsonl beside ClockTap's records: {"t","tt","clock":"real_read","user","state":"Type.Method","rts":[bits]}
    /// per call that read. BasePlayer.TeamUpdate's teamLifetime (user = the receiver),
    /// RelationshipManager.CreateTeam (user 0), SleepingBag.SetBagTimer and GetUnlockSeconds (user = the player).
    /// BasePlayer.LifeStoryStart's one read is Epoch.Current: `rts` holds the uint timeBorn itself (user = the player, no NPCs).
    /// ClanUtility.Timestamp's milliseconds (user 0): `rts` holds the high and the low half.
    /// At a mark, each team's unsaved teamStartTime: {…,"ent":team id,"state":"PlayerTeam.teamStartTime","rt"}.
    /// Consumed by rsf_server::clocks::reads.
    /// </summary>
    internal static class RealReadTap
    {
        private static List<uint> _reads;

        public static void Arm(Harmony harmony)
        {
            var self = typeof(RealReadTap);
            var reads = new HarmonyMethod(self, nameof(ReadTranspiler));
            var open = new HarmonyMethod(self, nameof(Open));
            harmony.Patch(TeamUpdate, transpiler: new HarmonyMethod(self, nameof(TeamTranspiler)));
            foreach (var m in AccessTools.GetDeclaredMethods(typeof(RelationshipManager)).Where(m => m.Name == "CreateTeam"))
                harmony.Patch(m, postfix: new HarmonyMethod(self, nameof(CreatePostfix)));
            harmony.Patch(SetBagTimer, prefix: open, postfix: new HarmonyMethod(self, nameof(TimerPostfix)), transpiler: reads);
            harmony.Patch(GetUnlockSeconds, prefix: open, postfix: new HarmonyMethod(self, nameof(UnlockPostfix)), transpiler: reads);
            harmony.Patch(UnlockSeconds, transpiler: reads);
            harmony.Patch(LifeStoryStart, postfix: new HarmonyMethod(self, nameof(LifePostfix)));
            harmony.Patch(ClanTimestamp, postfix: new HarmonyMethod(self, nameof(ClanPostfix)));
            Debug.Log("[rsf-tap] realtime reads armed");
        }

        internal static MethodInfo TeamUpdate => AccessTools.Method(typeof(BasePlayer), "TeamUpdate", new[] { typeof(bool) });
        internal static MethodInfo SetBagTimer => AccessTools.Method(typeof(SleepingBag), "SetBagTimer");
        internal static MethodInfo GetUnlockSeconds => AccessTools.Method(typeof(SleepingBag), "GetUnlockSeconds");
        internal static MethodInfo UnlockSeconds => AccessTools.PropertyGetter(typeof(SleepingBag), "unlockSeconds");

        internal static MethodInfo LifeStoryStart => AccessTools.Method(typeof(BasePlayer), "LifeStoryStart");

        internal static MethodInfo ClanTimestamp => AccessTools.Method(typeof(ClanUtility), nameof(ClanUtility.Timestamp));

        private static void ClanPostfix(long __result)
        {
            if (RandTap.OnMain) Record("ClanUtility.Timestamp", 0, new[] { (uint)(__result >> 32), (uint)__result });
        }

        private static void LifePostfix(BasePlayer __instance)
        {
            if (RandTap.OnMain && !__instance.IsNpc)
                Record("BasePlayer.LifeStoryStart", __instance.userID.Get(), new[] { __instance.lifeStory.timeBorn });
        }

        /// Every live team at a mark (static state no save holds).
        public static void Mark()
        {
            var teams = RelationshipManager.ServerInstance?.teams;
            if (!RandTap.OnMain || teams == null) return;
            foreach (var t in teams.Values)
                ClockTap.End(ClockTap.Begin("real_read", "ent", t.teamID).Append(",\"state\":\"PlayerTeam.teamStartTime\"").Bits("rt", t.teamStartTime));
        }

        internal static void Record(string site, ulong user, IEnumerable<uint> reads) =>
            ClockTap.End(ClockTap.Begin("real_read", "user", user).Append(",\"state\":\"").Append(site).Append("\",\"rts\":[")
                .Append(string.Join(",", reads.Select(r => r.ToString(CultureInfo.InvariantCulture)))).Append(']'));

        internal static uint Bits(float v) => (uint)System.BitConverter.SingleToInt32Bits(v);

        public static float TeamLifetime(RelationshipManager.PlayerTeam team, BasePlayer receiver)
        {
            var rt = SaveClockTap.Realtime();
            if (RandTap.OnMain) Record("BasePlayer.TeamUpdate", receiver.userID.Get(), new[] { Bits(rt) });
            return rt - team.teamStartTime;
        }

        private static void CreatePostfix(RelationshipManager.PlayerTeam __result)
        {
            if (RandTap.OnMain) Record("RelationshipManager.CreateTeam", 0, new[] { Bits(__result.teamStartTime) });
        }

        private static void Open() => _reads = RandTap.OnMain ? new List<uint>() : null;

        private static void TimerPostfix(BasePlayer forPlayer) => Close("SleepingBag.SetBagTimer", forPlayer == null ? 0 : forPlayer.userID.Get());

        private static void UnlockPostfix(ulong playerID) => Close("SleepingBag.GetUnlockSeconds", playerID);

        private static void Close(string site, ulong user)
        {
            var reads = _reads;
            _reads = null;
            if (reads != null && reads.Count > 0) Record(site, user, reads);
        }

        public static float Read()
        {
            var rt = SaveClockTap.Realtime();
            _reads?.Add(Bits(rt));
            return rt;
        }

        internal static IEnumerable<CodeInstruction> ReadTranspiler(IEnumerable<CodeInstruction> code)
        {
            var read = AccessTools.PropertyGetter(typeof(Time), nameof(Time.realtimeSinceStartup));
            // what DetClock leaves when its transpiler ran first
            var det = AccessTools.Method(typeof(DetClock), nameof(DetClock.Realtime));
            var ours = AccessTools.Method(typeof(RealReadTap), nameof(Read));
            foreach (var c in code)
            {
                if (c.Calls(read) || c.Calls(det)) c.operand = ours;
                yield return c;
            }
        }

        internal static IEnumerable<CodeInstruction> TeamTranspiler(IEnumerable<CodeInstruction> code)
        {
            var get = AccessTools.PropertyGetter(typeof(RelationshipManager.PlayerTeam), "teamLifetime");
            var ours = AccessTools.Method(typeof(RealReadTap), nameof(TeamLifetime));
            foreach (var c in code)
            {
                if (!c.Calls(get)) { yield return c; continue; }
                yield return new CodeInstruction(OpCodes.Ldarg_0).MoveLabelsFrom(c);
                yield return new CodeInstruction(OpCodes.Call, ours);
            }
        }
    }
}
