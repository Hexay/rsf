using System;
using System.Collections;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Reflection;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// The generic oracle's value codec (docs/truth/TRUTH-EXTRACTOR.md § Oracle): type specs, flat
    /// input slots, exact-bit encoding, member paths and selectors.
    /// </summary>
    internal static class OracleValues
    {
        public const BindingFlags Any = BindingFlags.Instance | BindingFlags.Static | BindingFlags.Public | BindingFlags.NonPublic;

        /// <summary>
        /// A type spec: a scalar (f32 f64 i32 i64 bool), vec2/vec3/quat, or `Full.Type(spec,…)`
        /// built by the constructor taking those parts.
        /// </summary>
        internal sealed class Ty
        {
            public string Name;
            public Type Clr;
            public Ty[] Parts = new Ty[0];
            public int Width;

            public static Ty Parse(string s)
            {
                s = s.Trim();
                var t = new Ty { Name = s };
                var open = s.IndexOf('(');
                if (open >= 0)
                {
                    t.Clr = FindType(s.Substring(0, open)) ?? throw new Exception("no type " + s);
                    t.Parts = SplitTop(s.Substring(open + 1, s.Length - open - 2)).Select(Parse).ToArray();
                }
                else
                {
                    t.Clr = Scalar(s);
                    if (t.Clr == typeof(Vector2)) t.Parts = new[] { Parse("f32"), Parse("f32") };
                    else if (t.Clr == typeof(Vector3)) t.Parts = new[] { Parse("f32"), Parse("f32"), Parse("f32") };
                    else if (t.Clr == typeof(Quaternion)) t.Parts = new[] { Parse("f32"), Parse("f32"), Parse("f32"), Parse("f32") };
                }
                t.Width = t.Parts.Length == 0 ? 1 : t.Parts.Sum(p => p.Width);
                return t;
            }

            /// <summary>Builds the value from slots[i..], advancing i by Width.</summary>
            public object Build(object[] slots, ref int i)
            {
                if (Parts.Length == 0) return slots[i++];
                var parts = new object[Parts.Length];
                for (var k = 0; k < Parts.Length; k++) parts[k] = Parts[k].Build(slots, ref i);
                return Activator.CreateInstance(Clr, parts);
            }

            public void Leaves(List<Type> into)
            {
                if (Parts.Length == 0) into.Add(Clr);
                foreach (var p in Parts) p.Leaves(into);
            }
        }

        private static Type Scalar(string s)
        {
            switch (s)
            {
                case "f32": return typeof(float);
                case "f64": return typeof(double);
                case "i32": return typeof(int);
                case "i64": return typeof(long);
                case "bool": return typeof(bool);
                case "vec2": return typeof(Vector2);
                case "vec3": return typeof(Vector3);
                case "quat": return typeof(Quaternion);
                default: throw new Exception("unknown type " + s);
            }
        }

        private static IEnumerable<string> SplitTop(string s)
        {
            int depth = 0, start = 0;
            for (var i = 0; i < s.Length; i++)
            {
                if (s[i] == '(') depth++;
                else if (s[i] == ')') depth--;
                else if (s[i] == ',' && depth == 0) { yield return s.Substring(start, i - start); start = i + 1; }
            }
            if (s.Length > start) yield return s.Substring(start);
        }

        public static Type FindType(string name)
        {
            foreach (var a in AppDomain.CurrentDomain.GetAssemblies())
            {
                var t = a.GetType(name) ?? a.GetType("UnityEngine." + name);
                if (t != null) return t;
            }
            return null;
        }

        /// <summary>A double (generator arithmetic) as the slot's exact scalar.</summary>
        public static object Narrow(Type kind, double v)
        {
            if (kind == typeof(float)) return (float)v;
            if (kind == typeof(int)) return (int)Math.Floor(v);
            if (kind == typeof(long)) return (long)Math.Floor(v);
            if (kind == typeof(bool)) return v != 0;
            return v;
        }

        public static double Wide(object v) => v is bool b ? (b ? 1 : 0) : Convert.ToDouble(v, CultureInfo.InvariantCulture);

        /// <summary>A config literal: a number, or a "0x…" bit pattern of the slot's width.</summary>
        public static object Literal(Type kind, object lit)
        {
            if (lit is string s && s.StartsWith("0x"))
            {
                var bits = ulong.Parse(s.Substring(2), NumberStyles.HexNumber);
                if (kind == typeof(float)) return BitConverter.Int32BitsToSingle((int)(uint)bits);
                if (kind == typeof(double)) return BitConverter.Int64BitsToDouble((long)bits);
                if (kind == typeof(int)) return (int)(uint)bits;
                return (long)bits;
            }
            if (lit is string named) return Narrow(kind, NamedValue(named));
            if (kind == typeof(long) && lit is long l) return l;
            return Narrow(kind, Convert.ToDouble(lit, CultureInfo.InvariantCulture));
        }

        private static double NamedValue(string s)
        {
            switch (s)
            {
                case "nan": return double.NaN;
                case "inf": return double.PositiveInfinity;
                case "-inf": return double.NegativeInfinity;
                case "-0": return -0.0;
                default: throw new Exception("bad literal " + s);
            }
        }

        /// <summary>k ulps from v in the slot's own width (sign-magnitude walk through ±0).</summary>
        public static object Ulps(object v, int k)
        {
            if (v is float f)
            {
                var b = BitConverter.SingleToInt32Bits(f);
                long m = b < 0 ? -(long)(b & 0x7fffffff) : b;
                m += k;
                return BitConverter.Int32BitsToSingle(m < 0 ? (int)(-m) | int.MinValue : (int)m);
            }
            if (v is double d)
            {
                var b = BitConverter.DoubleToInt64Bits(d);
                var m = b < 0 ? -(b & long.MaxValue) : b;
                m += k;
                return BitConverter.Int64BitsToDouble(m < 0 ? -m | long.MinValue : m);
            }
            if (v is int i) return i + k;
            if (v is long l) return l + k;
            return v;
        }

        /// <summary>Exact-bit JSON: f32 as 8 hex digits, f64 as 16, ints as numbers, bools 0/1,
        /// vectors flattened; enums as ints; arrays as lists; other objects as their public
        /// fields and properties (depth-limited).</summary>
        public static object Encode(object v, int depth = 0)
        {
            switch (v)
            {
                case null: return null;
                case float f: return ((uint)BitConverter.SingleToInt32Bits(f)).ToString("x8");
                case double d: return ((ulong)BitConverter.DoubleToInt64Bits(d)).ToString("x16");
                case bool b: return b ? 1 : 0;
                case int _: case long _: case uint _: case ulong _: case short _: case ushort _: case byte _: case sbyte _: return v;
                case Enum e: return Convert.ToInt64(e, CultureInfo.InvariantCulture);
                case string s: return s;
                case Vector2 a: return new List<object> { Encode(a.x), Encode(a.y) };
                case Vector3 a: return new List<object> { Encode(a.x), Encode(a.y), Encode(a.z) };
                case Quaternion a: return new List<object> { Encode(a.x), Encode(a.y), Encode(a.z), Encode(a.w) };
                case UnityEngine.Object o when depth > 0: return o == null ? null : o.name;
            }
            if (depth > 4) return "<depth>";
            if (v is IEnumerable list)
            {
                var l = new List<object>();
                foreach (var x in list) l.Add(Encode(x, depth + 1));
                return l;
            }
            var obj = Out.Obj();
            foreach (var f in v.GetType().GetFields(BindingFlags.Instance | BindingFlags.Public)) obj[f.Name] = Encode(f.GetValue(v), depth + 1);
            foreach (var p in v.GetType().GetProperties(BindingFlags.Instance | BindingFlags.Public))
            {
                if (p.GetIndexParameters().Length > 0 || !p.CanRead || p.IsDefined(typeof(ObsoleteAttribute), true)) continue;
                try { obj[p.Name] = Encode(p.GetValue(v), depth + 1); }
                catch { }
            }
            return obj;
        }

        /// <summary>Selector: `Type:path` = the first live object of Type (FindObjectOfType), then
        /// path; `Type::member.path` = a static member, then path.</summary>
        public static object Select(string sel)
        {
            var stat = sel.IndexOf("::", StringComparison.Ordinal);
            if (stat >= 0)
            {
                var t = FindType(sel.Substring(0, stat)) ?? throw new Exception("no type in " + sel);
                var rest = sel.Substring(stat + 2).Split(new[] { '.' }, 2);
                var root = Member(t, rest[0]).Get(null);
                return rest.Length > 1 ? Path(root, rest[1]).Single() : root;
            }
            var colon = sel.IndexOf(':');
            var type = FindType(colon < 0 ? sel : sel.Substring(0, colon)) ?? throw new Exception("no type in " + sel);
            var live = UnityEngine.Object.FindObjectOfType(type) ?? throw new Exception("no live " + type.Name);
            return colon < 0 || colon == sel.Length - 1 ? live : Path(live, sel.Substring(colon + 1)).Single();
        }

        /// <summary>Member path: `a.b[].c` (`[]` flattens a list, `[i]` indexes it).</summary>
        public static List<object> Path(object root, string path)
        {
            var cur = new List<object> { root };
            foreach (var seg in path.Split('.'))
            {
                var name = seg;
                string index = null;
                var br = seg.IndexOf('[');
                if (br >= 0) { name = seg.Substring(0, br); index = seg.Substring(br + 1, seg.Length - br - 2); }
                var next = new List<object>();
                foreach (var o in cur)
                {
                    var v = Member(o.GetType(), name).Get(o);
                    if (index == null) next.Add(v);
                    else if (index == "") next.AddRange(((IEnumerable)v).Cast<object>());
                    else next.Add(((IList)v)[int.Parse(index)]);
                }
                cur = next;
            }
            return cur;
        }

        /// <summary>Sets the last segment of path on root's (class) holder.</summary>
        public static void Set(object root, string path, object value)
        {
            var dot = path.LastIndexOf('.');
            var holder = dot < 0 ? root : Path(root, path.Substring(0, dot)).Single();
            Member(holder.GetType(), path.Substring(dot + 1)).Put(holder, value);
        }

        internal struct Acc
        {
            public FieldInfo F;
            public PropertyInfo P;
            public object Get(object o) => F != null ? F.GetValue(o) : P.GetValue(o);
            public void Put(object o, object v)
            {
                if (F != null) F.SetValue(o, v);
                else P.SetValue(o, v);
            }
        }

        public static Acc Member(Type t, string name)
        {
            for (var x = t; x != null; x = x.BaseType)
            {
                var f = x.GetField(name, Any | BindingFlags.DeclaredOnly);
                if (f != null) return new Acc { F = f };
                var p = x.GetProperty(name, Any | BindingFlags.DeclaredOnly);
                if (p != null) return new Acc { P = p };
            }
            throw new Exception($"no member {t.Name}.{name}");
        }
    }
}
