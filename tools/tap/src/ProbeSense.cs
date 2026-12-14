using System;
using System.Collections;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using System.Text;
using Rust.Ai.Gen2;

namespace Rsf.Tap
{
    /// <summary>
    /// Sense memory encodings (docs/net/PROBES.md § Record): a dictionary keyed by entities
    /// (SenseComponent's `entitiesWeAreAwareOf`, `recentAttackers`, `_alliesWeAreAwareOf`) as
    /// `[[<net id>, <value>], …]` in enumeration order, and a `VisibilityStatus` as every instance
    /// field by name (unencodable ones, e.g. `lastWaterInfo`, an `Unrecorded` marker).
    /// </summary>
    internal static class ProbeSense
    {
        private const BindingFlags Own = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.DeclaredOnly;

        private static readonly FieldInfo[] StatusFields = typeof(SenseComponent.VisibilityStatus).GetFields(Own).OrderBy(f => f.MetadataToken).ToArray();

        public static bool EntityKeyed(IDictionary d)
        {
            var t = d.GetType();
            return t.IsGenericType && typeof(BaseNetworkable).IsAssignableFrom(t.GetGenericArguments()[0]);
        }

        public static void Dict(StringBuilder sb, IDictionary d)
        {
            sb.Append('[');
            var count = 0;
            foreach (DictionaryEntry kv in d)
            {
                if (count >= ProbeValue.MaxItems) break;
                if (count++ > 0) sb.Append(',');
                sb.Append('[');
                ProbeValue.Append(sb, kv.Key);
                sb.Append(',');
                ProbeValue.Append(sb, kv.Value);
                sb.Append(']');
            }
            sb.Append(']');
        }

        public static void Status(StringBuilder sb, SenseComponent.VisibilityStatus s)
        {
            sb.Append('{');
            for (var i = 0; i < StatusFields.Length; i++)
            {
                if (i > 0) sb.Append(',');
                ProbeValue.Str(sb, StatusFields[i].Name);
                sb.Append(':');
                object v;
                try { v = StatusFields[i].GetValue(s); }
                catch (Exception e) { v = new Unrecorded(StatusFields[i].FieldType, "read threw " + e.GetType().Name); }
                ProbeValue.Append(sb, ProbeValue.Unwrap(v));
            }
            sb.Append('}');
        }
    }
}
