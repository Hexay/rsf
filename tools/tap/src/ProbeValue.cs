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
                || t == typeof(Vector2) || t == typeof(BaseEntity.RPCMessage) || typeof(BaseNetworkable).IsAssignableFrom(t)
                || typeof(IAIPathNode).IsAssignableFrom(t) || t == typeof(Rust.Ai.AStarNode) || t == typeof(SamSite.ISamSiteTarget);
        }

        /// A parameter type `args` records: IsSimple, plus hit colliders, bone transforms (not fields) and
        /// a Nullable of one (boxed, it is its value or null: StartLootRefreshCountdown's `float?`), and a
        /// console command's Arg (its FullString; the Reply is the call's `ret`, ProbeTap.Finalizer), a
        /// HitInfo (ProbeHit), a Save's SaveInfo (ProbeSave).
        public static bool IsArg(Type t) =>
            IsSimple(t) || ProbeForms.IsArg(t) || typeof(Collider).IsAssignableFrom(t) || t == typeof(Transform) || ProbeStruct.Is(t)
            || t == typeof(ConsoleSystem.Arg) || t == typeof(HitInfo) || t == typeof(BaseNetworkable.SaveInfo)
            || (Nullable.GetUnderlyingType(t) is Type u && IsArg(u));

        /// A record's `enc`. 3: an unrecordable value is an <see cref="Unrecorded"/> marker. No key: it was `null`.
        public const int Encoding = 3;

        /// Follows `members` from `root`; null when a link is null or an index is past the end, <see cref="Unrecorded"/>
        /// when a member is missing or throws. A `*` member maps the rest of the path over a collection (a list of
        /// results); an integer indexes one.
        public static object Walk(object root, string[] members, int from)
        {
            var o = root;
            for (var i = from; i < members.Length && o != null; i++)
            {
                if (members[i] == "*")
                {
                    // a boxed Nullable<T> (`moveInProcess`) is its value: one item
                    if (!(o is System.Collections.IEnumerable items) || o is string) return o is ValueType ? (object)new List<object> { Walk(o, members, i + 1) } : new Unrecorded(o.GetType(), "no collection");
                    var list = new List<object>();
                    foreach (var item in items)
                    {
                        if (list.Count >= MaxItems) break;
                        list.Add(Walk(item, members, i + 1));
                    }
                    return list;
                }
                if (int.TryParse(members[i], out var index))
                {
                    if (!(o is System.Collections.IList l)) return new Unrecorded(o.GetType(), "no list");
                    o = index >= 0 && index < l.Count ? l[index] : null;
                    continue;
                }
                var type = o.GetType();
                var g = Getter(type, members[i]);
                if (g == null) return new Unrecorded(type, "no member " + members[i]);
                try { o = g(o); }
                catch (Exception e) { return new Unrecorded(type, members[i] + " threw " + (e.InnerException ?? e).GetType().Name); }
                if (o is Unrecorded) return o;
            }
            return o;
        }

        public const int MaxItems = 256;

        /// A static member path `Namespace.Type.member…`: the longest prefix naming a type, then members.
        public static Func<object> Static(string path)
        {
            var parts = path.Split('.');
            for (var n = parts.Length - 1; n >= 1; n--)
            {
                var type = TypeIndex.Find(string.Join(".", parts, 0, n));
                if (type == null) continue;
                var f = AccessTools.Field(type, parts[n]);
                var p = f == null ? AccessTools.Property(type, parts[n])?.GetGetMethod(true) : null;
                if (f == null && p == null) return null;
                return () =>
                {
                    object root;
                    try { root = f != null ? f.GetValue(null) : p.Invoke(null, null); }
                    catch (Exception e) { return new Unrecorded(type, parts[n] + " threw " + (e.InnerException ?? e).GetType().Name); }
                    return Walk(root, parts, n + 1);
                };
            }
            return null;
        }

        /// `@Base`: every instance field of the runtime type up to and including `Base` whose value
        /// encodes (IsSimple, or a struct of one field such as TimeSince), as name → value.
        public static List<(string, object)> Fields(object o, string baseName)
        {
            var res = new List<(string, object)>();
            if (o == null) return res;
            foreach (var f in FieldsOf(o.GetType(), baseName))
            {
                object v;
                try { v = f.GetValue(o); }
                catch (Exception e) { v = new Unrecorded(f.FieldType, "read threw " + e.GetType().Name); }
                res.Add((f.Name, Unwrap(v)));
            }
            return res;
        }

        private static readonly Dictionary<(Type, string), FieldInfo[]> FieldCache = new Dictionary<(Type, string), FieldInfo[]>();

        private static FieldInfo[] FieldsOf(Type type, string baseName)
        {
            if (FieldCache.TryGetValue((type, baseName), out var fs)) return fs;
            var list = new List<FieldInfo>();
            var derives = false;
            for (var t = type; t != null && !derives; t = t.BaseType) derives = t.Name == baseName;
            for (var t = derives ? type : null; t != null; t = t.BaseType)
            {
                foreach (var f in t.GetFields(BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.DeclaredOnly))
                    if (IsSimple(f.FieldType) || OneField(f.FieldType) != null || SimpleItems(f.FieldType)) list.Add(f);
                if (t.Name == baseName) break;
            }
            return FieldCache[(type, baseName)] = list.ToArray();
        }

        /// A generic collection (Queue&lt;int&gt;, List&lt;IOEntity&gt;, …) of simple items.
        private static bool SimpleItems(Type t) =>
            t.IsGenericType && typeof(System.Collections.IEnumerable).IsAssignableFrom(t)
            && t.GetGenericArguments().Length == 1 && IsSimple(t.GetGenericArguments()[0]);

        /// A struct holding exactly one instance field (TimeSince, NetworkableId, …), else null.
        public static FieldInfo OneField(Type t)
        {
            if (!t.IsValueType || t.IsPrimitive || t.IsEnum) return null;
            var fs = t.GetFields(BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
            return fs.Length == 1 && (fs[0].FieldType.IsPrimitive) ? fs[0] : null;
        }

        public static object Unwrap(object v)
        {
            if (v == null) return null;
            var one = OneField(v.GetType());
            return one != null ? one.GetValue(v) : v;
        }

        /// Whether a path starting with `name` can apply to a node of this type.
        public static bool Applies(Type type, string name) => name == "*" || int.TryParse(name, out _) || Getter(type, name) != null;

        private static Func<object, object> Getter(Type type, string name)
        {
            if (Getters.TryGetValue((type, name), out var g)) return g;
            // `Name()`: a parameterless method; `~Type`: a component of a Component's GameObject
            var call = name.EndsWith("()", StringComparison.Ordinal) ? AccessTools.Method(type, name.Substring(0, name.Length - 2), Type.EmptyTypes) : null;
            var comp = name.StartsWith("~", StringComparison.Ordinal) ? AccessTools.TypeByName(name.Substring(1)) : null;
            var f = call == null && comp == null ? AccessTools.Field(type, name) : null;
            var px = ProbePx.Getter(type, name);
            if (px != null) g = px;
            else if (call != null) g = o => call.Invoke(o, null);
            else if (comp != null) g = o => o is Component c ? c.GetComponent(comp) : null;
            else if (f != null) g = f.GetValue;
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
                case Unrecorded un: un.Append(sb); return;
                case bool b: sb.Append(b ? "true" : "false"); return;
                case float f: Bits(sb, f); return;
                case double d: sb.Append("\"0x").Append(BitConverter.DoubleToInt64Bits(d).ToString("x16")).Append('"'); return;
                case string s: Str(sb, s); return;
                case Vector3 v: Floats(sb, v.x, v.y, v.z); return;
                case Quaternion q: Floats(sb, q.x, q.y, q.z, q.w); return;
                case Vector2 v2: Floats(sb, v2.x, v2.y); return;
                case BaseNetworkable n:
                    // killed, or a prefab
                    if (n.net == null) new Unrecorded(n.GetType(), "no net id").Append(sb);
                    else NetId(sb, n);
                    return;
                case BaseEntity.RPCMessage msg: Rpc(sb, msg); return;
                case ConsoleSystem.Arg a: Str(sb, a.FullString.ToString()); return;
                case HitInfo h: ProbeHit.Append(sb, h); return;
                case BaseNetworkable.SaveInfo si: ProbeSave.Append(sb, si, msg: false); return;
                case System.IO.Stream stream: ProbeStream.Append(sb, stream, 0); return;
                // the hit collider (DoStick): its entity and world AABB (ours matches it to a baked part)
                case Collider c:
                    sb.Append("{\"entity\":");
                    Append(sb, c.ToBaseEntity());
                    sb.Append(",\"min\":");
                    Append(sb, c.bounds.min);
                    sb.Append(",\"max\":");
                    Append(sb, c.bounds.max);
                    sb.Append('}');
                    return;
                // a bone transform (FindBoneID): as its GameObject's collider
                case Transform t:
                    if (t.TryGetComponent<Collider>(out var tc)) Append(sb, tc);
                    else new Unrecorded(typeof(Transform), "no collider").Append(sb);
                    return;
                // boxed here: the getter refreshes the struct's cached id
                case IEntityRef r: sb.Append(r.uid.Value.ToString(CultureInfo.InvariantCulture)); return;
                case Enum e: sb.Append(Convert.ToInt64(e, CultureInfo.InvariantCulture).ToString(CultureInfo.InvariantCulture)); return;
                case ulong u: sb.Append(u.ToString(CultureInfo.InvariantCulture)); return;
                // Gen1 AI scene objects (no net id): identity + what the brain reads off them.
                case AIMovePoint mp: AiPoint(sb, mp, mp.radius, mp.WaitTime); return;
                case AIPoint p: AiPoint(sb, p, 0f, 0f); return;
                case AIInformationZone z: AiPoint(sb, z, 0f, 0f); return;
                case TrainTrackSpline s: SplineRef.Append(sb, s); return;
                case AIMovePointPath path: AiPoint(sb, path, 0f, 0f); return;
                // path nodes (BasePathNode, RuntimePathNode) by position: both sides resolve that in their path
                case IAIPathNode pn:
                    sb.Append("{\"pos\":");
                    Append(sb, pn.Position);
                    sb.Append('}');
                    return;
                case Rust.Ai.AStarNode an:
                    sb.Append("{\"g\":");
                    Bits(sb, an.G);
                    sb.Append(",\"h\":");
                    Bits(sb, an.H);
                    sb.Append(",\"pos\":");
                    Append(sb, an.Node?.Position);
                    sb.Append(",\"parent\":");
                    Append(sb, an.Parent?.Node?.Position);
                    sb.Append('}');
                    return;
                case IConvertible c when o.GetType().IsPrimitive:
                    sb.Append(c.ToInt64(CultureInfo.InvariantCulture).ToString(CultureInfo.InvariantCulture)); return;
                case Rust.Ai.Gen2.SenseComponent.VisibilityStatus vs: ProbeSense.Status(sb, vs); return;
                case System.Collections.IDictionary ed when ProbeSense.EntityKeyed(ed): ProbeSense.Dict(sb, ed); return;
                case System.Collections.IDictionary d:
                    sb.Append('{');
                    var firstKey = true;
                    foreach (System.Collections.DictionaryEntry kv in d)
                    {
                        if (!firstKey) sb.Append(',');
                        firstKey = false;
                        Str(sb, Convert.ToString(kv.Key, CultureInfo.InvariantCulture));
                        sb.Append(':');
                        Append(sb, kv.Value);
                    }
                    sb.Append('}');
                    return;
                case byte[] raw when raw.Length > MaxItems: Digest(sb, raw); return;
                case System.Collections.IEnumerable items:
                    System.Collections.IEnumerator each;
                    try { each = items.GetEnumerator(); }
                    catch (NotImplementedException) // NativeList
                    {
                        new Unrecorded(o.GetType(), "no enumerator").Append(sb);
                        return;
                    }
                    sb.Append('[');
                    var count = 0;
                    while (each.MoveNext())
                    {
                        var item = each.Current;
                        if (count >= MaxItems) break;
                        if (count++ > 0) sb.Append(',');
                        Append(sb, item);
                    }
                    sb.Append(']');
                    return;
                default: ProbeForms.Append(sb, o); return;
            }
        }

        /// A byte array too long for a list (a map layer): `{"len","md5"}`.
        private static void Digest(StringBuilder sb, byte[] raw)
        {
            using (var md5 = System.Security.Cryptography.MD5.Create())
                sb.Append("{\"len\":").Append(raw.Length.ToString(CultureInfo.InvariantCulture)).Append(",\"md5\":\"")
                    .Append(BitConverter.ToString(md5.ComputeHash(raw)).Replace("-", "").ToLowerInvariant()).Append("\"}");
        }

        /// A net id, null without one: a record's `ent`, a node's `id` and `host`.
        public static void NetId(StringBuilder sb, BaseNetworkable n)
        {
            if (n?.net == null) sb.Append("null");
            else sb.Append(n.net.ID.Value.ToString(CultureInfo.InvariantCulture));
        }

        /// `,"key":value`
        public static void Field(StringBuilder sb, ref bool first, string key, object value)
        {
            if (!first) sb.Append(',');
            first = false;
            Str(sb, key);
            sb.Append(':');
            Append(sb, value);
        }

        /// `{"player": net id, "read": base64 of the unread bytes}`; the read position is left as found.
        private static void Rpc(StringBuilder sb, BaseEntity.RPCMessage msg)
        {
            sb.Append("{\"player\":");
            Append(sb, msg.player);
            sb.Append(",\"read\":");
            if (msg.read == null) sb.Append("null");
            else
            {
                var (buf, len) = msg.read.GetBuffer();
                var pos = (int)msg.read.Position;
                sb.Append('"').Append(Convert.ToBase64String(buf, pos, Math.Max(0, Math.Min(len, (int)msg.read.Length) - pos))).Append('"');
            }
            sb.Append('}');
        }

        private static void AiPoint(StringBuilder sb, Component c, float radius, float wait)
        {
            sb.Append("{\"iid\":").Append(c.GetInstanceID().ToString(CultureInfo.InvariantCulture)).Append(",\"pos\":");
            Append(sb, c.transform.position);
            sb.Append(",\"r\":");
            Bits(sb, radius);
            sb.Append(",\"wait\":");
            Bits(sb, wait);
            sb.Append('}');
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
