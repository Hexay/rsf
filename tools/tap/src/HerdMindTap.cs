using System;
using System.Collections;
using System.Collections.Generic;
using System.Globalization;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using Rust.Ai.Gen2;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// herd_mind at a mark (HerdTap.Mark): a livestock animal's LivestockAnimalFSM as it stands, which
    /// no save holds: every instance field of the component and of each state and transition reachable
    /// from it (a shared instance once, under its first path), plus the owner LivestockAnimal's own
    /// simple fields. "mind": {path: value} (not "v": the replay's records use that key); floats as f32 bits, doubles as f64 bits, vectors as bit
    /// arrays, TimeSince/TimeUntil as the Time.time they hold (f32 bits), entities as net ids, null as
    /// null. ours restores a mid-life livestock brain from it (rsf_server livestock host).
    /// </summary>
    internal static class HerdMindTap
    {
        private const int MaxDepth = 8;
        private const BindingFlags Own = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.DeclaredOnly;

        private sealed class ByRef : IEqualityComparer<object>
        {
            public new bool Equals(object a, object b) => ReferenceEquals(a, b);
            public int GetHashCode(object o) => RuntimeHelpers.GetHashCode(o);
        }

        public static string Line(LivestockAnimal a, LivestockAnimalFSM fsm)
        {
            var sb = ClockTap.Begin("herd_mind", "ent", a.net.ID.Value).Append(",\"mind\":{");
            var first = true;
            // breadth first: a shared state or transition takes its shortest path (`rest`, not `randomIdle.parent…`)
            var queue = new Queue<(object, string, int, Type)>();
            queue.Enqueue((fsm, "", 0, typeof(FSMComponent).BaseType));
            var seen = new HashSet<object>(new ByRef()) { fsm };
            while (queue.Count > 0)
            {
                var (o, prefix, depth, stop) = queue.Dequeue();
                Walk(sb, o, prefix, seen, queue, depth, ref first, stop);
            }
            Walk(sb, a, "owner.", null, null, MaxDepth, ref first, typeof(BaseNPC2));
            return sb.Append("}}").ToString();
        }

        // `stop`: the first base type not walked; `queue` null = leaves only.
        private static void Walk(StringBuilder sb, object o, string prefix, HashSet<object> seen, Queue<(object, string, int, Type)> queue, int depth, ref bool first, Type stop)
        {
            for (var t = o.GetType(); t != null && t != stop && t != typeof(object) && t != typeof(MonoBehaviour); t = t.BaseType)
                foreach (var f in t.GetFields(Own))
                {
                    object v;
                    try { v = f.GetValue(o); } catch { continue; }
                    Field(sb, prefix + f.Name, v, f.FieldType, seen, queue, depth, ref first);
                }
        }

        private static bool Walkable(object v) =>
            v is FSMStateBase || v is FSMTransitionBase || (v != null && v.GetType().IsValueType && !v.GetType().IsPrimitive);

        private static void Field(StringBuilder sb, string path, object v, Type declared, HashSet<object> seen, Queue<(object, string, int, Type)> queue, int depth, ref bool first)
        {
            var leaf = Leaf(v, declared);
            if (leaf != null)
            {
                sb.Append(first ? "" : ",").Append('"').Append(path).Append("\":").Append(leaf);
                first = false;
                return;
            }
            if (v == null || queue == null || depth >= MaxDepth) return;
            if (Walkable(v))
            {
                // a struct is walked in place (no identity); a class once
                if (v.GetType().IsValueType) Walk(sb, v, path + ".", seen, queue, depth + 1, ref first, null);
                else if (seen.Add(v)) queue.Enqueue((v, path + ".", depth + 1, null));
            }
            else if (v is IList list && !(v is string))
            {
                for (var i = 0; i < list.Count; i++)
                    if (Walkable(list[i]))
                        Field(sb, path + "." + i.ToString(CultureInfo.InvariantCulture), list[i], list[i].GetType(), seen, queue, depth + 1, ref first);
            }
        }

        private static string U(float f) => ((uint)BitConverter.SingleToInt32Bits(f)).ToString(CultureInfo.InvariantCulture);

        // the value as JSON when it is one; null when it needs a walk (or is skipped)
        private static string Leaf(object v, Type declared)
        {
            switch (v)
            {
                case null:
                    return declared.IsValueType && Nullable.GetUnderlyingType(declared) == null ? null : "null";
                case float f: return U(f);
                case double d: return ((ulong)BitConverter.DoubleToInt64Bits(d)).ToString(CultureInfo.InvariantCulture);
                case bool b: return b ? "true" : "false";
                case int i: return i.ToString(CultureInfo.InvariantCulture);
                case uint u: return u.ToString(CultureInfo.InvariantCulture);
                case long l: return l.ToString(CultureInfo.InvariantCulture);
                case ulong ul: return ul.ToString(CultureInfo.InvariantCulture);
                case Enum e: return Convert.ToInt64(e, CultureInfo.InvariantCulture).ToString(CultureInfo.InvariantCulture);
                case string s: return "\"" + s.Replace("\\", "\\\\").Replace("\"", "\\\"") + "\"";
                case Vector2 v2: return "[" + U(v2.x) + "," + U(v2.y) + "]";
                case Vector3 v3: return "[" + U(v3.x) + "," + U(v3.y) + "," + U(v3.z) + "]";
                case Quaternion q: return "[" + U(q.x) + "," + U(q.y) + "," + U(q.z) + "," + U(q.w) + "]";
                case BaseNetworkable n: return n.net != null ? n.net.ID.Value.ToString(CultureInfo.InvariantCulture) : "null";
                case UnityEngine.Object _: return null;
            }
            var t = v.GetType();
            if (t == typeof(TimeSince) || t == typeof(TimeUntil) || t.Name.StartsWith("EntityRef", StringComparison.Ordinal))
            {
                foreach (var f in t.GetFields(BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic))
                {
                    var x = f.GetValue(v);
                    if (x is float tf) return U(tf);
                    if (x is NetworkableId id) return id.Value.ToString(CultureInfo.InvariantCulture);
                }
            }
            return null;
        }
    }
}
