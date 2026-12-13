using System;
using System.Linq;
using System.Reflection;
using System.Text;

namespace Rsf.Tap
{
    /// <summary>
    /// A plain struct arg (`DeepSeaManager.WipeStep`): every instance field simple, a phrase or a
    /// prefab ref, written as an object of its fields. A Phrase is `{"token","english"}`, a
    /// GameObjectRef its `resourcePath`.
    /// </summary>
    internal static class ProbeStruct
    {
        private const BindingFlags Fields = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;

        public static bool IsPhrase(Type t) => t.Name == "Phrase" || t.BaseType?.Name == "Phrase";

        private static bool Encodable(Type t) => ProbeValue.IsSimple(t) || IsPhrase(t) || t == typeof(GameObjectRef)
            || ProbeValue.OneField(t) != null || Wraps(t) || typeof(IEntityRef).IsAssignableFrom(t);

        /// A struct around one simple value (`NavVector3`).
        private static bool Wraps(Type t) => t.IsValueType && !t.IsPrimitive && !t.IsEnum && t.GetFields(Fields) is { Length: 1 } fs && ProbeValue.IsSimple(fs[0].FieldType);

        /// Whether `t` is a plain struct (more than one field; a one-field struct is its field).
        public static bool Is(Type t)
        {
            if (!t.IsValueType || t.IsPrimitive || t.IsEnum || t.Namespace?.StartsWith("UnityEngine", StringComparison.Ordinal) == true) return false;
            var fs = t.GetFields(Fields);
            return fs.Length > 1 && fs.All(f => Encodable(f.FieldType));
        }

        public static void Append(StringBuilder sb, object o)
        {
            sb.Append('{');
            var first = true;
            foreach (var f in o.GetType().GetFields(Fields))
            {
                if (!first) sb.Append(',');
                first = false;
                ProbeValue.Str(sb, f.Name);
                sb.Append(':');
                var v = f.GetValue(o);
                ProbeValue.Append(sb, v);
            }
            sb.Append('}');
        }

        public static void Phrase(StringBuilder sb, object p)
        {
            sb.Append("{\"token\":");
            ProbeValue.Append(sb, Member(p, "token"));
            sb.Append(",\"english\":");
            ProbeValue.Append(sb, Member(p, "english"));
            sb.Append('}');
        }

        private static object Member(object o, string name)
        {
            var t = o.GetType();
            const BindingFlags any = Fields | BindingFlags.IgnoreCase;
            return t.GetField(name, any)?.GetValue(o) ?? t.GetProperty(name, any)?.GetValue(o);
        }
    }
}
