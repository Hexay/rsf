using System;
using System.Collections.Generic;
using System.Globalization;
using System.Reflection;
using System.Text;
using HarmonyLib;
using Rust.Ai.Gen2;

namespace Rsf.Tap
{
    /// <summary>
    /// gen2_state rewritten at a mark (HerdTap.Mark): the FSM's tick phase and each
    /// Trans_NoPlayerConnectionsInRange's 5 s check, which no save holds.
    /// "fsm": [nextRefreshTime, _lastTickTime ?? -1] (f64 bits);
    /// "checks": [[declaring state, last check's Time.time (f32 bits; 0 = never evaluated), noPlayersInRange]]
    /// over every state reachable from the current one (rsf_server animal::brain::restore_ticks);
    /// critters: "interest" = TimeSinceLastInterest's Time.time (f32 bits).
    /// "mark_pos"/"mark_rot" (rot as euler), "prefab", "health" (f32 bits): the animal at the mark, so a
    /// replay can spawn one that predates the window, unsaved and never client-seen (wild Gen2 animals aren't saved).
    /// </summary>
    internal static class Gen2PhaseTap
    {
        private static readonly AccessTools.FieldRef<FSMComponent, double> Next = AccessTools.FieldRefAccess<FSMComponent, double>("nextRefreshTime");
        private static readonly AccessTools.FieldRef<FSMComponent, double?> Last = AccessTools.FieldRefAccess<FSMComponent, double?>("_lastTickTime");
        private static readonly Type NoPlayers = AccessTools.Inner(typeof(CritterAnimalFSM), "Trans_NoPlayerConnectionsInRange");
        private static readonly FieldInfo Since = AccessTools.Field(NoPlayers, "timeSinceLastCheck");
        private static readonly FieldInfo InRange = AccessTools.Field(NoPlayers, "noPlayersInRange");

        private static string Bits(double d) => ((ulong)BitConverter.DoubleToInt64Bits(d)).ToString(CultureInfo.InvariantCulture);

        // TimeSince holds the Time.time it was set at as its one float field.
        private static float SinceTime(object since)
        {
            foreach (var f in since.GetType().GetFields(BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic))
                if (f.FieldType == typeof(float)) return (float)f.GetValue(since);
            return 0f;
        }

        public static string With(string line, BaseNPC2 npc)
        {
            var fsm = npc.GetComponent<FSMComponent>();
            if (fsm == null || fsm.CurrentState == null) return line;
            var sb = new StringBuilder(line, 0, line.Length - 1, line.Length + 128);
            sb.Append(",\"fsm\":[").Append(Bits(Next(fsm))).Append(',').Append(Bits(Last(fsm) ?? -1.0)).Append(']');
            var t = npc.transform;
            sb.Vec("mark_pos", t.position).Vec("mark_rot", t.rotation.eulerAngles)
                .Append(",\"prefab\":").Append(npc.prefabID.ToString(CultureInfo.InvariantCulture))
                .Append(",\"health\":").Append(((uint)BitConverter.SingleToInt32Bits(npc.health)).ToString(CultureInfo.InvariantCulture));
            if (fsm is CritterAnimalFSM critter)
            {
                // TimeSinceLastInterest: set at InitShared, NonSerialized; gates Trans_IsInterestingLocationInRange
                sb.Append(",\"interest\":").Append(BitConverter.SingleToInt32Bits(SinceTime(critter.TimeSinceLastInterest)).ToString(CultureInfo.InvariantCulture));
                if (NoPlayers != null) AppendChecks(sb, fsm.CurrentState);
            }
            return sb.Append('}').ToString();
        }

        private static void AppendChecks(StringBuilder sb, FSMStateBase from)
        {
            var seen = new HashSet<FSMStateBase>();
            var todo = new Stack<FSMStateBase>();
            var anc = new List<FSMStateBase>();
            from.FindAncestry(anc);
            foreach (var s in anc) todo.Push(s);
            sb.Append(",\"checks\":[");
            bool first = true;
            while (todo.Count > 0)
            {
                var s = todo.Pop();
                if (s == null || !seen.Add(s)) continue;
                foreach (var (t, dst) in s.transitions)
                {
                    todo.Push(dst);
                    if (t == null || t.GetType() != NoPlayers) continue;
                    float at = t.Owner == null ? 0f : SinceTime(Since.GetValue(t));
                    sb.Append(first ? "" : ",").Append("[\"").Append(s.Name).Append("\",")
                        .Append(((uint)BitConverter.SingleToInt32Bits(at)).ToString(CultureInfo.InvariantCulture)).Append(',')
                        .Append((bool)InRange.GetValue(t) ? "true" : "false").Append(']');
                    first = false;
                }
                if (s.endTransitions != null)
                    foreach (var e in s.endTransitions) todo.Push(e.dstState);
            }
            sb.Append(']');
        }
    }
}
