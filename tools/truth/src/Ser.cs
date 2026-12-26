using System;
using System.Collections;
using System.Collections.Generic;
using System.Reflection;
using UnityEngine;
using Object = UnityEngine.Object;

namespace Rsf.Truth
{
    /// <summary>
    /// Reflective serializer over Unity's serialization rule (public or [SerializeField], not
    /// [NonSerialized]). Output is plain trees (SortedDictionary / List / primitives) for Json.Write.
    /// Unity Object references become name strings (see <see cref="Ref"/>) unless their type is in
    /// the inline set; plain-object cycles become "&lt;cycle&gt;", depth overflow "&lt;depth&gt;".
    /// </summary>
    internal sealed class Ser
    {
        private static readonly object Skip = new object();
        private static readonly HashSet<Type> Stops = new HashSet<Type>
        {
            typeof(object), typeof(ValueType), typeof(Object), typeof(Component), typeof(Behaviour),
            typeof(MonoBehaviour), typeof(ScriptableObject), typeof(BaseEntity),
        };
        private static readonly Dictionary<Type, List<FieldInfo>> FieldCache = new Dictionary<Type, List<FieldInfo>>();

        private readonly int _maxDepth;
        private readonly int _maxList;
        private readonly Type[] _inline;
        private readonly HashSet<object> _path = new HashSet<object>(RefEq.Instance);

        /// <summary>Replaces <see cref="Ref"/> for the objects it answers non-null (e.g. a Transform as a path).</summary>
        public Func<Object, object> RefHook { get; set; }

        /// <summary>A list so far had more than <c>maxList</c> entries.</summary>
        public bool Cut { get; private set; }

        /// <summary>The last field whose read threw, null when none did.</summary>
        public string Unreadable { get; private set; }

        public Ser(int maxDepth = 6, int maxList = 512, params Type[] inline)
        {
            _maxDepth = maxDepth;
            _maxList = maxList;
            _inline = inline;
        }

        /// <summary>Serializable fields of <paramref name="o"/>, including a Unity Object's own fields.</summary>
        public SortedDictionary<string, object> Fields(object o, int depth = 0)
        {
            var result = new SortedDictionary<string, object>(StringComparer.Ordinal);
            if (o == null) return result;
            foreach (var f in FieldsOf(o.GetType()))
            {
                object v;
                try { v = Value(f.GetValue(o), depth + 1); }
                catch (Exception ex) { v = "<error: " + ex.GetType().Name + ">"; Unreadable = f.Name + " " + v; }
                if (v == Skip) continue;
                var key = result.ContainsKey(f.Name) ? f.DeclaringType.Name + "." + f.Name : f.Name;
                result[key] = v;
            }
            return result;
        }

        /// <summary>A Unity Object's fields tagged with its runtime type.</summary>
        public SortedDictionary<string, object> Expand(Object o)
        {
            var d = Fields(o);
            Tag(d, o);
            return d;
        }

        private void Tag(SortedDictionary<string, object> d, Object o)
        {
            d["$type"] = o.GetType().Name;
            d["$name"] = NameOf(o);
            if (!(o is PrefabAttribute pa)) return;
            d["$localPosition"] = Value(pa.localPosition);
            d["$localRotation"] = Value(pa.localRotation);
            d["$worldPosition"] = Value(pa.worldPosition);
            d["$worldRotation"] = Value(pa.worldRotation);
        }

        /// <summary>
        /// Unity-null check that keeps PrefabAttributes: PrefabAttribute.PreProcess removes the
        /// component, so Unity reports it destroyed while its managed fields stay valid.
        /// </summary>
        public static bool Alive(Object o) => o is PrefabAttribute ? (object)o != null : o != null;

        private static string NameOf(Object o) => o is PrefabAttribute pa ? pa.hierachyName : o.name;

        public object Value(object v, int depth = 0)
        {
            switch (v)
            {
                case null: return null;
                case string _: case bool _: case float _: case double _: case decimal _:
                case int _: case uint _: case long _: case ulong _: case short _: case ushort _: case byte _: case sbyte _:
                    return v;
                case char c: return c.ToString();
                case Enum e: return e.ToString();
                case LayerMask m: return m.value;
                case Bounds b: return new SortedDictionary<string, object> { ["center"] = Value(b.center, depth), ["extents"] = Value(b.extents, depth) };
                case Delegate _: case Type _: case MemberInfo _: case IntPtr _: return Skip;
                case AnimationCurve curve: return Curve(curve);
                case Object uo:
                    if (!Alive(uo)) return null;
                    if (RefHook?.Invoke(uo) is object hooked) return hooked;
                    if (!Inlined(uo.GetType())) return Ref(uo);
                    break;
            }

            var t = v.GetType();
            if (TryResourcePath(v, t, out var path)) return path;
            if (TryPhrase(v, t, out var english)) return english;
            if (depth > _maxDepth) return "<depth>";
            if (!t.IsValueType && !_path.Add(v)) return "<cycle>";
            try
            {
                if (v is IDictionary dict) return Dict(dict, depth);
                if (v is IEnumerable seq) return List(seq, depth);
                var fields = Fields(v, depth);
                if (v is Object inl) Tag(fields, inl);
                return fields;
            }
            finally
            {
                if (!t.IsValueType) _path.Remove(v);
            }
        }

        /// <summary>Stable name for a Unity Object reference: item shortname, or Type:name.</summary>
        public static string Ref(Object o)
        {
            if (!Alive(o)) return null;
            if (o is ItemDefinition def) return "item:" + def.shortname;
            return o.GetType().Name + ":" + NameOf(o);
        }

        public static List<FieldInfo> FieldsOf(Type type)
        {
            lock (FieldCache)
            {
                if (FieldCache.TryGetValue(type, out var cached)) return cached;
                var chain = new List<Type>();
                for (var t = type; t != null && !Stops.Contains(t); t = t.BaseType) chain.Add(t);
                chain.Reverse();
                var list = new List<FieldInfo>();
                foreach (var t in chain)
                    foreach (var f in t.GetFields(BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.DeclaredOnly))
                        if (!f.IsNotSerialized && !f.Name.Contains("<") && (f.IsPublic || f.IsDefined(typeof(SerializeField), false)))
                            list.Add(f);
                FieldCache[type] = list;
                return list;
            }
        }

        private bool Inlined(Type t)
        {
            foreach (var i in _inline) if (i.IsAssignableFrom(t)) return true;
            return false;
        }

        private object List(IEnumerable seq, int depth)
        {
            var list = new List<object>();
            foreach (var item in seq)
            {
                if (list.Count >= _maxList) { Cut = true; list.Add("<truncated>"); break; }
                var v = Value(item, depth + 1);
                list.Add(v == Skip ? null : v);
            }
            return list;
        }

        private object Dict(IDictionary dict, int depth)
        {
            var result = new SortedDictionary<string, object>(StringComparer.Ordinal);
            foreach (DictionaryEntry e in dict)
            {
                var v = Value(e.Value, depth + 1);
                if (v != Skip) result[Convert.ToString(Value(e.Key, depth + 1), System.Globalization.CultureInfo.InvariantCulture) ?? "null"] = v;
            }
            return result;
        }

        private static List<object> Curve(AnimationCurve curve)
        {
            var keys = new List<object>();
            foreach (var k in curve.keys) keys.Add(new List<object> { k.time, k.value, k.inTangent, k.outTangent });
            return keys;
        }

        // ResourceRef<T> (GameObjectRef and friends) only carries a guid; the manifest maps it to a path.
        private static bool TryResourcePath(object v, Type t, out object path)
        {
            path = null;
            for (var b = t; b != null; b = b.BaseType)
            {
                if (!b.IsGenericType || b.GetGenericTypeDefinition().Name != "ResourceRef`1") continue;
                var guid = b.GetField("guid")?.GetValue(v) as string;
                path = string.IsNullOrEmpty(guid) ? null : Game.GuidPath(guid);
                return true;
            }
            return false;
        }

        // Translate.Phrase lives in a DLL we don't reference; its English text is the useful part.
        private static bool TryPhrase(object v, Type t, out object english)
        {
            english = null;
            if (t.Name != "Phrase" && t.BaseType?.Name != "Phrase") return false;
            const BindingFlags flags = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.IgnoreCase;
            english = t.GetField("english", flags)?.GetValue(v) ?? t.GetProperty("english", flags)?.GetValue(v)
                ?? t.GetField("token", flags)?.GetValue(v) ?? t.GetProperty("token", flags)?.GetValue(v);
            return true;
        }

        internal sealed class RefEq : IEqualityComparer<object>
        {
            public static readonly RefEq Instance = new RefEq();
            public new bool Equals(object a, object b) => ReferenceEquals(a, b);
            public int GetHashCode(object o) => System.Runtime.CompilerServices.RuntimeHelpers.GetHashCode(o);
        }
    }
}
