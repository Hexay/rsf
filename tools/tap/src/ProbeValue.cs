using System;
using System.Collections.Generic;
using System.Globalization;
using System.Reflection;
using System.Text;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// Probe value encoding (docs/net/PROBES.md § Record) and member-path reads. Getters are cached
    /// per (runtime type, member name), so a path through a subclass instance resolves its fields.
    /// </summary>
    internal static class ProbeValue
    {
        private static readonly Dictionary<(Type, string), Func<object, object>> Getters =
            new Dictionary<(Type, string), Func<object, object>>();

        /// Whether `args` omitted records a parameter of this type.
        public static bool IsSimple(Type t)
        {
            if (t.IsByRef) t = t.GetElementType();
            return t.IsPrimitive || t.IsEnum || t == typeof(string) || t == typeof(Vector3) || t == typeof(Quaternion)
                || t == typeof(Vector2) || typeof(BaseNetworkable).IsAssignableFrom(t);
        }

        /// Follows `members` from `root`; null when any link is null, missing or throws.
        public static object Walk(object root, string[] members, int from)
        {
            var o = root;
            for (var i = from; i < members.Length && o != null; i++)
            {
                var g = Getter(o.GetType(), members[i]);
                if (g == null) return null;
                try { o = g(o); }
                catch { return null; }
            }
            return o;
        }

        private static Func<object, object> Getter(Type type, string name)
        {
            if (Getters.TryGetValue((type, name), out var g)) return g;
            var f = AccessTools.Field(type, name);
            if (f != null) g = f.GetValue;
            else
            {
                var getter = AccessTools.Property(type, name)?.GetGetMethod(true);
                if (getter != null && getter.GetParameters().Length == 0) g = o => getter.Invoke(o, null);
            }
            Getters[(type, name)] = g;
            return g;
        }

        public static void Append(StringBuilder sb, object o)
        {
            switch (o)
            {
                case null: sb.Append("null"); return;
                case bool b: sb.Append(b ? "true" : "false"); return;
                case float f: Bits(sb, f); return;
                case double d: sb.Append("\"0x").Append(BitConverter.DoubleToInt64Bits(d).ToString("x16")).Append('"'); return;
                case string s: Str(sb, s); return;
                case Vector3 v: Floats(sb, v.x, v.y, v.z); return;
                case Quaternion q: Floats(sb, q.x, q.y, q.z, q.w); return;
                case Vector2 v2: Floats(sb, v2.x, v2.y); return;
                case BaseNetworkable n:
                    var net = n.net;
                    if (net == null) sb.Append("null");
                    else sb.Append(net.ID.Value.ToString(CultureInfo.InvariantCulture));
                    return;
                case Enum e: sb.Append(Convert.ToInt64(e, CultureInfo.InvariantCulture).ToString(CultureInfo.InvariantCulture)); return;
                case ulong u: sb.Append(u.ToString(CultureInfo.InvariantCulture)); return;
                case IConvertible c when o.GetType().IsPrimitive:
                    sb.Append(c.ToInt64(CultureInfo.InvariantCulture).ToString(CultureInfo.InvariantCulture)); return;
                default: sb.Append("null"); return;
            }
        }

        private static void Bits(StringBuilder sb, float f) =>
            sb.Append("\"0x").Append(((uint)BitConverter.SingleToInt32Bits(f)).ToString("x8")).Append('"');

        private static void Floats(StringBuilder sb, params float[] fs)
        {
            sb.Append('[');
            for (var i = 0; i < fs.Length; i++)
            {
                if (i > 0) sb.Append(',');
                Bits(sb, fs[i]);
            }
            sb.Append(']');
        }

        public static void Str(StringBuilder sb, string s)
        {
            sb.Append('"');
            foreach (var c in s)
            {
                if (c == '"' || c == '\\') sb.Append('\\').Append(c);
                else if (c < 0x20) sb.Append("\\u").Append(((int)c).ToString("x4"));
                else sb.Append(c);
            }
            sb.Append('"');
        }
    }
}
